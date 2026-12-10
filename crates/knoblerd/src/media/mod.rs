//! Resumable attachment upload into the content-addressed store (IOS-03).
//!
//! A client declares the SHA-256 and size of a file, then appends chunks at
//! explicit offsets. The staged part file survives a dropped connection or a
//! daemon restart: `begin` for the same hash returns the offset to continue
//! from. `finish` verifies length and hash, then stores the bytes through
//! [`knobler_store::Store::append`], which publishes them in the CAS (or inline
//! below the inline limit) and journals one event. The upload is keyed by its
//! declared hash, so two uploads of one file share a single session.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use knobler_store::{Change, EntityType, Event, Hash, Store};
use sha2::{Digest, Sha256};

/// Largest attachment accepted (the store keeps one payload in memory).
pub const MAX_ATTACHMENT: u64 = 256 * 1024 * 1024;
/// Largest single chunk accepted by `append`.
pub const MAX_CHUNK: usize = 4 * 1024 * 1024;

#[derive(Debug)]
pub enum UploadError {
    /// The chunk does not start where the staged data ends; resume from `expected`.
    Offset {
        expected: u64,
    },
    /// More bytes than the declared size.
    Overrun,
    /// `finish` before all bytes arrived.
    Incomplete {
        have: u64,
        size: u64,
    },
    /// Staged bytes do not hash to the declared value; the stage was discarded.
    HashMismatch,
    /// No session for this hash.
    Unknown,
    TooLarge,
    Store(knobler_store::Error),
    Io(io::Error),
}

impl std::fmt::Display for UploadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offset { expected } => write!(f, "upload offset mismatch (expected {expected})"),
            Self::Overrun => write!(f, "upload exceeds declared size"),
            Self::Incomplete { have, size } => write!(f, "upload incomplete ({have} of {size})"),
            Self::HashMismatch => write!(f, "upload hash mismatch"),
            Self::Unknown => write!(f, "unknown upload"),
            Self::TooLarge => write!(f, "attachment too large"),
            Self::Store(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for UploadError {}

impl From<io::Error> for UploadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<knobler_store::Error> for UploadError {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

pub fn hash_hex(hash: &Hash) -> String {
    crate::hex(hash)
}

pub fn parse_hash(text: &str) -> Option<Hash> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut hash = [0u8; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(hash)
}

pub struct Uploads {
    dir: PathBuf,
}

impl Uploads {
    /// Staging area under the private data root.
    pub fn open(root: &Path) -> io::Result<Self> {
        let dir = root.join("uploads");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        Ok(Self { dir })
    }

    fn part(&self, hash: &Hash) -> PathBuf {
        self.dir.join(format!("{}.part", hash_hex(hash)))
    }

    fn meta(&self, hash: &Hash) -> PathBuf {
        self.dir.join(format!("{}.size", hash_hex(hash)))
    }

    fn declared(&self, hash: &Hash) -> Result<u64, UploadError> {
        match fs::read_to_string(self.meta(hash)) {
            Ok(text) => text.trim().parse().map_err(|_| UploadError::Unknown),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(UploadError::Unknown),
            Err(error) => Err(error.into()),
        }
    }

    /// Opens or resumes a session; returns the offset the client continues from.
    pub fn begin(&self, hash: &Hash, size: u64) -> Result<u64, UploadError> {
        if size > MAX_ATTACHMENT {
            return Err(UploadError::TooLarge);
        }
        match self.declared(hash) {
            Ok(existing) if existing == size => return self.offset(hash),
            Ok(_) | Err(UploadError::Unknown) => {}
            Err(error) => return Err(error),
        }
        // New (or re-declared) session: start clean.
        let _ = fs::remove_file(self.part(hash));
        let mut meta = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(self.meta(hash))?;
        meta.write_all(size.to_string().as_bytes())?;
        meta.sync_all()?;
        File::open(&self.dir)?.sync_all()?;
        Ok(0)
    }

    /// Bytes durably staged so far.
    pub fn offset(&self, hash: &Hash) -> Result<u64, UploadError> {
        self.declared(hash)?;
        match fs::metadata(self.part(hash)) {
            Ok(meta) => Ok(meta.len()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error.into()),
        }
    }

    /// Appends `chunk` at `offset`, which must equal the staged length.
    pub fn append(&self, hash: &Hash, offset: u64, chunk: &[u8]) -> Result<u64, UploadError> {
        let size = self.declared(hash)?;
        let have = self.offset(hash)?;
        if offset != have {
            return Err(UploadError::Offset { expected: have });
        }
        if chunk.len() > MAX_CHUNK || have + chunk.len() as u64 > size {
            return Err(UploadError::Overrun);
        }
        let mut part = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(self.part(hash))?;
        part.write_all(chunk)?;
        part.sync_all()?;
        Ok(have + chunk.len() as u64)
    }

    /// Verifies and stores the attachment; returns the journal event.
    /// Idempotent per `op_id`. The stage is removed once the store has it.
    pub fn finish(
        &self,
        hash: &Hash,
        store: &mut Store,
        project_id: &str,
        at: &str,
        op_id: &str,
    ) -> Result<Event, UploadError> {
        let size = match self.declared(hash) {
            Ok(size) => size,
            // Retry after the stage was cleaned up: return the stored event.
            Err(UploadError::Unknown) => {
                let event = store
                    .state(project_id, EntityType::Receipt, &hash_hex(hash))?
                    .ok_or(UploadError::Unknown)?;
                return Ok(event);
            }
            Err(error) => return Err(error),
        };
        let have = self.offset(hash)?;
        if have != size {
            return Err(UploadError::Incomplete { have, size });
        }
        let mut bytes =
            Vec::with_capacity(usize::try_from(size).map_err(|_| UploadError::TooLarge)?);
        match File::open(self.part(hash)) {
            Ok(mut file) => {
                file.read_to_end(&mut bytes)?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && size == 0 => {}
            Err(error) => return Err(error.into()),
        }
        if Hash::from(Sha256::digest(&bytes)) != *hash {
            let _ = fs::remove_file(self.part(hash));
            let _ = fs::remove_file(self.meta(hash));
            return Err(UploadError::HashMismatch);
        }
        let id = hash_hex(hash);
        let event = store.append(Change {
            project_id,
            entity_type: EntityType::Receipt,
            entity_id: &id,
            expected_rev: 0,
            kind: "attachment.stored",
            at,
            causation_op_id: op_id,
            complete_step: false,
            payload: &bytes,
            search_text: None,
        });
        let event = match event {
            Ok(event) => event,
            // Same content attached again to this project: reuse the first event.
            Err(knobler_store::Error::StaleRevision { .. }) => store
                .state(project_id, EntityType::Receipt, &id)?
                .ok_or(UploadError::Unknown)?,
            Err(error) => return Err(error.into()),
        };
        let _ = fs::remove_file(self.part(hash));
        let _ = fs::remove_file(self.meta(hash));
        Ok(event)
    }
}

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::{Error, Hash, Result};

pub(super) fn name(hash: &Hash) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Durably publish an immutable object before a transaction can reference it.
/// A failed transaction may leave an unreferenced object.
pub(super) fn put(dir: &Path, bytes: &[u8]) -> Result<Hash> {
    let hash: Hash = Sha256::digest(bytes).into();
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    staged.write_all(bytes)?;
    staged.as_file().sync_all()?;
    match staged.persist_noclobber(dir.join(name(&hash))) {
        Ok(file) => file.sync_all()?,
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            verify(dir, &hash)?;
            File::open(dir.join(name(&hash)))?.sync_all()?;
        }
        Err(error) => return Err(error.error.into()),
    }
    File::open(dir)?.sync_all()?;
    Ok(hash)
}

pub(super) fn verify(dir: &Path, hash: &Hash) -> Result<()> {
    let mut file = File::open(dir.join(name(hash)))?;
    let mut digest = Sha256::new();
    let size = io::copy(&mut file, &mut digest)?;
    if size <= crate::INLINE_LIMIT as u64 || &Hash::from(digest.finalize()) != hash {
        return Err(Error::Integrity("attachment content"));
    }
    Ok(())
}

pub(super) fn read(dir: &Path, hash: &Hash) -> Result<Vec<u8>> {
    let bytes = fs::read(dir.join(name(hash)))?;
    if bytes.len() <= crate::INLINE_LIMIT || &Hash::from(Sha256::digest(&bytes)) != hash {
        return Err(Error::Integrity("attachment content"));
    }
    Ok(bytes)
}

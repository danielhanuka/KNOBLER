//! Disposable GUI session. It is created empty, under a path the caller owns,
//! and it refuses directories that look like the owner's personal data.

use crate::action::{ApprovalLedger, AppLedger};
use crate::disk;
use crate::text;
use crate::{Error, Result};
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

pub const MARKER_BODY: &str = "knobler-disposable-gui-session 1\nisolated 1\n";
pub const EMPTY_CLIPBOARD: &str = "";

const HOST_MARKERS: &[&str] = &[
    "Library/Application Support",
    "Library/Keychains",
    "Library/Safari",
    "Library/Mail",
    "Library/Messages",
    ".ssh",
    ".gnupg",
    ".config",
    "Desktop",
    "Documents",
    "Downloads",
    "Pictures",
    "Movies",
    "Applications",
    "Keychains",
];

pub struct Session {
    dir: PathBuf,
}

impl Session {
    pub fn create(dir: &Path) -> Result<Session> {
        reject_host(dir)?;
        // Resolve symlinks in the existing part before creating anything.
        if let Some(existing) = dir.ancestors().find_map(|a| a.canonicalize().ok()) {
            reject_host(&existing)?;
        }
        if dir.exists() {
            if dir.join("marker").is_file() {
                return Err(Error::Session(format!(
                    "{} already holds a disposable session; open it instead",
                    dir.display()
                )));
            }
            let extra = fs::read_dir(dir)?.next().is_some();
            if extra {
                return Err(Error::Session(format!(
                    "{} is not empty and is not a disposable session",
                    dir.display()
                )));
            }
        } else {
            DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        }
        let dir = dir.canonicalize()?;
        reject_host(&dir)?;
        for sub in ["home", "tmp", "gates", "desktop"] {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir.join(sub))?;
        }
        disk::write_atomic(&dir.join("marker"), MARKER_BODY.as_bytes())?;
        disk::write_atomic(&dir.join("clipboard.json"), EMPTY_CLIPBOARD.as_bytes())?;
        disk::write_atomic(&dir.join("audit.log"), b"")?;
        AppLedger::create(&dir.join("grants.ledger"))?;
        ApprovalLedger::create(&dir.join("approvals.ledger"))?;
        Ok(Session { dir })
    }

    pub fn open(dir: &Path) -> Result<Session> {
        let dir = dir.canonicalize()?;
        reject_host(&dir)?;
        let marker = fs::read_to_string(dir.join("marker"))?;
        if marker != MARKER_BODY {
            return Err(Error::Session(
                "session marker missing or not disposable; refusing to adopt it".into(),
            ));
        }
        if !dir.join("grants.ledger").is_file()
            || !dir.join("approvals.ledger").is_file()
            || !dir.join("audit.log").is_file()
            || !dir.join("clipboard.json").is_file()
        {
            return Err(Error::Session(
                "session is missing its grant ledger, approval ledger, audit log or clipboard".into(),
            ));
        }
        Ok(Session { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn clipboard(&self) -> Result<String> {
        Ok(fs::read_to_string(self.dir.join("clipboard.json"))?)
    }

    pub fn halted(&self) -> bool {
        self.dir.join("halted").is_file()
    }
}

pub fn reject_host(path: &Path) -> Result<()> {
    let text = path.to_string_lossy();
    // macOS volumes are case-insensitive by default.
    let folded = text.to_lowercase();
    if HOST_MARKERS
        .iter()
        .any(|marker| folded.contains(&marker.to_lowercase()))
    {
        return Err(Error::Session(text::host_session(&text)));
    }
    Ok(())
}

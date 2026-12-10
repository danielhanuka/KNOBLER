//! Disposable browser profile. It is created empty, under a path the caller
//! owns, and it refuses directories that look like a host browser profile.

use crate::disk;
use crate::grant::Ledger;
use crate::text;
use crate::{Error, Result};
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

pub const MARKER_BODY: &str = "knobler-disposable-browser-profile 1\nisolated 1\n";
pub const EMPTY_COOKIES: &str = "[]\n";

const HOST_MARKERS: &[&str] = &[
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Chromium",
    "Library/Application Support/Microsoft Edge",
    "Library/Application Support/BraveSoftware",
    "Library/Application Support/Arc",
    "Library/Application Support/Firefox",
    "Library/Safari",
    "Library/Cookies",
    ".config/google-chrome",
    ".config/chromium",
    ".mozilla/firefox",
];

pub struct Profile {
    dir: PathBuf,
}

impl Profile {
    pub fn create(dir: &Path) -> Result<Profile> {
        reject_host(dir)?;
        if dir.exists() {
            if dir.join("marker").is_file() {
                return Err(Error::Profile(format!(
                    "{} already holds a disposable profile; open it instead",
                    dir.display()
                )));
            }
            let extra = fs::read_dir(dir)?.next().is_some();
            if extra {
                return Err(Error::Profile(format!(
                    "{} is not empty and is not a disposable profile",
                    dir.display()
                )));
            }
        } else {
            DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        }
        let dir = dir.canonicalize()?;
        reject_host(&dir)?;
        for sub in ["home", "tmp", "user-data", "gates"] {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir.join(sub))?;
        }
        disk::write_atomic(&dir.join("marker"), MARKER_BODY.as_bytes())?;
        disk::write_atomic(&dir.join("cookies.json"), EMPTY_COOKIES.as_bytes())?;
        disk::write_atomic(&dir.join("audit.log"), b"")?;
        Ledger::create(&dir.join("grants.ledger"))?;
        Ok(Profile { dir })
    }

    pub fn open(dir: &Path) -> Result<Profile> {
        let dir = dir.canonicalize()?;
        reject_host(&dir)?;
        let marker = fs::read_to_string(dir.join("marker"))?;
        if marker != MARKER_BODY {
            return Err(Error::Profile(
                "profile marker missing or not disposable; refusing to adopt it".into(),
            ));
        }
        let cookies = fs::read_to_string(dir.join("cookies.json"))?;
        if !dir.join("grants.ledger").is_file() || !dir.join("audit.log").is_file() {
            return Err(Error::Profile(
                "profile is missing its grant ledger or audit log".into(),
            ));
        }
        // The jar must still be the broker's file. A missing jar fails closed
        // above via read_to_string. Contents may only change by a future
        // in-profile session, never by importing a host store. Today the
        // driver does not write cookies, so anything but the empty jar is refuse.
        if cookies != EMPTY_COOKIES {
            return Err(Error::Profile(
                "cookie jar is not the empty disposable jar; refusing to open".into(),
            ));
        }
        Ok(Profile { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn cookies(&self) -> Result<String> {
        Ok(fs::read_to_string(self.dir.join("cookies.json"))?)
    }

    pub fn halted(&self) -> bool {
        self.dir.join("halted").is_file()
    }
}

pub fn reject_host(path: &Path) -> Result<()> {
    let text = path.to_string_lossy();
    if HOST_MARKERS.iter().any(|marker| text.contains(marker)) {
        return Err(Error::Profile(text::host_profile(&text)));
    }
    Ok(())
}

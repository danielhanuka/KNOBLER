//! Format migration from the T12 journal (version 1) to version 2.
//!
//! The upgraded database is built in a staging file. The live journal is
//! replaced only after that copy verifies. A failing check or audit drops the
//! copy and leaves the live file untouched.
//!
//! Publishing removes the WAL sidecars before the new file takes the live
//! name. SQLite replays `journal.sqlite3-wal` onto whatever file is named
//! `journal.sqlite3`, so a leftover WAL would corrupt the upgraded database.

use std::fs::{self, File};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior};

use crate::{Error, Result, SCHEMA_V2, Store, verify};

const JOURNAL: &str = "journal.sqlite3";

impl Store {
    /// Upgrade `root` to [`crate::FORMAT_VERSION`].
    ///
    /// Close every `Store` on `root` first. A root that is already current is
    /// opened and returned. On any error the previous journal file is unchanged
    /// and can be opened at its previous version.
    pub fn migrate(root: &Path) -> Result<Self> {
        Self::migrate_checked(root, |_| Ok(()))
    }

    /// [`Store::migrate`] with a check against the upgraded copy before publish.
    ///
    /// The check sees a standalone database. Returning an error, or leaving a
    /// database that fails the journal audit, discards the copy.
    pub fn migrate_checked(
        root: &Path,
        check: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<Self> {
        let journal = root.join(JOURNAL);
        if !fs::symlink_metadata(&journal)?.is_file() {
            return Err(Error::Invalid("store format"));
        }
        let version = user_version(&journal)?;
        if version == i64::from(crate::FORMAT_VERSION) {
            return Store::open(root);
        }
        if version != 0 && version != 1 {
            return Err(Error::Invalid("unsupported store format"));
        }
        let attachments = root.join("attachments");
        // Stage beside the root so a crash cannot leave a second journal inside it.
        // The rename onto the live file stays on the same volume.
        let parent = root
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let staging = tempfile::tempdir_in(parent)?;
        let staged_journal = staging.path().join(JOURNAL);
        backup_journal(&journal, &staged_journal)?;
        apply_v2(&staged_journal, &attachments, check)?;
        publish(root, &staged_journal)?;
        match Store::open(root) {
            Ok(store) => {
                let _ = fs::remove_file(root.join(format!("{JOURNAL}.prior")));
                Ok(store)
            }
            Err(error) => {
                restore_prior(root)?;
                Err(error)
            }
        }
    }
}

fn user_version(journal: &Path) -> Result<i64> {
    let db = Connection::open(journal)?;
    Ok(db.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn backup_journal(journal: &Path, dest: &Path) -> Result<()> {
    let source = Connection::open(journal)?;
    source.busy_timeout(Duration::from_secs(5))?;
    let snapshot = source.unchecked_transaction()?;
    // Reject a directory that is not a journal before copying it.
    crate::head(&snapshot)?;
    let mut target = Connection::open(dest)?;
    rusqlite::backup::Backup::new(&snapshot, &mut target)?.run_to_completion(
        128,
        Duration::from_millis(5),
        None,
    )?;
    snapshot.commit()?;
    Ok(())
}

fn apply_v2(
    staged: &Path,
    attachments: &Path,
    check: impl FnOnce(&Connection) -> Result<()>,
) -> Result<()> {
    let mut db = Connection::open(staged)?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(SCHEMA_V2)?;
    tx.execute(
        "INSERT INTO store_format(singleton, version) VALUES (1, 2)",
        [],
    )?;
    tx.pragma_update(None, "user_version", i64::from(crate::FORMAT_VERSION))?;
    tx.commit()?;
    check(&db)?;
    let tx = db.unchecked_transaction()?;
    verify(&tx, attachments, |_| Ok(()))?;
    let stored: i64 = tx.query_row(
        "SELECT version FROM store_format WHERE singleton = 1",
        [],
        |row| row.get(0),
    )?;
    if stored != i64::from(crate::FORMAT_VERSION) {
        return Err(Error::Integrity("store format"));
    }
    tx.commit()?;
    // One file, so the publish rename cannot pick up a staging WAL.
    db.query_row("PRAGMA journal_mode=DELETE", [], |_| Ok(()))?;
    File::open(staged)?.sync_all()?;
    Ok(())
}

fn publish(root: &Path, staged_journal: &Path) -> Result<()> {
    let live = root.join(JOURNAL);
    let prior = root.join(format!("{JOURNAL}.prior"));
    if prior.exists() {
        return Err(Error::Invalid("migration already in progress"));
    }
    {
        let db = Connection::open(&live)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if busy != 0 {
            return Err(Error::Invalid("store is busy"));
        }
    }
    remove_sidecars(root)?;
    fs::rename(&live, &prior)?;
    if let Err(error) = fs::rename(staged_journal, &live) {
        let _ = fs::rename(&prior, &live);
        return Err(error.into());
    }
    remove_sidecars(root)?;
    File::open(&live)?.sync_all()?;
    File::open(root)?.sync_all()?;
    Ok(())
}

fn restore_prior(root: &Path) -> Result<()> {
    let live = root.join(JOURNAL);
    let prior = root.join(format!("{JOURNAL}.prior"));
    if !fs::symlink_metadata(&prior)?.is_file() {
        return Err(Error::Integrity("migration prior missing"));
    }
    remove_sidecars(root)?;
    if live.exists() {
        fs::remove_file(&live)?;
    }
    fs::rename(&prior, &live)?;
    File::open(&live)?.sync_all()?;
    File::open(root)?.sync_all()?;
    Ok(())
}

fn remove_sidecars(root: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm"] {
        let path = root.join(format!("{JOURNAL}{suffix}"));
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
            Ok(meta) if meta.is_file() => fs::remove_file(path)?,
            Ok(_) => return Err(Error::Integrity("journal sidecar")),
        }
    }
    Ok(())
}

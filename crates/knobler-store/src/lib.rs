//! Durable SQLite WAL journal and rebuildable projections for the daemon.

mod cas;
mod migrate;
mod snapshot;

pub use snapshot::{
    Bundle, BundleFile, EXPORT_FORMAT, EXPORT_FORMAT_V2, ExportManifest, Inventory,
};

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

pub const NAME: &str = "knobler-store";
pub const INLINE_LIMIT: usize = 64 * 1024;
/// Journal written by T12. `user_version` 0 is this same format, stamped 1 on open.
pub const FORMAT_V1: u32 = 1;
/// Current on-disk format. Adds `store_format`; the journal chain is unchanged.
pub const FORMAT_VERSION: u32 = 2;
pub type Hash = [u8; 32];
pub type Result<T> = std::result::Result<T, Error>;

const GENESIS: Hash = [0; 32];
const SELECT_EVENT: &str = "SELECT seq, project_id, entity_type, entity_id, rev, kind, at,
    causation_op_id, completed, search_text, inline_payload, attachment, prev_hash, hash FROM journal";
const SCHEMA: &str = include_str!("schema.sql");
const SCHEMA_V2: &str = include_str!("schema_v2.sql");

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Io(io::Error),
    Integrity(&'static str),
    Invalid(&'static str),
    StaleRevision { current: i64 },
    CompletedStep,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
            Self::Integrity(detail) => write!(f, "journal integrity failure: {detail}"),
            Self::Invalid(detail) => write!(f, "invalid store operation: {detail}"),
            Self::StaleRevision { current } => write!(f, "stale revision (current {current})"),
            Self::CompletedStep => write!(f, "step already completed"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntityType {
    Project,
    Plan,
    Step,
    Attempt,
    Grant,
    Receipt,
    EventCursor,
    PolicyDecision,
}

impl EntityType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Plan => "plan",
            Self::Step => "step",
            Self::Attempt => "attempt",
            Self::Grant => "grant",
            Self::Receipt => "receipt",
            Self::EventCursor => "event_cursor",
            Self::PolicyDecision => "policy_decision",
        }
    }
}

pub struct Change<'a> {
    pub project_id: &'a str,
    pub entity_type: EntityType,
    pub entity_id: &'a str,
    pub expected_rev: i64,
    pub kind: &'a str,
    pub at: &'a str,
    pub causation_op_id: &'a str,
    /// Set only for a step completion authorized by the daemon's gate runner.
    pub complete_step: bool,
    pub payload: &'a [u8],
    /// Original display text selected for indexing by the daemon.
    pub search_text: Option<&'a str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Payload {
    Inline(Vec<u8>),
    Attachment(Hash),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Event {
    pub seq: i64,
    pub project_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub rev: i64,
    pub kind: String,
    pub at: String,
    pub causation_op_id: String,
    pub completed: bool,
    pub search_text: Option<String>,
    pub payload: Payload,
    pub prev_hash: Hash,
    pub hash: Hash,
}

impl Event {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        let inline: Option<Vec<u8>> = row.get(10)?;
        let attachment: Option<Hash> = row.get(11)?;
        let payload = match (inline, attachment) {
            (Some(bytes), None) if bytes.len() <= INLINE_LIMIT => Payload::Inline(bytes),
            (None, Some(hash)) => Payload::Attachment(hash),
            _ => return Err(rusqlite::Error::InvalidQuery),
        };
        let completed = match row.get::<_, i64>(8)? {
            0 => false,
            1 => true,
            _ => return Err(rusqlite::Error::InvalidQuery),
        };
        Ok(Self {
            seq: row.get(0)?,
            project_id: row.get(1)?,
            entity_type: row.get(2)?,
            entity_id: row.get(3)?,
            rev: row.get(4)?,
            kind: row.get(5)?,
            at: row.get(6)?,
            causation_op_id: row.get(7)?,
            completed,
            search_text: row.get(9)?,
            payload,
            prev_hash: row.get(12)?,
            hash: row.get(13)?,
        })
    }

    fn digest(&self) -> Hash {
        let mut digest = Sha256::new();
        digest.update(b"KNOBLER journal v1\0");
        digest.update(self.prev_hash);
        digest.update(self.seq.to_be_bytes());
        digest.update(self.rev.to_be_bytes());
        digest.update([u8::from(self.completed)]);
        for field in [
            &self.project_id,
            &self.entity_type,
            &self.entity_id,
            &self.kind,
            &self.at,
            &self.causation_op_id,
        ] {
            hash_bytes(&mut digest, field.as_bytes());
        }
        match &self.search_text {
            None => digest.update([0]),
            Some(text) => {
                digest.update([1]);
                hash_bytes(&mut digest, text.as_bytes());
            }
        }
        match &self.payload {
            Payload::Inline(bytes) => {
                digest.update([0]);
                hash_bytes(&mut digest, bytes);
            }
            Payload::Attachment(hash) => {
                digest.update([1]);
                digest.update(hash);
            }
        }
        digest.finalize().into()
    }
}

fn hash_bytes(digest: &mut Sha256, bytes: &[u8]) {
    digest.update((bytes.len() as u64).to_be_bytes());
    digest.update(bytes);
}

#[derive(Debug)]
pub struct SqliteBuild {
    pub version: String,
    pub source_id: String,
    pub compile_options: Vec<String>,
}

pub struct Store {
    db: Connection,
    root: PathBuf,
    attachments: PathBuf,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root)?;
        let attachments = root.join("attachments");
        fs::create_dir_all(&attachments)?;
        File::open(root)?.sync_all()?;
        File::open(
            root.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?
        .sync_all()?;

        // Check the bundled runtime before opening the journal.
        if rusqlite::version_number() < 3_051_003 {
            return Err(Error::Invalid("SQLite requires the WAL-reset fix"));
        }
        // A crash between moving the live journal aside and moving the upgraded
        // file into place leaves only `journal.sqlite3.prior`. Put it back.
        let journal = root.join("journal.sqlite3");
        let prior = root.join("journal.sqlite3.prior");
        if !journal.exists() && fs::symlink_metadata(&prior).is_ok_and(|meta| meta.is_file()) {
            fs::rename(&prior, &journal)?;
            File::open(&journal)?.sync_all()?;
            File::open(root)?.sync_all()?;
        }
        let db = Connection::open(journal)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let mode: String = db.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        if mode != "wal" {
            return Err(Error::Invalid("SQLite WAL mode unavailable"));
        }
        db.execute_batch(
            "PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;
                          PRAGMA checkpoint_fullfsync=ON; PRAGMA foreign_keys=ON; PRAGMA recursive_triggers=ON;",
        )?;
        let mut store = Self {
            db,
            root: root.to_path_buf(),
            attachments,
        };
        let tx = store
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let initialized: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='journal')",
            [],
            |row| row.get(0),
        )?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if !(0..=i64::from(FORMAT_VERSION)).contains(&version) {
            return Err(Error::Invalid("unsupported store format"));
        }
        tx.execute_batch(SCHEMA)?;
        if !initialized {
            if version != 0 {
                return Err(Error::Integrity("store format"));
            }
            tx.execute("INSERT INTO journal_head VALUES (1, 0, ?1)", [GENESIS])?;
        }
        if version == 0 {
            tx.pragma_update(None, "user_version", i64::from(FORMAT_V1))?;
        } else if version == i64::from(FORMAT_VERSION) {
            tx.execute_batch(SCHEMA_V2)?;
            let stored: i64 = tx.query_row(
                "SELECT version FROM store_format WHERE singleton = 1",
                [],
                |row| row.get(0),
            )?;
            if stored != i64::from(FORMAT_VERSION) {
                return Err(Error::Integrity("store format"));
            }
        }
        tx.commit()?;
        store.audit_verify()?;
        Ok(store)
    }

    /// On-disk format of this root (`user_version`).
    pub fn format_version(&self) -> Result<u32> {
        let version: i64 = self
            .db
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        u32::try_from(version).map_err(|_| Error::Integrity("store format"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn sqlite_build(&self) -> Result<SqliteBuild> {
        let (version, source_id) =
            self.db
                .query_row("SELECT sqlite_version(), sqlite_source_id()", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?;
        let compile_options = self
            .db
            .prepare("PRAGMA compile_options")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(SqliteBuild {
            version,
            source_id,
            compile_options,
        })
    }

    pub fn append(&mut self, change: Change<'_>) -> Result<Event> {
        self.append_before_commit(change, || Ok(()))
    }

    fn append_before_commit(
        &mut self,
        change: Change<'_>,
        before_commit: impl FnOnce() -> Result<()>,
    ) -> Result<Event> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(event) = tx
            .query_row(
                &format!("{SELECT_EVENT} WHERE causation_op_id = ?1"),
                [change.causation_op_id],
                Event::from_row,
            )
            .optional()?
        {
            if event.project_id != change.project_id {
                return Err(Error::Invalid("operation ID belongs to another project"));
            }
            return Ok(event);
        }

        let metadata = [
            change.project_id,
            change.entity_id,
            change.kind,
            change.at,
            change.causation_op_id,
        ];
        if metadata.iter().any(|s| s.is_empty() || s.len() > 4096)
            || change
                .search_text
                .is_some_and(|text| text.len() > INLINE_LIMIT)
            || (change.complete_step && change.entity_type != EntityType::Step)
        {
            return Err(Error::Invalid("event metadata"));
        }

        let entity_type = change.entity_type.as_str();
        let (current, completed) = tx.query_row(
            "SELECT rev, completed FROM journal WHERE project_id=?1 AND entity_type=?2 AND entity_id=?3
             ORDER BY seq DESC LIMIT 1",
            params![change.project_id, entity_type, change.entity_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)),
        ).optional()?.unwrap_or((0, false));
        if current != change.expected_rev {
            return Err(Error::StaleRevision { current });
        }
        if completed {
            return Err(Error::CompletedStep);
        }

        let (last_seq, prev_hash) = head(&tx)?;
        let payload = if change.payload.len() > INLINE_LIMIT {
            Payload::Attachment(cas::put(&self.attachments, change.payload)?)
        } else {
            Payload::Inline(change.payload.to_vec())
        };
        let mut event = Event {
            seq: last_seq
                .checked_add(1)
                .ok_or(Error::Invalid("sequence exhausted"))?,
            project_id: change.project_id.into(),
            entity_type: entity_type.into(),
            entity_id: change.entity_id.into(),
            rev: current
                .checked_add(1)
                .ok_or(Error::Invalid("revision exhausted"))?,
            kind: change.kind.into(),
            at: change.at.into(),
            causation_op_id: change.causation_op_id.into(),
            completed: change.complete_step,
            search_text: change.search_text.map(str::to_owned),
            payload,
            prev_hash,
            hash: GENESIS,
        };
        event.hash = event.digest();
        let (inline, attachment) = match &event.payload {
            Payload::Inline(bytes) => (Some(bytes.as_slice()), None),
            Payload::Attachment(hash) => (None, Some(hash.as_slice())),
        };
        tx.execute(
            "INSERT INTO journal VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![event.seq, event.project_id, event.entity_type, event.entity_id, event.rev,
                event.kind, event.at, event.causation_op_id, event.completed, event.search_text,
                inline, attachment, event.prev_hash, event.hash],
        )?;
        project(&tx, &event)?;
        tx.execute(
            "UPDATE journal_head SET seq=?1, hash=?2 WHERE singleton=1",
            params![event.seq, event.hash],
        )?;
        before_commit()?;
        tx.commit()?;
        Ok(event)
    }

    pub fn state(&self, project: &str, kind: EntityType, id: &str) -> Result<Option<Event>> {
        Ok(self
            .db
            .query_row(
                &format!(
                    "{SELECT_EVENT} WHERE seq=(SELECT seq FROM entity_state
                WHERE project_id=?1 AND entity_type=?2 AND entity_id=?3)"
                ),
                params![project, kind.as_str(), id],
                Event::from_row,
            )
            .optional()?)
    }

    /// Read up to `limit` committed events strictly after the client's cursor.
    pub fn events_after(&self, seq: i64, limit: u32) -> Result<Vec<Event>> {
        let mut statement = self.db.prepare(&format!(
            "{SELECT_EVENT} WHERE seq>?1 ORDER BY seq LIMIT ?2"
        ))?;
        Ok(statement
            .query_map(params![seq, limit], Event::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn read_payload(&self, payload: &Payload) -> Result<Vec<u8>> {
        match payload {
            Payload::Inline(bytes) => Ok(bytes.clone()),
            Payload::Attachment(hash) => cas::read(&self.attachments, hash),
        }
    }

    pub fn audit_verify(&self) -> Result<i64> {
        let tx = self.db.unchecked_transaction()?;
        let (seq, _) = verify(&tx, &self.attachments, |_| Ok(()))?;
        tx.commit()?;
        Ok(seq)
    }

    pub fn rebuild_indexes(&mut self) -> Result<()> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("DELETE FROM entity_state; DELETE FROM journal_search;")?;
        verify(&tx, &self.attachments, |event| project(&tx, event))?;
        tx.commit()?;
        Ok(())
    }

    /// Search a literal normalized phrase within one project, returning original text.
    pub fn search(&self, project: &str, query: &str, limit: u32) -> Result<Vec<Event>> {
        let phrase = format!("\"{}\"", normalize_search(query).replace('"', "\"\""));
        let mut statement = self.db.prepare(&format!(
            "{SELECT_EVENT} WHERE project_id=?1 AND seq IN
             (SELECT rowid FROM journal_search WHERE journal_search MATCH ?2)
             ORDER BY seq DESC LIMIT ?3"
        ))?;
        Ok(statement
            .query_map(params![project, phrase, limit], Event::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }
}

fn head(db: &Connection) -> Result<(i64, Hash)> {
    Ok(db.query_row(
        "SELECT seq, hash FROM journal_head WHERE singleton=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

fn project(db: &Connection, event: &Event) -> Result<()> {
    db.execute(
        "INSERT INTO entity_state VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(project_id, entity_type, entity_id) DO UPDATE
         SET rev=excluded.rev, completed=excluded.completed, seq=excluded.seq",
        params![
            event.project_id,
            event.entity_type,
            event.entity_id,
            event.rev,
            event.completed,
            event.seq
        ],
    )?;
    if let Some(text) = &event.search_text {
        db.execute(
            "INSERT INTO journal_search(rowid, normalized) VALUES (?1, ?2)",
            params![event.seq, normalize_search(text)],
        )?;
    }
    Ok(())
}

fn verify(
    db: &Connection,
    attachments: &Path,
    mut replay: impl FnMut(&Event) -> Result<()>,
) -> Result<(i64, HashSet<Hash>)> {
    let mut expected = (0i64, GENESIS);
    let mut objects = HashSet::new();
    let mut statement = db.prepare(&format!("{SELECT_EVENT} ORDER BY seq"))?;
    for row in statement.query_map([], Event::from_row)? {
        let event = row?;
        if expected.0.checked_add(1) != Some(event.seq)
            || event.prev_hash != expected.1
            || event.digest() != event.hash
        {
            return Err(Error::Integrity("event hash chain"));
        }
        if let Payload::Attachment(hash) = &event.payload {
            if objects.insert(*hash) {
                cas::verify(attachments, hash)?;
            }
        }
        replay(&event)?;
        expected = (event.seq, event.hash);
    }
    if head(db)? != expected {
        return Err(Error::Integrity("journal head"));
    }
    Ok((expected.0, objects))
}

pub fn normalize_search(text: &str) -> String {
    text.nfkd()
        .filter(|c| {
            !matches!(c, '\u{0591}'..='\u{05bd}' | '\u{05bf}' |
            '\u{05c1}'..='\u{05c2}' | '\u{05c4}'..='\u{05c5}' | '\u{05c7}')
        })
        .map(|c| match c {
            'ך' => 'כ',
            'ם' => 'מ',
            'ן' => 'נ',
            'ף' => 'פ',
            'ץ' => 'צ',
            _ => c,
        })
        .nfc()
        .collect()
}

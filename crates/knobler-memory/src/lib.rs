//! Scoped memory for KNOBLER (MEM-01, MEM-02, MEM-03).
//!
//! Every memory belongs to the owner scope or to exactly one project and
//! records its source, author, date, visibility and trust. A correction adds
//! a new version that supersedes the old one; nothing is deleted. Writes
//! derived from untrusted sources (web pages, files, imports, or any write
//! carrying tainted inputs) are quarantined until the owner validates them.
//! Canonical memory exports as portable JSONL plus Markdown. The full-text
//! index is derived from active memories and can be rebuilt at any time.

pub mod eval;
mod export;
mod json;
pub mod text;

#[cfg(test)]
mod tests;

pub use export::{EXPORT_FORMAT, JSONL_FILE, MANIFEST_FILE, MARKDOWN_FILE};
pub use text::Method;

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};

pub const NAME: &str = "knobler-memory";
const SCHEMA: &str = include_str!("schema.sql");
const COLUMNS: &str = "m.seq, m.id, m.lineage, m.project_id, m.kind, m.text, m.text_sha256,
    m.source_kind, m.source_ref, m.author, m.trust, m.tainted_inputs, m.visibility, m.status,
    m.created_at, m.supersedes, m.reason, m.reviewed_by, m.reviewed_at, m.review_note";
/// Upper bound on one memory's text, in bytes.
pub const MAX_TEXT: usize = 64 * 1024;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    Invalid(&'static str),
    NotFound,
    /// The actor may not perform this operation (e.g. an agent validating quarantine).
    Forbidden,
    /// The target is not the current head of its history or not pending review.
    Conflict(&'static str),
    Integrity(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(e) => e.fmt(f),
            Self::Io(e) => e.fmt(f),
            Self::Invalid(d) => write!(f, "invalid memory operation: {d}"),
            Self::NotFound => write!(f, "memory not found"),
            Self::Forbidden => write!(f, "operation not permitted for this actor"),
            Self::Conflict(d) => write!(f, "memory conflict: {d}"),
            Self::Integrity(d) => write!(f, "memory integrity failure: {d}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Where a memory applies. Owner memories are visible from every project;
/// project memories only from their own project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Scope {
    Owner,
    Project(String),
}

impl Scope {
    fn project_id(&self) -> Option<&str> {
        match self {
            Self::Owner => None,
            Self::Project(p) => Some(p),
        }
    }
}

macro_rules! str_enum {
    ($name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
            pub fn parse(text: &str) -> Option<Self> {
                match text { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

str_enum!(Kind { Decision = "decision", Fact = "fact", Preference = "preference", Note = "note" });
str_enum!(Visibility { Agents = "agents", OwnerOnly = "owner_only" });
str_enum!(Trust { Trusted = "trusted", Untrusted = "untrusted" });
str_enum!(Status { Active = "active", Quarantined = "quarantined", Rejected = "rejected", Superseded = "superseded" });

/// Origin of the content of a write.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Source {
    /// Typed or approved by the owner. Requires [`Actor::Owner`].
    Owner,
    /// Produced by an agent from trusted context (the agent's name).
    Agent(String),
    /// Output of a local tool (the tool's name).
    Tool(String),
    /// Content of a web page (its URL). Always untrusted.
    Web(String),
    /// Content of a file (its path). Always untrusted: files can carry injected text.
    File(String),
    /// Imported from outside KNOBLER (its origin). Always untrusted.
    Import(String),
}

impl Source {
    fn parts(&self) -> (&'static str, &str) {
        match self {
            Self::Owner => ("owner", ""),
            Self::Agent(r) => ("agent", r),
            Self::Tool(r) => ("tool", r),
            Self::Web(r) => ("web", r),
            Self::File(r) => ("file", r),
            Self::Import(r) => ("import", r),
        }
    }

    fn from_parts(kind: &str, r: String) -> Option<Self> {
        Some(match kind {
            "owner" => Self::Owner,
            "agent" => Self::Agent(r),
            "tool" => Self::Tool(r),
            "web" => Self::Web(r),
            "file" => Self::File(r),
            "import" => Self::Import(r),
            _ => return None,
        })
    }

    fn untrusted(&self) -> bool {
        matches!(self, Self::Web(_) | Self::File(_) | Self::Import(_))
    }
}

/// Who performs an operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Actor {
    Owner,
    Agent(String),
}

impl Actor {
    fn render(&self) -> String {
        match self {
            Self::Owner => "owner".into(),
            Self::Agent(name) => format!("agent:{name}"),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "owner" => Some(Self::Owner),
            _ => text
                .strip_prefix("agent:")
                .filter(|n| !n.is_empty())
                .map(|n| Self::Agent(n.into())),
        }
    }
}

/// Who reads, and from which project context. Readers see the owner scope
/// plus at most one project. Agents never see owner-only memories and never
/// see quarantined or rejected content.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Reader {
    Owner { project: Option<String> },
    Agent { name: String, project: String },
}

impl Reader {
    fn project(&self) -> Option<&str> {
        match self {
            Self::Owner { project } => project.as_deref(),
            Self::Agent { project, .. } => Some(project),
        }
    }

    fn is_owner(&self) -> bool {
        matches!(self, Self::Owner { .. })
    }

    fn sees(&self, m: &Memory) -> bool {
        let in_scope = match &m.scope {
            Scope::Owner => true,
            Scope::Project(p) => self.project() == Some(p.as_str()),
        };
        in_scope
            && (self.is_owner()
                || (m.visibility == Visibility::Agents
                    && matches!(m.status, Status::Active | Status::Superseded)))
    }
}

/// A new memory.
#[derive(Clone, Debug)]
pub struct NewMemory<'a> {
    pub scope: Scope,
    pub kind: Kind,
    pub text: &'a str,
    pub source: Source,
    pub author: Actor,
    /// RFC 3339 time of the write, supplied by the daemon clock.
    pub at: &'a str,
    pub visibility: Visibility,
    /// Untrusted inputs that influenced this write (URLs, file paths, run ids).
    /// Any entry makes the write untrusted.
    pub tainted_inputs: Vec<String>,
}

/// A correction of the current version of a memory.
#[derive(Clone, Debug)]
pub struct Correction<'a> {
    pub text: &'a str,
    pub source: Source,
    pub author: Actor,
    pub at: &'a str,
    pub reason: &'a str,
    pub tainted_inputs: Vec<String>,
}

/// One stored version.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Memory {
    pub seq: i64,
    pub id: String,
    /// Id of the first version of this memory's history.
    pub lineage: String,
    pub scope: Scope,
    pub kind: Kind,
    /// Original text, byte for byte.
    pub text: String,
    pub text_sha256: String,
    pub source: Source,
    pub author: Actor,
    pub trust: Trust,
    pub tainted_inputs: Vec<String>,
    pub visibility: Visibility,
    pub status: Status,
    pub created_at: String,
    pub supersedes: Option<String>,
    pub reason: Option<String>,
    pub reviewed_by: Option<String>,
    pub reviewed_at: Option<String>,
    pub review_note: Option<String>,
}

impl Memory {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        let bad = |i: usize| {
            rusqlite::Error::InvalidColumnType(i, "memory".into(), rusqlite::types::Type::Text)
        };
        let project: Option<String> = row.get(3)?;
        let kind: String = row.get(4)?;
        let source_kind: String = row.get(7)?;
        let author: String = row.get(9)?;
        let trust: String = row.get(10)?;
        let tainted: String = row.get(11)?;
        let visibility: String = row.get(12)?;
        let status: String = row.get(13)?;
        Ok(Self {
            seq: row.get(0)?,
            id: row.get(1)?,
            lineage: row.get(2)?,
            scope: project.map_or(Scope::Owner, Scope::Project),
            kind: Kind::parse(&kind).ok_or_else(|| bad(4))?,
            text: row.get(5)?,
            text_sha256: row.get(6)?,
            source: Source::from_parts(&source_kind, row.get(8)?).ok_or_else(|| bad(7))?,
            author: Actor::parse(&author).ok_or_else(|| bad(9))?,
            trust: Trust::parse(&trust).ok_or_else(|| bad(10))?,
            tainted_inputs: split_list(&tainted),
            visibility: Visibility::parse(&visibility).ok_or_else(|| bad(12))?,
            status: Status::parse(&status).ok_or_else(|| bad(13))?,
            created_at: row.get(14)?,
            supersedes: row.get(15)?,
            reason: row.get(16)?,
            reviewed_by: row.get(17)?,
            reviewed_at: row.get(18)?,
            review_note: row.get(19)?,
        })
    }
}

fn join_list(items: &[String]) -> String {
    items.join("\n")
}

fn split_list(text: &str) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n').map(str::to_owned).collect()
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A search result. `memory.text` is the original text.
#[derive(Clone, Debug)]
pub struct Hit {
    pub memory: Memory,
    pub score: f64,
}

/// Owner's decision on a quarantined write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Review {
    Accept,
    Reject,
}

pub struct MemoryStore {
    db: Connection,
}

impl MemoryStore {
    /// Open or create a memory database in WAL mode.
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        let mode: String = db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        if mode != "wal" {
            return Err(Error::Invalid("SQLite WAL mode unavailable"));
        }
        db.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;")?;
        Self::init(db)
    }

    /// In-memory database for tests and evaluation.
    pub fn open_in_memory() -> Result<Self> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        Self::init(db)
    }

    fn init(db: Connection) -> Result<Self> {
        db.execute_batch(SCHEMA)?;
        let store = Self { db };
        store.verify()?;
        Ok(store)
    }

    fn tx(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    /// Write a memory. Untrusted writes, and agent writes into the owner
    /// scope or marked owner-only, are quarantined until the owner reviews them.
    pub fn write(&mut self, new: NewMemory<'_>) -> Result<Memory> {
        if let Scope::Project(p) = &new.scope {
            if p.is_empty() {
                return Err(Error::Invalid("empty project id"));
            }
        }
        check_write(new.text, &new.source, &new.author, new.at)?;
        check_tainted(&new.tainted_inputs)?;
        let trust = trust_of(&new.source, &new.tainted_inputs);
        let needs_owner = matches!(new.author, Actor::Agent(_))
            && (new.scope == Scope::Owner || new.visibility == Visibility::OwnerOnly);
        let status = if trust == Trust::Untrusted || needs_owner {
            Status::Quarantined
        } else {
            Status::Active
        };
        let tx = self.tx()?;
        let seq = next_seq(&tx)?;
        let id = format!("mem-{seq}");
        let m = Memory {
            seq,
            id: id.clone(),
            lineage: id,
            scope: new.scope,
            kind: new.kind,
            text: new.text.to_owned(),
            text_sha256: sha256_hex(new.text.as_bytes()),
            source: new.source,
            author: new.author,
            trust,
            tainted_inputs: new.tainted_inputs,
            visibility: new.visibility,
            status,
            created_at: new.at.to_owned(),
            supersedes: None,
            reason: None,
            reviewed_by: None,
            reviewed_at: None,
            review_note: None,
        };
        insert(&tx, &m)?;
        if status == Status::Active {
            index(&tx, &m)?;
        }
        tx.commit()?;
        Ok(m)
    }

    /// Correct the current version of a memory. The old version is kept and
    /// marked superseded; an untrusted correction waits in quarantine and the
    /// old version stays current until the owner accepts it.
    pub fn correct(&mut self, reader: &Reader, id: &str, c: Correction<'_>) -> Result<Memory> {
        check_write(c.text, &c.source, &c.author, c.at)?;
        check_tainted(&c.tainted_inputs)?;
        if c.reason.trim().is_empty() {
            return Err(Error::Invalid("a correction needs a reason"));
        }
        let tx = self.tx()?;
        let old = get(&tx, id)?.ok_or(Error::NotFound)?;
        // Do not distinguish a hidden id from a missing one, even when the
        // hidden record is quarantined or superseded. In particular, callers
        // must not use a guessed id to mutate another project's history.
        if !reader.sees(&old) {
            return Err(Error::NotFound);
        }
        if old.status != Status::Active {
            return Err(Error::Conflict("only the current version can be corrected"));
        }
        let trust = trust_of(&c.source, &c.tainted_inputs);
        let needs_owner = matches!(c.author, Actor::Agent(_))
            && (old.scope == Scope::Owner || old.visibility == Visibility::OwnerOnly);
        let status = if trust == Trust::Untrusted || needs_owner {
            Status::Quarantined
        } else {
            Status::Active
        };
        let seq = next_seq(&tx)?;
        let m = Memory {
            seq,
            id: format!("mem-{seq}"),
            lineage: old.lineage.clone(),
            scope: old.scope.clone(),
            kind: old.kind,
            text: c.text.to_owned(),
            text_sha256: sha256_hex(c.text.as_bytes()),
            source: c.source,
            author: c.author,
            trust,
            tainted_inputs: c.tainted_inputs,
            visibility: old.visibility,
            status,
            created_at: c.at.to_owned(),
            supersedes: Some(old.id.clone()),
            reason: Some(c.reason.to_owned()),
            reviewed_by: None,
            reviewed_at: None,
            review_note: None,
        };
        if status == Status::Active {
            set_status(&tx, &old, Status::Superseded)?;
        }
        insert(&tx, &m)?;
        if status == Status::Active {
            index(&tx, &m)?;
        }
        tx.commit()?;
        Ok(m)
    }

    /// Owner review of a quarantined write. Only [`Actor::Owner`] may review.
    pub fn review(
        &mut self,
        id: &str,
        decision: Review,
        by: &Actor,
        at: &str,
        note: Option<&str>,
    ) -> Result<Memory> {
        if *by != Actor::Owner {
            return Err(Error::Forbidden);
        }
        if at.is_empty() {
            return Err(Error::Invalid("missing review time"));
        }
        let tx = self.tx()?;
        let mut m = get(&tx, id)?.ok_or(Error::NotFound)?;
        if m.status != Status::Quarantined {
            return Err(Error::Conflict("not pending review"));
        }
        let status = match decision {
            Review::Reject => Status::Rejected,
            Review::Accept => {
                if let Some(prev) = &m.supersedes {
                    let old = get(&tx, prev)?.ok_or(Error::NotFound)?;
                    if old.status != Status::Active {
                        return Err(Error::Conflict(
                            "the corrected version is no longer current",
                        ));
                    }
                    set_status(&tx, &old, Status::Superseded)?;
                }
                Status::Active
            }
        };
        tx.execute(
            "UPDATE memory SET status=?2, reviewed_by=?3, reviewed_at=?4, review_note=?5 WHERE id=?1",
            params![id, status.as_str(), by.render(), at, note],
        )?;
        m.status = status;
        m.reviewed_by = Some(by.render());
        m.reviewed_at = Some(at.to_owned());
        m.review_note = note.map(str::to_owned);
        if status == Status::Active {
            index(&tx, &m)?;
        }
        tx.commit()?;
        Ok(m)
    }

    /// One version by id, if the reader may see it.
    pub fn get(&self, reader: &Reader, id: &str) -> Result<Option<Memory>> {
        Ok(get(&self.db, id)?.filter(|m| reader.sees(m)))
    }

    /// Every version of the history that contains `id`, oldest first,
    /// limited to what the reader may see.
    pub fn history(&self, reader: &Reader, id: &str) -> Result<Vec<Memory>> {
        let Some(m) = get(&self.db, id)? else {
            return Ok(Vec::new());
        };
        if !reader.sees(&m) {
            return Ok(Vec::new());
        }
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM memory m WHERE m.lineage=?1 ORDER BY m.seq"
        ))?;
        let rows = stmt
            .query_map([&m.lineage], Memory::from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter(|m| reader.sees(m)).collect())
    }

    /// Current memories visible to the reader, newest first, optionally one kind.
    pub fn list(&self, reader: &Reader, kind: Option<Kind>) -> Result<Vec<Memory>> {
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM memory m WHERE m.status='active'
               AND (m.project_id IS NULL OR m.project_id = ?1)
               AND (?2 OR m.visibility = 'agents')
               AND (?3 IS NULL OR m.kind = ?3)
             ORDER BY m.seq DESC"
        ))?;
        let rows = stmt
            .query_map(
                params![reader.project(), reader.is_owner(), kind.map(Kind::as_str)],
                Memory::from_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows.into_iter().filter(|m| reader.sees(m)).collect())
    }

    /// Writes waiting for the owner's review, oldest first. Owner only.
    pub fn pending(&self, reader: &Reader) -> Result<Vec<Memory>> {
        if !reader.is_owner() {
            return Err(Error::Forbidden);
        }
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM memory m WHERE m.status='quarantined' ORDER BY m.seq"
        ))?;
        Ok(stmt
            .query_map([], Memory::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Hebrew-aware search with the default method.
    pub fn search(&self, reader: &Reader, query: &str, limit: u32) -> Result<Vec<Hit>> {
        self.search_with(reader, query, limit, Method::DEFAULT)
    }

    /// Search with an explicit method (used by the judged evaluation).
    /// Only active memories in the reader's scope are considered.
    pub fn search_with(
        &self,
        reader: &Reader,
        query: &str,
        limit: u32,
        method: Method,
    ) -> Result<Vec<Hit>> {
        let Some(expr) = text::match_expression(query, method) else {
            return Ok(Vec::new());
        };
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS}, bm25(memory_fts, 1.0, 1.0, 0.5) AS score
             FROM memory_fts JOIN memory m ON m.seq = memory_fts.rowid
             WHERE memory_fts MATCH ?1 AND m.status='active'
               AND (m.project_id IS NULL OR m.project_id = ?2)
               AND (?3 OR m.visibility = 'agents')
             ORDER BY score, m.seq DESC LIMIT ?4"
        ))?;
        let rows = stmt
            .query_map(
                params![expr, reader.project(), reader.is_owner(), limit],
                |row| {
                    Ok(Hit {
                        memory: Memory::from_row(row)?,
                        score: row.get(20)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // Defence in depth: the SQL filter and the reader rule must agree.
        Ok(rows
            .into_iter()
            .filter(|h| reader.sees(&h.memory))
            .collect())
    }

    /// Drop and rebuild the derived full-text index from active memories.
    pub fn rebuild_index(&mut self) -> Result<()> {
        let tx = self.tx()?;
        tx.execute("DELETE FROM memory_fts", [])?;
        for m in all(&tx)? {
            if m.status == Status::Active {
                index(&tx, &m)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Check text digests and history links.
    pub fn verify(&self) -> Result<usize> {
        let rows = all(&self.db)?;
        check_records(&rows)?;
        Ok(rows.len())
    }

    fn all(&self) -> Result<Vec<Memory>> {
        all(&self.db)
    }
}

fn check_write(text: &str, source: &Source, author: &Actor, at: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(Error::Invalid("empty memory text"));
    }
    if text.len() > MAX_TEXT {
        return Err(Error::Invalid("memory text too long"));
    }
    if at.is_empty() {
        return Err(Error::Invalid("missing date"));
    }
    if *source == Source::Owner && *author != Actor::Owner {
        return Err(Error::Forbidden);
    }
    if let Actor::Agent(name) = author {
        if name.is_empty() {
            return Err(Error::Invalid("empty agent name"));
        }
    }
    Ok(())
}

fn check_tainted(items: &[String]) -> Result<()> {
    if items
        .iter()
        .any(|i| i.trim().is_empty() || i.contains('\n'))
    {
        return Err(Error::Invalid(
            "tainted input must be a non-empty single line",
        ));
    }
    Ok(())
}

fn trust_of(source: &Source, tainted: &[String]) -> Trust {
    if source.untrusted() || !tainted.is_empty() {
        Trust::Untrusted
    } else {
        Trust::Trusted
    }
}

fn next_seq(db: &Connection) -> Result<i64> {
    Ok(
        db.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM memory", [], |r| {
            r.get(0)
        })?,
    )
}

fn get(db: &Connection, id: &str) -> Result<Option<Memory>> {
    Ok(db
        .query_row(
            &format!("SELECT {COLUMNS} FROM memory m WHERE m.id=?1"),
            [id],
            Memory::from_row,
        )
        .optional()?)
}

fn all(db: &Connection) -> Result<Vec<Memory>> {
    let mut stmt = db.prepare(&format!("SELECT {COLUMNS} FROM memory m ORDER BY m.seq"))?;
    Ok(stmt
        .query_map([], Memory::from_row)?
        .collect::<rusqlite::Result<_>>()?)
}

fn insert(db: &Connection, m: &Memory) -> Result<()> {
    let (source_kind, source_ref) = m.source.parts();
    db.execute(
        "INSERT INTO memory VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20)",
        params![
            m.seq,
            m.id,
            m.lineage,
            m.scope.project_id(),
            m.kind.as_str(),
            m.text,
            m.text_sha256,
            source_kind,
            source_ref,
            m.author.render(),
            m.trust.as_str(),
            join_list(&m.tainted_inputs),
            m.visibility.as_str(),
            m.status.as_str(),
            m.created_at,
            m.supersedes,
            m.reason,
            m.reviewed_by,
            m.reviewed_at,
            m.review_note,
        ],
    )?;
    Ok(())
}

fn set_status(db: &Connection, m: &Memory, status: Status) -> Result<()> {
    db.execute(
        "UPDATE memory SET status=?2 WHERE id=?1",
        params![m.id, status.as_str()],
    )?;
    if m.status == Status::Active && status != Status::Active {
        db.execute("DELETE FROM memory_fts WHERE rowid=?1", [m.seq])?;
    }
    Ok(())
}

fn index(db: &Connection, m: &Memory) -> Result<()> {
    let (norm, variants) = text::index_columns(&m.text);
    db.execute(
        "INSERT INTO memory_fts(rowid, raw, norm, variants) VALUES (?1, ?2, ?3, ?4)",
        params![m.seq, m.text, norm, variants],
    )?;
    Ok(())
}

/// Structural checks shared by open and import.
fn check_records(rows: &[Memory]) -> Result<()> {
    use std::collections::HashMap;
    let mut by_id: HashMap<&str, &Memory> = HashMap::new();
    let mut active: HashMap<&str, &str> = HashMap::new();
    for m in rows {
        let fail = |d: &str| Err(Error::Integrity(format!("{}: {d}", m.id)));
        if sha256_hex(m.text.as_bytes()) != m.text_sha256 {
            return fail("text digest");
        }
        if trust_of(&m.source, &m.tainted_inputs) != m.trust {
            return fail("trust does not follow source");
        }
        if check_tainted(&m.tainted_inputs).is_err() {
            return fail("bad tainted input");
        }
        if m.source == Source::Owner && m.author != Actor::Owner {
            return fail("owner source without owner author");
        }
        let needs_owner = matches!(m.author, Actor::Agent(_))
            && (m.scope == Scope::Owner || m.visibility == Visibility::OwnerOnly);
        if (m.trust == Trust::Untrusted || needs_owner)
            && m.status == Status::Active
            && m.reviewed_by.as_deref() != Some("owner")
        {
            return fail("untrusted memory active without owner review");
        }
        match &m.supersedes {
            None => {
                if m.lineage != m.id {
                    return fail("history root");
                }
            }
            Some(prev) => match by_id.get(prev.as_str()) {
                Some(p) if p.lineage == m.lineage && p.scope == m.scope && p.seq < m.seq => {}
                _ => return fail("history link"),
            },
        }
        if m.status == Status::Active && active.insert(&m.lineage, &m.id).is_some() {
            return fail("two current versions");
        }
        by_id.insert(&m.id, m);
    }
    Ok(())
}

//! Canonical, portable memory: `memory.jsonl` (one version per line, oldest
//! first; the import source), `memory.md` (the same history for people) and
//! `MANIFEST.txt` (format line and SHA-256 of both files).

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::json::{self, Value};
use crate::{
    Actor, Error, Kind, Memory, MemoryStore, Result, Scope, Source, Status, Trust, Visibility,
    check_records, index, insert, sha256_hex,
};

pub const EXPORT_FORMAT: &str = "knobler-memory v1";
pub const JSONL_FILE: &str = "memory.jsonl";
pub const MARKDOWN_FILE: &str = "memory.md";
pub const MANIFEST_FILE: &str = "MANIFEST.txt";
/// Upper bound on an imported JSONL file.
const MAX_IMPORT: u64 = 512 * 1024 * 1024;

fn opt(v: &Option<String>) -> Value {
    v.clone().map_or(Value::Null, Value::Str)
}

pub(crate) fn to_line(m: &Memory) -> String {
    let (source_kind, source_ref) = m.source.parts();
    json::object(&[
        ("seq", Value::Int(m.seq)),
        ("id", Value::Str(m.id.clone())),
        ("lineage", Value::Str(m.lineage.clone())),
        (
            "scope",
            Value::Str(
                match m.scope {
                    Scope::Owner => "owner",
                    Scope::Project(_) => "project",
                }
                .into(),
            ),
        ),
        ("project", opt(&m.scope.project_id().map(str::to_owned))),
        ("kind", Value::Str(m.kind.as_str().into())),
        ("status", Value::Str(m.status.as_str().into())),
        ("trust", Value::Str(m.trust.as_str().into())),
        ("visibility", Value::Str(m.visibility.as_str().into())),
        ("source", Value::Str(source_kind.into())),
        ("source_ref", Value::Str(source_ref.into())),
        ("author", Value::Str(m.author.render())),
        ("created_at", Value::Str(m.created_at.clone())),
        ("text", Value::Str(m.text.clone())),
        ("text_sha256", Value::Str(m.text_sha256.clone())),
        ("tainted_inputs", Value::List(m.tainted_inputs.clone())),
        ("supersedes", opt(&m.supersedes)),
        ("reason", opt(&m.reason)),
        ("reviewed_by", opt(&m.reviewed_by)),
        ("reviewed_at", opt(&m.reviewed_at)),
        ("review_note", opt(&m.review_note)),
    ])
}

fn from_line(line: &str) -> Option<Memory> {
    let mut fields = json::parse_object(line)?;
    let mut take = |key: &str| -> Option<Value> {
        let i = fields.iter().position(|(k, _)| k == key)?;
        Some(fields.swap_remove(i).1)
    };
    let s = |v: Option<Value>| match v? {
        Value::Str(s) => Some(s),
        _ => None,
    };
    let o = |v: Option<Value>| -> Option<Option<String>> {
        match v? {
            Value::Str(s) => Some(Some(s)),
            Value::Null => Some(None),
            _ => None,
        }
    };
    let seq = match take("seq")? {
        Value::Int(n) if n > 0 => n,
        _ => return None,
    };
    let id = s(take("id"))?;
    let lineage = s(take("lineage"))?;
    let scope_kind = s(take("scope"))?;
    let project = o(take("project"))?;
    let scope = match (scope_kind.as_str(), project) {
        ("owner", None) => Scope::Owner,
        ("project", Some(p)) if !p.is_empty() => Scope::Project(p),
        _ => return None,
    };
    let m = Memory {
        seq,
        id,
        lineage,
        scope,
        kind: Kind::parse(&s(take("kind"))?)?,
        status: Status::parse(&s(take("status"))?)?,
        trust: Trust::parse(&s(take("trust"))?)?,
        visibility: Visibility::parse(&s(take("visibility"))?)?,
        source: {
            let kind = s(take("source"))?;
            Source::from_parts(&kind, s(take("source_ref"))?)?
        },
        author: Actor::parse(&s(take("author"))?)?,
        created_at: s(take("created_at"))?,
        text: s(take("text"))?,
        text_sha256: s(take("text_sha256"))?,
        tainted_inputs: match take("tainted_inputs")? {
            Value::List(items) => items,
            _ => return None,
        },
        supersedes: o(take("supersedes"))?,
        reason: o(take("reason"))?,
        reviewed_by: o(take("reviewed_by"))?,
        reviewed_at: o(take("reviewed_at"))?,
        review_note: o(take("review_note"))?,
    };
    fields.is_empty().then_some(m)
}

fn status_he(s: Status) -> &'static str {
    match s {
        Status::Active => "בתוקף",
        Status::Quarantined => "בהסגר, ממתין לאישור הבעלים",
        Status::Rejected => "נדחה",
        Status::Superseded => "הוחלף בתיקון",
    }
}

fn kind_he(k: Kind) -> &'static str {
    match k {
        Kind::Decision => "החלטה",
        Kind::Fact => "עובדה",
        Kind::Preference => "העדפה",
        Kind::Note => "הערה",
    }
}

/// Fence longer than any backtick run in the text, so the text is kept verbatim.
fn fence(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    "`".repeat((longest + 1).max(3))
}

fn markdown(rows: &[Memory]) -> String {
    let mut out = format!(
        "# זיכרון KNOBLER\n\nפורמט: `{EXPORT_FORMAT}` · גרסאות: {}\n",
        rows.len()
    );
    let mut scopes: Vec<&Scope> = Vec::new();
    for m in rows {
        if !scopes.contains(&&m.scope) {
            scopes.push(&m.scope);
        }
    }
    scopes.sort_by_key(|s| s.project_id().map(str::to_owned));
    for scope in scopes {
        match scope {
            Scope::Owner => out.push_str("\n## היקף: בעלים\n"),
            Scope::Project(p) => {
                let _ = write!(out, "\n## היקף: פרויקט `{p}`\n");
            }
        }
        for m in rows.iter().filter(|m| &m.scope == scope) {
            let (source_kind, source_ref) = m.source.parts();
            let _ = write!(
                out,
                "\n### `{}` · {} · {}\n\n- מקור: `{source_kind}`{}\n- כותב: `{}`\n- תאריך: `{}`\n- הרשאה: `{}`\n- אמינות: `{}`\n",
                m.id,
                kind_he(m.kind),
                status_he(m.status),
                if source_ref.is_empty() {
                    String::new()
                } else {
                    format!(" `{source_ref}`")
                },
                m.author.render(),
                m.created_at,
                m.visibility.as_str(),
                m.trust.as_str(),
            );
            for input in &m.tainted_inputs {
                let _ = writeln!(out, "- קלט לא מהימן: `{input}`");
            }
            if let Some(prev) = &m.supersedes {
                let _ = writeln!(out, "- מתקן את: `{prev}`");
            }
            if let Some(reason) = &m.reason {
                let _ = writeln!(out, "- סיבת התיקון: {reason}");
            }
            if let (Some(by), Some(at)) = (&m.reviewed_by, &m.reviewed_at) {
                let _ = writeln!(out, "- נבדק על ידי `{by}` ב־`{at}`");
            }
            let f = fence(&m.text);
            let _ = write!(out, "\n{f}text\n{}\n{f}\n", m.text);
        }
    }
    out
}

impl MemoryStore {
    /// Write the canonical files into an empty or new directory.
    pub fn export(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        if fs::read_dir(dir)?.next().is_some() {
            return Err(Error::Invalid("export directory is not empty"));
        }
        let rows = self.all()?;
        check_records(&rows)?;
        let mut jsonl = String::new();
        for m in &rows {
            jsonl.push_str(&to_line(m));
            jsonl.push('\n');
        }
        let md = markdown(&rows);
        fs::write(dir.join(JSONL_FILE), &jsonl)?;
        fs::write(dir.join(MARKDOWN_FILE), &md)?;
        fs::write(
            dir.join(MANIFEST_FILE),
            format!(
                "{EXPORT_FORMAT}\nversions {}\nsha256 {JSONL_FILE} {}\nsha256 {MARKDOWN_FILE} {}\n",
                rows.len(),
                sha256_hex(jsonl.as_bytes()),
                sha256_hex(md.as_bytes())
            ),
        )?;
        Ok(())
    }

    /// Load canonical JSONL into an empty store and rebuild the index.
    /// The manifest digest is checked when a manifest is present.
    pub fn import(&mut self, dir: &Path) -> Result<usize> {
        let path = dir.join(JSONL_FILE);
        if !fs::symlink_metadata(&path)?.is_file() || fs::metadata(&path)?.len() > MAX_IMPORT {
            return Err(Error::Integrity("export jsonl".into()));
        }
        let bytes = fs::read(&path)?;
        let manifest = dir.join(MANIFEST_FILE);
        if manifest.exists() {
            let text = fs::read_to_string(&manifest)?;
            let mut lines = text.lines();
            if lines.next() != Some(EXPORT_FORMAT) {
                return Err(Error::Integrity("export format".into()));
            }
            let want = format!("sha256 {JSONL_FILE} {}", sha256_hex(&bytes));
            if !lines.any(|l| l == want) {
                return Err(Error::Integrity("export jsonl digest".into()));
            }
        }
        let text = String::from_utf8(bytes).map_err(|_| Error::Integrity("export utf-8".into()))?;
        let mut rows = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let m = from_line(line)
                .ok_or_else(|| Error::Integrity(format!("{JSONL_FILE} line {}", n + 1)))?;
            if rows.last().is_some_and(|p: &Memory| p.seq >= m.seq) {
                return Err(Error::Integrity(format!(
                    "{JSONL_FILE} line {} order",
                    n + 1
                )));
            }
            rows.push(m);
        }
        check_records(&rows)?;
        let tx = self.tx()?;
        let existing: i64 = tx.query_row("SELECT COUNT(*) FROM memory", [], |r| r.get(0))?;
        if existing != 0 {
            return Err(Error::Invalid("import requires an empty store"));
        }
        for m in &rows {
            insert(&tx, m)?;
            if m.status == Status::Active {
                index(&tx, m)?;
            }
        }
        tx.commit()?;
        Ok(rows.len())
    }
}

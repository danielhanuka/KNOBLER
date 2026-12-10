//! Hash-chained, append-only audit log (JSON lines). Each record carries the hash of the previous one, so
//! a removed, reordered or edited line breaks [`verify`]. The file lives in the provider's state
//! directory, which no sandbox can read or write.

use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// One decoded record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub seq: u64,
    pub ts_ms: u128,
    pub sandbox: String,
    pub kind: String,
    pub decision: String,
    pub detail: String,
    pub prev: String,
    pub hash: String,
}

struct Inner {
    path: PathBuf,
    seq: u64,
    prev: String,
}

/// Shared handle; cheap to clone (the egress proxy threads hold one).
#[derive(Clone)]
pub struct AuditLog(Arc<Mutex<Inner>>);

impl AuditLog {
    /// Open (or create) the log, continuing an existing chain.
    pub fn open(path: &Path) -> std::io::Result<AuditLog> {
        let (mut seq, mut prev) = (0, GENESIS.to_string());
        if path.exists() {
            // never let our next record share a line with a partial one
            let bytes = std::fs::read(path)?;
            if bytes.last().is_some_and(|b| *b != b'\n') {
                OpenOptions::new()
                    .append(true)
                    .open(path)?
                    .write_all(b"\n")?;
            }
            for r in read(path)? {
                seq = r.seq;
                prev = r.hash;
            }
        }
        Ok(AuditLog(Arc::new(Mutex::new(Inner {
            path: path.to_path_buf(),
            seq,
            prev,
        }))))
    }

    pub fn path(&self) -> PathBuf {
        self.0.lock().map(|g| g.path.clone()).unwrap_or_default()
    }

    /// Append a record and return its sequence number.
    pub fn append(
        &self,
        sandbox: &str,
        kind: &str,
        decision: &str,
        detail: &str,
    ) -> std::io::Result<u64> {
        let mut g = self
            .0
            .lock()
            .map_err(|_| std::io::Error::other("audit lock poisoned"))?;
        let seq = g.seq + 1;
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let body = body(seq, ts_ms, sandbox, kind, decision, detail, &g.prev);
        let hash = hex(&Sha256::digest(body.as_bytes()));
        let line = format!("{},\"hash\":\"{}\"}}\n", &body[..body.len() - 1], hash);
        let mut f = OpenOptions::new().create(true).append(true).open(&g.path)?;
        f.write_all(line.as_bytes())?;
        f.sync_data()?;
        g.seq = seq;
        g.prev = hash;
        Ok(seq)
    }
}

fn body(
    seq: u64,
    ts_ms: u128,
    sandbox: &str,
    kind: &str,
    decision: &str,
    detail: &str,
    prev: &str,
) -> String {
    format!(
        "{{\"seq\":{seq},\"ts_ms\":{ts_ms},\"sandbox\":{},\"kind\":{},\"decision\":{},\"detail\":{},\"prev\":\"{prev}\"}}",
        json_str(sandbox),
        json_str(kind),
        json_str(decision),
        json_str(detail)
    )
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Minimal reader for the exact format written above (flat object, string and integer values).
fn parse_line(line: &str) -> Option<Record> {
    let mut fields = std::collections::HashMap::new();
    let b = line.trim().strip_prefix('{')?.strip_suffix('}')?;
    let mut it = b.chars().peekable();
    loop {
        if it.peek() != Some(&'"') {
            return None;
        }
        let k = read_string(&mut it)?;
        if it.next()? != ':' {
            return None;
        }
        let v = if it.peek() == Some(&'"') {
            read_string(&mut it)?
        } else {
            let mut n = String::new();
            while let Some(c) = it.peek().copied().filter(|c| c.is_ascii_digit()) {
                n.push(c);
                it.next();
            }
            n
        };
        fields.insert(k, v);
        match it.next() {
            Some(',') => continue,
            None => break,
            _ => return None,
        }
    }
    let g = |k: &str| fields.get(k).cloned();
    Some(Record {
        seq: g("seq")?.parse().ok()?,
        ts_ms: g("ts_ms")?.parse().ok()?,
        sandbox: g("sandbox")?,
        kind: g("kind")?,
        decision: g("decision")?,
        detail: g("detail")?,
        prev: g("prev")?,
        hash: g("hash")?,
    })
}

fn read_string(it: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    if it.next()? != '"' {
        return None;
    }
    let mut s = String::new();
    loop {
        match it.next()? {
            '"' => return Some(s),
            '\\' => match it.next()? {
                'n' => s.push('\n'),
                'r' => s.push('\r'),
                't' => s.push('\t'),
                'u' => {
                    let h: String = (0..4).filter_map(|_| it.next()).collect();
                    s.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                }
                c => s.push(c),
            },
            c => s.push(c),
        }
    }
}

/// Read every record (no verification).
pub fn read(path: &Path) -> std::io::Result<Vec<Record>> {
    Ok(read_lines(path)?
        .into_iter()
        .filter_map(|(_, r)| r)
        .collect())
}

/// Every non-empty line with its number and, if it parses, its record.
fn read_lines(path: &Path) -> std::io::Result<Vec<(usize, Option<Record>)>> {
    let mut out = Vec::new();
    for (n, line) in BufReader::new(File::open(path)?).lines().enumerate() {
        let line = line?;
        if !line.trim().is_empty() {
            out.push((n + 1, parse_line(&line)));
        }
    }
    Ok(out)
}

/// Verify the whole chain; returns the number of records or where it first breaks. An unreadable line
/// (for example one appended by something other than [`AuditLog`]) breaks the chain.
pub fn verify(path: &Path) -> std::result::Result<u64, String> {
    let lines = read_lines(path).map_err(|e| e.to_string())?;
    let mut prev = GENESIS.to_string();
    for (i, (line_no, r)) in lines.iter().enumerate() {
        let expect_seq = i as u64 + 1;
        let Some(r) = r else {
            return Err(format!("audit chain broken at line {line_no}: unreadable"));
        };
        let h = hex(&Sha256::digest(
            body(
                r.seq,
                r.ts_ms,
                &r.sandbox,
                &r.kind,
                &r.decision,
                &r.detail,
                &r.prev,
            )
            .as_bytes(),
        ));
        if r.seq != expect_seq || r.prev != prev || h != r.hash {
            return Err(format!("audit chain broken at record {expect_seq}"));
        }
        prev = r.hash.clone();
    }
    Ok(lines.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_verifies_and_detects_tampering() {
        let d = std::env::temp_dir().join(format!("knobler-audit-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("audit.jsonl");
        let _ = std::fs::remove_file(&p);
        let log = AuditLog::open(&p).unwrap();
        log.append("sb1", "exec", "allow", "touch \"x\"\n").unwrap();
        log.append("sb1", "egress", "deny", "evil.example:443")
            .unwrap();
        // reopening continues the chain
        let log2 = AuditLog::open(&p).unwrap();
        assert_eq!(log2.append("sb2", "exec", "deny", "ü").unwrap(), 3);
        assert_eq!(verify(&p), Ok(3));
        let recs = read(&p).unwrap();
        assert_eq!(recs[0].detail, "touch \"x\"\n");
        assert_eq!(recs[2].detail, "ü");
        let text = std::fs::read_to_string(&p)
            .unwrap()
            .replace("evil.example", "good.example");
        std::fs::write(&p, text).unwrap();
        assert_eq!(verify(&p), Err("audit chain broken at record 2".into()));
        // a foreign line, without newline: the log still opens and appends, verification reports it
        let p2 = d.join("audit2.jsonl");
        let _ = std::fs::remove_file(&p2);
        AuditLog::open(&p2)
            .unwrap()
            .append("s", "k", "d", "x")
            .unwrap();
        OpenOptions::new()
            .append(true)
            .open(&p2)
            .unwrap()
            .write_all(b"forged")
            .unwrap();
        assert_eq!(
            AuditLog::open(&p2)
                .unwrap()
                .append("s", "k", "d", "y")
                .unwrap(),
            2
        );
        assert_eq!(read(&p2).unwrap().len(), 2);
        assert_eq!(
            verify(&p2),
            Err("audit chain broken at line 2: unreadable".into())
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}

//! Local line format for cursors, decisions, sessions and phone alerts.
//! Bodies live beside it as `bodies/<pin>-<digest>` so a crash cannot point a
//! cursor at the wrong bytes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::replay::RecordedSession;
use super::types::{FindingClass, IntelError, is_safe_id, percent_decode, percent_encode};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cursor {
    pub etag: String,
    pub digest: String,
    pub at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredChange {
    pub id: String,
    pub pin_id: String,
    pub class: FindingClass,
    pub codes: String,
    pub before: String,
    pub after: String,
    pub changed: bool,
    pub worktree: String,
    pub evidence: String,
    pub replay: String,
    pub at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredAlert {
    pub id: String,
    pub decision_id: String,
    pub before: String,
    pub after: String,
    pub at: u64,
    pub pending: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredBrief {
    pub week: String,
    pub sha256: String,
    pub at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliRecord {
    pub active: String,
    pub candidate: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct State {
    pub cursors: BTreeMap<String, Cursor>,
    pub tokens: BTreeMap<String, String>,
    pub changes: Vec<StoredChange>,
    pub alerts: Vec<StoredAlert>,
    pub briefs: Vec<StoredBrief>,
    pub sessions: Vec<RecordedSession>,
    pub cli: BTreeMap<String, CliRecord>,
}

impl State {
    pub fn load(path: &Path) -> Result<Self, IntelError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        if lines.next() != Some("knobler-intel v1") {
            return Err(IntelError::Validation("state"));
        }
        let mut state = Self::default();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            let kind = parts.next().ok_or(IntelError::Validation("state"))?;
            let fields = parts.map(percent_decode).collect::<Result<Vec<_>, _>>()?;
            let field = |index: usize| -> Result<String, IntelError> {
                fields
                    .get(index)
                    .cloned()
                    .ok_or(IntelError::Validation("state"))
            };
            match kind {
                "c" if fields.len() == 4 => {
                    state.cursors.insert(
                        field(0)?,
                        Cursor {
                            etag: field(1)?,
                            digest: field(2)?,
                            at: parse_u64(&field(3)?)?,
                        },
                    );
                }
                "t" if fields.len() == 2 => {
                    state.tokens.insert(field(0)?, field(1)?);
                }
                "g" if fields.len() == 11 => {
                    state.changes.push(StoredChange {
                        id: field(0)?,
                        pin_id: field(1)?,
                        class: FindingClass::parse(&field(2)?)
                            .ok_or(IntelError::Validation("state"))?,
                        codes: field(3)?,
                        before: field(4)?,
                        after: field(5)?,
                        changed: field(6)? == "1",
                        worktree: field(7)?,
                        evidence: field(8)?,
                        replay: field(9)?,
                        at: parse_u64(&field(10)?)?,
                    });
                }
                "a" if fields.len() == 6 => {
                    state.alerts.push(StoredAlert {
                        id: field(0)?,
                        decision_id: field(1)?,
                        before: field(2)?,
                        after: field(3)?,
                        at: parse_u64(&field(4)?)?,
                        pending: field(5)? == "1",
                    });
                }
                "b" if fields.len() == 3 => {
                    state.briefs.push(StoredBrief {
                        week: field(0)?,
                        sha256: field(1)?,
                        at: parse_u64(&field(2)?)?,
                    });
                }
                "s" if fields.len() == 5 => {
                    state.sessions.push(RecordedSession {
                        provider: field(0)?,
                        id: field(1)?,
                        recorded_version: field(2)?,
                        request: field(3)?,
                        response_sha256: field(4)?,
                    });
                }
                "p" if fields.len() == 4 => {
                    state.cli.insert(
                        field(0)?,
                        CliRecord {
                            active: field(1)?,
                            candidate: field(2)?,
                            status: field(3)?,
                        },
                    );
                }
                _ => return Err(IntelError::Validation("state")),
            }
        }
        Ok(state)
    }

    pub fn save(&self, root: &Path) -> Result<(), IntelError> {
        fs::create_dir_all(root)?;
        let path = root.join("state.txt");
        let tmp = root.join("state.txt.new");
        fs::write(&tmp, self.encode())?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn encode(&self) -> String {
        let mut out = String::from("knobler-intel v1\n");
        for (pin, cursor) in &self.cursors {
            line(
                &mut out,
                "c",
                &[pin, &cursor.etag, &cursor.digest, &cursor.at.to_string()],
            );
        }
        for (decision, token) in &self.tokens {
            line(&mut out, "t", &[decision, token]);
        }
        for change in &self.changes {
            line(
                &mut out,
                "g",
                &[
                    &change.id,
                    &change.pin_id,
                    change.class.as_str(),
                    &change.codes,
                    &change.before,
                    &change.after,
                    if change.changed { "1" } else { "0" },
                    &change.worktree,
                    &change.evidence,
                    &change.replay,
                    &change.at.to_string(),
                ],
            );
        }
        for alert in &self.alerts {
            line(
                &mut out,
                "a",
                &[
                    &alert.id,
                    &alert.decision_id,
                    &alert.before,
                    &alert.after,
                    &alert.at.to_string(),
                    if alert.pending { "1" } else { "0" },
                ],
            );
        }
        for brief in &self.briefs {
            line(
                &mut out,
                "b",
                &[&brief.week, &brief.sha256, &brief.at.to_string()],
            );
        }
        for session in &self.sessions {
            line(
                &mut out,
                "s",
                &[
                    &session.provider,
                    &session.id,
                    &session.recorded_version,
                    &session.request,
                    &session.response_sha256,
                ],
            );
        }
        for (provider, record) in &self.cli {
            line(
                &mut out,
                "p",
                &[provider, &record.active, &record.candidate, &record.status],
            );
        }
        out
    }
}

fn line(out: &mut String, kind: &str, fields: &[&str]) {
    out.push_str(kind);
    for field in fields {
        out.push('\t');
        out.push_str(&percent_encode(field));
    }
    out.push('\n');
}

pub fn body_path(root: &Path, pin: &str, digest: &str) -> Result<PathBuf, IntelError> {
    if !is_safe_id(pin)
        || digest.len() != 64
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(IntelError::Validation("path"));
    }
    Ok(root.join("bodies").join(format!("{pin}-{digest}")))
}

fn parse_u64(value: &str) -> Result<u64, IntelError> {
    value.parse().map_err(|_| IntelError::Validation("state"))
}

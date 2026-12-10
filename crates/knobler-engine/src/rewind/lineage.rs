//! Pure lineage state: runs, their snapshots, rewinds and forks.
//!
//! This is the deterministic part of checkpoint, rewind and fork. It performs no I/O: the
//! adapter in the parent module turns accepted events into git operations and journal rows,
//! and a restart rebuilds this state by replaying the journalled events. The state is
//! append-only: no event removes or rewrites a run, a snapshot or a rewind record.

use crate::Id;
use std::collections::BTreeMap;

/// What a fork changes. At least one field is set for a fork.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub instruction: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        self.instruction.is_none() && self.provider.is_none() && self.model.is_none()
    }
}

/// A snapshot taken at a step boundary. `tree` is the git tree hash computed from the real
/// worktree; `seq` is the journal sequence (inputs journaled) at the boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub run: String,
    pub step: Id,
    pub seq: i64,
    pub tree: String,
    pub commit: String,
    pub ref_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parent {
    pub run: String,
    pub step: Id,
    pub seq: i64,
}

/// One rewind. The state before it was preserved under `preserved_ref`, so nothing is lost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewind {
    pub step: Id,
    pub seq: i64,
    pub tree: String,
    pub preserved_ref: String,
    pub preserved_tree: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    RunStarted { run: String, worktree: String, parent: Option<Parent>, change: Change },
    Snapshotted(Snapshot),
    Rewound { run: String, rewind: Rewind },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub worktree: String,
    pub parent: Option<Parent>,
    pub change: Change,
    pub snapshots: Vec<Snapshot>,
    pub rewinds: Vec<Rewind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineageError {
    InvalidName(String),
    DuplicateRun(String),
    DuplicateWorktree(String),
    DuplicateRef(String),
    UnknownRun(String),
    UnknownStep { run: String, step: Id },
    EmptyChange,
    SeqRegression { run: String, seq: i64, last: i64 },
    InvalidHash(String),
    TreeMismatch { run: String, step: Id },
    ForkOfNothing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lineage {
    runs: BTreeMap<String, Run>,
}

/// Run ids become ref and branch components, so they are restricted.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !name.starts_with(['.', '-'])
        && !name.contains("..")
        && !name.ends_with(".lock")
        && !name.ends_with('.')
}

pub fn valid_hash(hash: &str) -> bool {
    matches!(hash.len(), 40 | 64) && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Lineage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn run(&self, run: &str) -> Option<&Run> {
        self.runs.get(run)
    }

    pub fn runs(&self) -> impl Iterator<Item = (&str, &Run)> {
        self.runs.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// The latest snapshot recorded for `step`: the state a rewind to it restores.
    pub fn snapshot(&self, run: &str, step: Id) -> Option<&Snapshot> {
        self.runs.get(run)?.snapshots.iter().rev().find(|s| s.step == step)
    }

    pub fn last_seq(&self, run: &str) -> Option<i64> {
        self.runs.get(run)?.snapshots.last().map(|s| s.seq)
    }

    /// Validates `event` and appends it. On error nothing changes.
    pub fn apply(&mut self, event: Event) -> Result<(), LineageError> {
        self.check(&event)?;
        match event {
            Event::RunStarted { run, worktree, parent, change } => {
                self.runs.insert(run, Run {
                    worktree, parent, change, snapshots: Vec::new(), rewinds: Vec::new(),
                });
            }
            Event::Snapshotted(snapshot) => {
                self.runs.get_mut(&snapshot.run).expect("checked").snapshots.push(snapshot);
            }
            Event::Rewound { run, rewind } => {
                self.runs.get_mut(&run).expect("checked").rewinds.push(rewind);
            }
        }
        Ok(())
    }

    pub fn check(&self, event: &Event) -> Result<(), LineageError> {
        match event {
            Event::RunStarted { run, worktree, parent, change } => {
                if !valid_name(run) {
                    return Err(LineageError::InvalidName(run.clone()));
                }
                if self.runs.contains_key(run) {
                    return Err(LineageError::DuplicateRun(run.clone()));
                }
                if worktree.is_empty() || self.runs.values().any(|r| &r.worktree == worktree) {
                    return Err(LineageError::DuplicateWorktree(worktree.clone()));
                }
                match parent {
                    None if !change.is_empty() => Err(LineageError::ForkOfNothing),
                    None => Ok(()),
                    Some(_) if change.is_empty() => Err(LineageError::EmptyChange),
                    Some(p) => {
                        let source = self
                            .runs
                            .get(&p.run)
                            .ok_or_else(|| LineageError::UnknownRun(p.run.clone()))?;
                        if source.snapshots.iter().any(|s| s.step == p.step && s.seq == p.seq) {
                            Ok(())
                        } else {
                            Err(LineageError::UnknownStep { run: p.run.clone(), step: p.step })
                        }
                    }
                }
            }
            Event::Snapshotted(s) => {
                let run = self.runs.get(&s.run).ok_or_else(|| LineageError::UnknownRun(s.run.clone()))?;
                if !valid_hash(&s.tree) || !valid_hash(&s.commit) {
                    return Err(LineageError::InvalidHash(format!("{} / {}", s.tree, s.commit)));
                }
                if let Some(last) = run.snapshots.last().map(|l| l.seq).filter(|&l| s.seq < l) {
                    return Err(LineageError::SeqRegression { run: s.run.clone(), seq: s.seq, last });
                }
                if s.ref_name.is_empty() || run.snapshots.iter().any(|o| o.ref_name == s.ref_name) {
                    return Err(LineageError::DuplicateRef(s.ref_name.clone()));
                }
                Ok(())
            }
            Event::Rewound { run, rewind } => {
                if !self.runs.contains_key(run) {
                    return Err(LineageError::UnknownRun(run.clone()));
                }
                let snapshot = self
                    .snapshot(run, rewind.step)
                    .filter(|s| s.seq == rewind.seq)
                    .ok_or_else(|| LineageError::UnknownStep { run: run.clone(), step: rewind.step })?;
                if snapshot.tree != rewind.tree {
                    return Err(LineageError::TreeMismatch { run: run.clone(), step: rewind.step });
                }
                if !valid_hash(&rewind.preserved_tree) || rewind.preserved_ref.is_empty() {
                    return Err(LineageError::InvalidHash(rewind.preserved_tree.clone()));
                }
                Ok(())
            }
        }
    }
}

fn escape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    for c in field.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(field: &str) -> Option<String> {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}

fn opt(value: &Option<String>) -> String {
    match value {
        None => "-".into(),
        Some(v) => format!("+{v}"),
    }
}

fn unopt(field: &str) -> Option<Option<String>> {
    match field.strip_prefix('+') {
        Some(rest) => Some(Some(rest.to_string())),
        None if field == "-" => Some(None),
        None => None,
    }
}

impl Event {
    /// Journal row kind for this event.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::RunStarted { .. } => "run.started",
            Self::Snapshotted(_) => "snapshot.taken",
            Self::Rewound { .. } => "run.rewound",
        }
    }

    pub fn encode(&self) -> String {
        let fields: Vec<String> = match self {
            Self::RunStarted { run, worktree, parent, change } => {
                let (pr, ps, pq) = match parent {
                    Some(p) => (p.run.clone(), p.step.to_string(), p.seq.to_string()),
                    None => (String::new(), String::new(), String::new()),
                };
                vec![run.clone(), worktree.clone(), pr, ps, pq, opt(&change.instruction),
                    opt(&change.provider), opt(&change.model)]
            }
            Self::Snapshotted(s) => vec![s.run.clone(), s.step.to_string(), s.seq.to_string(),
                s.tree.clone(), s.commit.clone(), s.ref_name.clone()],
            Self::Rewound { run, rewind: r } => vec![run.clone(), r.step.to_string(),
                r.seq.to_string(), r.tree.clone(), r.preserved_ref.clone(), r.preserved_tree.clone()],
        };
        fields.iter().map(|f| escape(f)).collect::<Vec<_>>().join("\t")
    }

    pub fn decode(kind: &str, text: &str) -> Option<Self> {
        let f: Vec<String> = text.split('\t').map(unescape).collect::<Option<_>>()?;
        match (kind, f.len()) {
            ("run.started", 8) => {
                let parent = if f[2].is_empty() {
                    None
                } else {
                    Some(Parent { run: f[2].clone(), step: f[3].parse().ok()?, seq: f[4].parse().ok()? })
                };
                Some(Self::RunStarted {
                    run: f[0].clone(),
                    worktree: f[1].clone(),
                    parent,
                    change: Change {
                        instruction: unopt(&f[5])?,
                        provider: unopt(&f[6])?,
                        model: unopt(&f[7])?,
                    },
                })
            }
            ("snapshot.taken", 6) => Some(Self::Snapshotted(Snapshot {
                run: f[0].clone(),
                step: f[1].parse().ok()?,
                seq: f[2].parse().ok()?,
                tree: f[3].clone(),
                commit: f[4].clone(),
                ref_name: f[5].clone(),
            })),
            ("run.rewound", 6) => Some(Self::Rewound {
                run: f[0].clone(),
                rewind: Rewind {
                    step: f[1].parse().ok()?,
                    seq: f[2].parse().ok()?,
                    tree: f[3].clone(),
                    preserved_ref: f[4].clone(),
                    preserved_tree: f[5].clone(),
                },
            }),
            _ => None,
        }
    }
}

//! CORE-12: checkpoint, rewind and fork.
//!
//! At every step boundary the step's worktree is snapshotted to a hidden git ref
//! (`refs/knobler/snapshots/<run>/<seq>-<step>`) and the tree hash computed from the real
//! files is recorded in the journal next to the journal sequence. `rewind` restores a run's
//! worktree to a recorded step and re-computes the tree to prove it equals the record;
//! `fork` continues from a step in a new worktree with another instruction, provider or
//! model. Nothing here deletes a run, a worktree, a snapshot or evidence: before a rewind
//! the current state is itself preserved under `refs/knobler/preserved/`, and snapshots
//! are reclaimed only by an explicit owner action outside this module.

pub mod git;
pub mod lineage;
pub mod sim;
#[cfg(test)]
mod tests;

use crate::journal::{Journal, JournalError};
use crate::Id;
use lineage::{Event, Lineage, LineageError, Parent, Rewind, Snapshot};
use std::path::Path;

pub use lineage::Change;

const LINEAGE: &str = "lineage";
const PAGE: u32 = 1024;

#[derive(Debug)]
pub enum RewindError {
    Git(git::GitError),
    Journal(JournalError),
    Lineage(LineageError),
    /// The hidden ref does not hold the tree the journal recorded.
    Tampered { run: String, step: Id, recorded: String, actual: String },
    /// After the operation the worktree's tree is not the recorded one.
    Mismatch { expected: String, actual: String },
    Corrupt(String),
}

impl std::fmt::Display for RewindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Git(e) => write!(f, "{e}"),
            Self::Journal(e) => write!(f, "{e}"),
            Self::Lineage(e) => write!(f, "lineage: {e:?}"),
            Self::Tampered { run, step, recorded, actual } => write!(
                f, "snapshot of {run} step {step} holds tree {actual}, journal recorded {recorded}"),
            Self::Mismatch { expected, actual } => {
                write!(f, "worktree tree {actual} is not the recorded {expected}")
            }
            Self::Corrupt(detail) => write!(f, "lineage journal corrupt: {detail}"),
        }
    }
}

impl std::error::Error for RewindError {}

impl From<git::GitError> for RewindError {
    fn from(e: git::GitError) -> Self {
        Self::Git(e)
    }
}

impl From<JournalError> for RewindError {
    fn from(e: JournalError) -> Self {
        Self::Journal(e)
    }
}

impl From<LineageError> for RewindError {
    fn from(e: LineageError) -> Self {
        Self::Lineage(e)
    }
}

/// Lineage of runs, durable in the engine journal as `lineage` rows.
pub struct Rewinder {
    lineage: Lineage,
    rev: i64,
}

impl Rewinder {
    /// Rebuilds the lineage from the journal's `lineage` rows.
    pub fn open(journal: &Journal) -> Result<Self, RewindError> {
        let mut lineage = Lineage::new();
        let mut rev = 0;
        let mut seq = 0;
        loop {
            let events = journal.store().events_after(seq, PAGE).map_err(JournalError::from)?;
            let Some(last) = events.last() else { break };
            seq = last.seq;
            for row in events.iter().filter(|e| e.project_id == "engine" && e.entity_id == LINEAGE) {
                let bytes = journal.store().read_payload(&row.payload).map_err(JournalError::from)?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| RewindError::Corrupt(format!("seq {} not UTF-8", row.seq)))?;
                let event = Event::decode(&row.kind, &text)
                    .ok_or_else(|| RewindError::Corrupt(format!("seq {} undecodable", row.seq)))?;
                lineage
                    .apply(event)
                    .map_err(|e| RewindError::Corrupt(format!("seq {} does not replay: {e:?}", row.seq)))?;
                rev = row.rev;
            }
        }
        Ok(Self { lineage, rev })
    }

    pub fn lineage(&self) -> &Lineage {
        &self.lineage
    }

    fn record(&mut self, journal: &mut Journal, event: Event) -> Result<(), RewindError> {
        let payload = event.encode();
        let op = format!("lineage-{}", self.rev + 1);
        let row = journal.append_engine(LINEAGE, self.rev, event.kind(), &op, payload.as_bytes())?;
        self.rev = row.rev;
        self.lineage.apply(event)?;
        Ok(())
    }

    /// Registers a root run whose worktree is `worktree`.
    pub fn start_run(&mut self, journal: &mut Journal, run: &str, worktree: &Path) -> Result<(), RewindError> {
        let event = Event::RunStarted {
            run: run.into(),
            worktree: worktree.to_string_lossy().into_owned(),
            parent: None,
            change: Change::default(),
        };
        self.lineage.check(&event)?;
        self.record(journal, event)
    }

    fn worktree(&self, run: &str) -> Result<&str, RewindError> {
        self.lineage
            .run(run)
            .map(|r| r.worktree.as_str())
            .ok_or_else(|| LineageError::UnknownRun(run.into()).into())
    }

    /// Snapshots `run`'s worktree at the boundary after `step`. Call it when the step
    /// completes: the snapshot is whatever is on disk now.
    pub fn snapshot(&mut self, journal: &mut Journal, run: &str, step: Id) -> Result<Snapshot, RewindError> {
        let worktree = self.worktree(run)?.to_string();
        let seq = journal.len();
        let ref_name = format!("refs/knobler/snapshots/{run}/{seq}-{step}");
        let message = format!("knobler snapshot run={run} step={step} seq={seq}");
        let (tree, commit) = git::snapshot(Path::new(&worktree), &ref_name, &message)?;
        let snapshot = Snapshot { run: run.into(), step, seq, tree, commit, ref_name };
        self.record(journal, Event::Snapshotted(snapshot.clone()))?;
        Ok(snapshot)
    }

    /// Snapshots every step of `project` the engine has completed and `run` has no snapshot
    /// for yet, in step order.
    pub fn sync(&mut self, journal: &mut Journal, run: &str, project: Id) -> Result<Vec<Snapshot>, RewindError> {
        let mut done: Vec<Id> = journal.state().completed().filter(|&(p, _)| p == project).map(|(_, s)| s).collect();
        done.sort_unstable();
        let mut taken = Vec::new();
        for step in done {
            if self.lineage.snapshot(run, step).is_none() {
                taken.push(self.snapshot(journal, run, step)?);
            }
        }
        Ok(taken)
    }

    /// The recorded snapshot, checked against the git object it names.
    fn verified(&self, run: &str, step: Id) -> Result<Snapshot, RewindError> {
        let worktree = self.worktree(run)?;
        let snapshot = self
            .lineage
            .snapshot(run, step)
            .ok_or_else(|| LineageError::UnknownStep { run: run.into(), step })?
            .clone();
        let actual = git::commit_tree(Path::new(worktree), &snapshot.commit)?;
        if actual != snapshot.tree {
            return Err(RewindError::Tampered { run: run.into(), step, recorded: snapshot.tree, actual });
        }
        Ok(snapshot)
    }

    /// `run.rewind`: restores the run's worktree to the state recorded at `step`.
    /// The state being left is preserved under a hidden ref first. Returns the snapshot
    /// restored, after confirming the worktree's recomputed tree equals the recorded one.
    pub fn rewind(&mut self, journal: &mut Journal, run: &str, step: Id) -> Result<Snapshot, RewindError> {
        let snapshot = self.verified(run, step)?;
        let worktree = self.worktree(run)?.to_string();
        let path = Path::new(&worktree);
        let n = self.lineage.run(run).map_or(0, |r| r.rewinds.len() + 1);
        let preserved_ref = format!("refs/knobler/preserved/{run}/{}-{n}", journal.len());
        let message = format!("knobler preserved before rewind run={run} to step={step}");
        let (preserved_tree, _) = git::snapshot(path, &preserved_ref, &message)?;
        git::restore(path, &snapshot.commit)?;
        let actual = git::tree_of(path)?;
        if actual != snapshot.tree {
            return Err(RewindError::Mismatch { expected: snapshot.tree, actual });
        }
        let rewind = Rewind {
            step,
            seq: snapshot.seq,
            tree: actual,
            preserved_ref,
            preserved_tree,
        };
        self.record(journal, Event::Rewound { run: run.into(), rewind })?;
        Ok(snapshot)
    }

    /// `run.fork`: continues from `step` of `run` as `new_run` in a new worktree at
    /// `worktree`, with `change` applied. The original run is only read.
    pub fn fork(
        &mut self,
        journal: &mut Journal,
        run: &str,
        step: Id,
        new_run: &str,
        change: Change,
        worktree: &Path,
    ) -> Result<Snapshot, RewindError> {
        let snapshot = self.verified(run, step)?;
        let event = Event::RunStarted {
            run: new_run.into(),
            worktree: worktree.to_string_lossy().into_owned(),
            parent: Some(Parent { run: run.into(), step, seq: snapshot.seq }),
            change,
        };
        self.lineage.check(&event)?;
        let source = self.worktree(run)?.to_string();
        git::add_worktree(Path::new(&source), worktree, &format!("knobler/fork/{new_run}"), &snapshot.commit)?;
        let actual = git::tree_of(worktree)?;
        if actual != snapshot.tree {
            return Err(RewindError::Mismatch { expected: snapshot.tree, actual });
        }
        self.record(journal, event)?;
        Ok(snapshot)
    }
}

//! Seeded simulation of checkpoint, rewind and fork over the pure lineage.
//!
//! A model "worktree" stands in for the files on disk and an append-only content store for
//! git's object database. The simulator interleaves step boundaries, rewinds, forks,
//! invalid inputs and crashes (rebuilding the lineage from its encoded journal rows), and
//! checks after every input that nothing was lost, that a rewind or fork reproduces the
//! recorded tree hash, and that the journal replays to the same state. The tree hash is
//! computed from the model worktree, never copied from the event that claims it.

use super::lineage::{Change, Event, Lineage, Parent, Rewind, Snapshot};
use crate::sim::Rng;
use std::collections::BTreeMap;

type Files = BTreeMap<u8, u8>;

/// Deterministic stand-in for a git tree hash: 40 hex digits over the file contents.
fn tree_hash(files: &Files) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (&k, &v) in files {
        for b in [k, v, 0xff] {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}{:024x}", files.len())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub snapshots: u64,
    pub rewinds: u64,
    pub forks: u64,
    pub rejected: u64,
    pub crashes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub seed: u64,
    pub stats: Stats,
    pub violation: Option<String>,
    pub digest: u64,
}

struct World {
    lineage: Lineage,
    log: Vec<(String, String)>,
    /// Worktree contents per run.
    trees: BTreeMap<String, Files>,
    /// Append-only object store: commit id to contents.
    objects: BTreeMap<String, Files>,
    next_step: BTreeMap<String, u64>,
    journal_len: i64,
    commits: u64,
    stats: Stats,
}

impl World {
    fn accept(&mut self, event: Event) -> Result<(), String> {
        let before = self.lineage.clone();
        match self.lineage.apply(event.clone()) {
            Ok(()) => {
                self.log.push((event.kind().to_string(), event.encode()));
                Ok(())
            }
            Err(e) => {
                if self.lineage != before {
                    return Err(format!("rejected input changed the lineage: {e:?}"));
                }
                Err(String::new())
            }
        }
    }

    fn snapshot(&mut self, run: &str) -> Result<(), String> {
        self.journal_len += 1 + (self.journal_len % 3);
        let step = {
            let n = self.next_step.get_mut(run).expect("run exists");
            *n += 1;
            *n - 1
        };
        let files = self.trees[run].clone();
        self.commits += 1;
        let commit = format!("{:040x}", self.commits);
        let snapshot = Snapshot {
            run: run.into(),
            step,
            seq: self.journal_len,
            tree: tree_hash(&files),
            commit: commit.clone(),
            ref_name: format!("refs/knobler/snapshots/{run}/{}-{step}", self.journal_len),
        };
        self.objects.insert(commit, files);
        self.accept(Event::Snapshotted(snapshot)).map_err(|e| format!("valid snapshot refused: {e}"))?;
        self.stats.snapshots += 1;
        Ok(())
    }

    fn pick(&self, rng: &mut Rng) -> Option<(String, Snapshot)> {
        let runs: Vec<_> = self.lineage.runs().filter(|(_, r)| !r.snapshots.is_empty()).collect();
        if runs.is_empty() {
            return None;
        }
        let (name, run) = runs[rng.below(runs.len() as u64) as usize];
        Some((name.to_string(), run.snapshots[rng.below(run.snapshots.len() as u64) as usize].clone()))
    }

    fn rewind(&mut self, rng: &mut Rng) -> Result<(), String> {
        let Some((run, snap)) = self.pick(rng) else { return Ok(()) };
        // Preserve the state being left, as the real adapter does.
        self.commits += 1;
        let preserved_tree = tree_hash(&self.trees[&run]);
        let preserved_commit = format!("{:040x}", self.commits);
        self.objects.insert(preserved_commit, self.trees[&run].clone());
        let n = self.lineage.run(&run).map_or(0, |r| r.rewinds.len() + 1);
        let latest = self.lineage.snapshot(&run, snap.step).expect("picked").clone();
        let rewind = Rewind {
            step: snap.step,
            seq: latest.seq,
            tree: latest.tree.clone(),
            preserved_ref: format!("refs/knobler/preserved/{run}/{}-{n}", self.journal_len),
            preserved_tree,
        };
        self.trees.insert(run.clone(), self.objects[&latest.commit].clone());
        self.accept(Event::Rewound { run: run.clone(), rewind })
            .map_err(|e| format!("valid rewind refused: {e}"))?;
        if tree_hash(&self.trees[&run]) != latest.tree {
            return Err(format!("rewind of {run} to step {} did not reproduce its recorded tree", snap.step));
        }
        self.stats.rewinds += 1;
        Ok(())
    }

    fn fork(&mut self, rng: &mut Rng) -> Result<(), String> {
        let Some((run, snap)) = self.pick(rng) else { return Ok(()) };
        let new_run = format!("{run}-f{}", self.lineage.runs().count());
        let change = Change {
            instruction: rng.chance(60).then(|| "הוראה חדשה\tעם\nשורות\\".to_string()),
            provider: rng.chance(30).then(|| "provider-b".to_string()),
            model: rng.chance(30).then(|| "model-2".to_string()),
        };
        let latest = self.lineage.snapshot(&run, snap.step).expect("picked").clone();
        let original_tree = self.trees[&run].clone();
        let original_snapshots = self.lineage.run(&run).expect("picked").snapshots.clone();
        let event = Event::RunStarted {
            run: new_run.clone(),
            worktree: format!("/wt/{new_run}"),
            parent: Some(Parent { run: run.clone(), step: latest.step, seq: latest.seq }),
            change: change.clone(),
        };
        match self.accept(event) {
            Ok(()) => {
                if change.is_empty() {
                    return Err("a fork without any change was accepted".into());
                }
                self.trees.insert(new_run.clone(), self.objects[&latest.commit].clone());
                self.next_step.insert(new_run.clone(), latest.step + 1);
                if tree_hash(&self.trees[&new_run]) != latest.tree {
                    return Err(format!("fork {new_run} does not start at the recorded tree"));
                }
                if self.trees[&run] != original_tree
                    || self.lineage.run(&run).expect("exists").snapshots != original_snapshots
                {
                    return Err(format!("fork of {run} disturbed the original run"));
                }
                self.stats.forks += 1;
                // The fork continues: it takes its own step boundaries.
                let tree = self.trees.get_mut(&new_run).expect("inserted");
                tree.insert(1, 1);
                self.snapshot(&new_run)
            }
            Err(e) if e.is_empty() => {
                if !change.is_empty() {
                    return Err("a valid fork was refused".into());
                }
                self.stats.rejected += 1;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    fn invalid(&mut self, rng: &mut Rng) -> Result<(), String> {
        let before = self.lineage.clone();
        let log = self.log.len();
        let unknown_step = self.pick(rng).map_or(Err(()), |(run, s)| {
            Ok(Event::Rewound { run, rewind: Rewind {
                step: s.step + 1_000, seq: s.seq, tree: s.tree.clone(),
                preserved_ref: "refs/knobler/preserved/x".into(), preserved_tree: s.tree,
            } })
        });
        let events = [
            unknown_step.ok(),
            Some(Event::RunStarted {
                run: "../escape".into(), worktree: "/wt/escape".into(), parent: None, change: Change::default(),
            }),
            Some(Event::Rewound { run: "no-such-run".into(), rewind: Rewind {
                step: 0, seq: 0, tree: "0".repeat(40), preserved_ref: "r".into(), preserved_tree: "0".repeat(40),
            } }),
            self.lineage.runs().next().map(|(run, r)| Event::RunStarted {
                run: run.to_string(), worktree: format!("{}-other", r.worktree), parent: None, change: Change::default(),
            }),
        ];
        for event in events.into_iter().flatten() {
            if self.lineage.apply(event).is_ok() {
                return Err("an invalid lineage event was accepted".into());
            }
            self.stats.rejected += 1;
        }
        if self.lineage != before || self.log.len() != log {
            return Err("invalid inputs changed the lineage".into());
        }
        Ok(())
    }

    fn crash(&mut self) -> Result<(), String> {
        let mut rebuilt = Lineage::new();
        for (kind, text) in &self.log {
            let event = Event::decode(kind, text).ok_or("journalled event does not decode")?;
            rebuilt.apply(event).map_err(|e| format!("journal does not replay: {e:?}"))?;
        }
        if rebuilt != self.lineage {
            return Err("replaying the journal gives a different lineage".into());
        }
        self.stats.crashes += 1;
        Ok(())
    }

    /// Invariants that must hold after every input.
    fn check(&self, previous: &Lineage) -> Result<(), String> {
        for (name, old) in previous.runs() {
            let now = self.lineage.run(name).ok_or_else(|| format!("run {name} disappeared"))?;
            if now.worktree != old.worktree || now.parent != old.parent || now.change != old.change {
                return Err(format!("run {name} was rewritten"));
            }
            if now.snapshots.len() < old.snapshots.len() || now.snapshots[..old.snapshots.len()] != old.snapshots[..] {
                return Err(format!("snapshots of {name} were lost or changed"));
            }
            if now.rewinds.len() < old.rewinds.len() || now.rewinds[..old.rewinds.len()] != old.rewinds[..] {
                return Err(format!("rewind records of {name} were lost or changed"));
            }
        }
        let mut worktrees = std::collections::BTreeSet::new();
        for (name, run) in self.lineage.runs() {
            if !worktrees.insert(&run.worktree) {
                return Err(format!("worktree of {name} is shared"));
            }
            let mut last = i64::MIN;
            for s in &run.snapshots {
                if s.seq < last || s.seq > self.journal_len {
                    return Err(format!("snapshot sequence of {name} is not monotone"));
                }
                last = s.seq;
                let files = self.objects.get(&s.commit).ok_or("snapshot object missing")?;
                if tree_hash(files) != s.tree {
                    return Err(format!("snapshot object of {name} step {} no longer matches its tree", s.step));
                }
            }
            if let Some(p) = &run.parent {
                let source = self.lineage.run(&p.run).ok_or("fork parent missing")?;
                if !source.snapshots.iter().any(|s| s.step == p.step && s.seq == p.seq) {
                    return Err(format!("fork {name} points at a missing snapshot"));
                }
            }
        }
        Ok(())
    }
}

fn run_checked(seed: u64, stats: &mut Stats, trace_hash: &mut u64) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let mut world = World {
        lineage: Lineage::new(),
        log: Vec::new(),
        trees: BTreeMap::new(),
        objects: BTreeMap::new(),
        next_step: BTreeMap::new(),
        journal_len: 0,
        commits: 0,
        stats: Stats::default(),
    };
    world
        .accept(Event::RunStarted { run: "main".into(), worktree: "/wt/main".into(), parent: None, change: Change::default() })
        .map_err(|e| format!("root run refused: {e}"))?;
    world.trees.insert("main".into(), Files::new());
    world.next_step.insert("main".into(), 1);
    for _ in 0..60 {
        let previous = world.lineage.clone();
        match rng.below(100) {
            0..=44 => {
                let runs: Vec<String> = world.trees.keys().cloned().collect();
                let run = runs[rng.below(runs.len() as u64) as usize].clone();
                let tree = world.trees.get_mut(&run).expect("run exists");
                for _ in 0..=rng.below(3) {
                    let key = rng.below(8) as u8;
                    if rng.chance(25) {
                        tree.remove(&key);
                    } else {
                        tree.insert(key, rng.below(256) as u8);
                    }
                }
                world.snapshot(&run)?;
            }
            45..=64 => world.rewind(&mut rng)?,
            65..=84 => world.fork(&mut rng)?,
            85..=92 => world.invalid(&mut rng)?,
            _ => world.crash()?,
        }
        world.check(&previous)?;
        *trace_hash = (*trace_hash ^ world.log.len() as u64 ^ (world.journal_len as u64) << 20).wrapping_mul(0x0100_0000_01b3);
    }
    world.crash()?;
    *stats = world.stats;
    Ok(())
}

/// Runs one seed. The outcome, including its digest, is a pure function of the seed.
pub fn run(seed: u64) -> Outcome {
    let mut stats = Stats::default();
    let mut digest = 0xcbf2_9ce4_8422_2325;
    let violation = run_checked(seed, &mut stats, &mut digest).err();
    Outcome { seed, stats, violation, digest }
}

//! CORE-04 / SEC-11: STOP yields preserved files, no fresh leases and a correct restart.

mod common;

use knobler_engine::journal::Journal;
use knobler_engine::{Command, Effect, Gate, Input, Lease, Limits, Plan, Scope, Step};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const LIMITS: Limits = Limits { parallel: 3, projects: 4, steps_per_project: 16, lease_seconds: 600 };

/// Test executor: writes real files for every attempt and never deletes anything.
struct Executor {
    root: PathBuf,
    live: BTreeMap<u64, Lease>,
    cancelling: BTreeMap<u64, Lease>,
    starts: usize,
    completions: BTreeMap<(u64, u64), usize>,
}

impl Executor {
    fn handle(&mut self, effects: &[Effect]) {
        for effect in effects {
            match *effect {
                Effect::Start { lease, .. } => {
                    self.starts += 1;
                    let dir = self.root.join(format!("p{}/s{}", lease.project, lease.step));
                    fs::create_dir_all(&dir).unwrap();
                    fs::write(dir.join(format!("attempt-{}.partial", lease.attempt)),
                        format!("work of attempt {}", lease.attempt)).unwrap();
                    self.live.insert(lease.attempt, lease);
                }
                Effect::Cancel(lease) => {
                    // A real executor kills the process group here; files stay untouched.
                    self.live.remove(&lease.attempt);
                    self.cancelling.insert(lease.attempt, lease);
                }
                Effect::Completed { project, step } => {
                    *self.completions.entry((project, step)).or_default() += 1;
                }
                _ => {}
            }
        }
    }
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { stack.push(path) } else { out.insert(path.clone(), fs::read(&path).unwrap()); }
        }
    }
    out
}

fn plan(n: u64) -> Plan {
    let steps = (1..=n).map(|id| Step {
        id, depends_on: if id > 3 { vec![id - 3] } else { vec![] }, gate: Gate::Ready,
    }).collect();
    Plan { steps, seconds: 1_000_000, turns: 100, loops: 100, failures: 5 }
}

fn apply(j: &mut Journal, x: &mut Executor, now: u64, command: Command) -> Vec<Effect> {
    let effects = j.apply(Input { now, command }).expect("accepted");
    x.handle(&effects);
    effects
}

fn starts(effects: &[Effect]) -> usize {
    effects.iter().filter(|e| matches!(e, Effect::Start { .. })).count()
}

#[test]
fn stop_preserves_files_blocks_leases_and_restarts_correctly() {
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("journal");
    let work = tmp.path().join("work");
    fs::create_dir_all(&work).unwrap();
    let mut x = Executor { root: work.clone(), live: BTreeMap::new(), cancelling: BTreeMap::new(),
        starts: 0, completions: BTreeMap::new() };
    let (mut j, recovery) = Journal::open(&db, LIMITS, 1).unwrap();
    assert!(recovery.is_empty());
    apply(&mut j, &mut x, 1, Command::Add { project: 1, plan: plan(6) });
    apply(&mut j, &mut x, 1, Command::Add { project: 2, plan: plan(4) });
    for worker in 0..3 {
        apply(&mut j, &mut x, 2, Command::Dispatch { worker, entropy: 100 + worker });
    }
    let first = *x.live.values().next().unwrap();
    x.live.remove(&first.attempt);
    apply(&mut j, &mut x, 3, Command::Complete { lease: first, success: true });
    apply(&mut j, &mut x, 3, Command::Dispatch { worker: first.worker, entropy: 7 });
    let running: Vec<Lease> = x.live.values().copied().collect();
    assert_eq!(running.len(), 3);

    // One global STOP, as sent by any client (phone, Mac, web): the engine is client-agnostic.
    let effects = apply(&mut j, &mut x, 4, Command::Stop(Scope::Global));
    let mut cancelled: Vec<Lease> = effects.iter().filter_map(|e| match e {
        Effect::Cancel(l) => Some(*l), _ => None }).collect();
    cancelled.sort_by_key(|l| l.attempt);
    assert_eq!(cancelled, running, "every running attempt is cancelled");
    let before = snapshot(&work);
    println!("stop: cancelled {} attempts; {} files preserved", cancelled.len(), before.len());

    // No fresh lease while stopped, whatever the dispatch pressure or clock.
    let mut fresh = 0;
    for t in 0..20u64 {
        for worker in 0..8 {
            fresh += starts(&apply(&mut j, &mut x, 5 + t * 100, Command::Dispatch { worker, entropy: t }));
        }
    }
    // A late success from a cancelled attempt is fenced.
    let late = apply(&mut j, &mut x, 3000, Command::Complete { lease: running[0], success: true });
    assert!(late.is_empty(), "fenced: {late:?}");
    assert_eq!(fresh, 0, "fresh leases while stopped");
    let outstanding: Vec<Lease> = j.state().outstanding().collect();
    assert_eq!(outstanding.len(), 3, "recovery view shows what may still be running");

    // One attempt confirms it stopped; then the daemon restarts.
    apply(&mut j, &mut x, 3001, Command::Quiesced(running[0]));
    x.cancelling.remove(&running[0].attempt);
    drop(j);
    let (mut j, recovery) = Journal::open(&db, LIMITS, 3002).unwrap();
    x.handle(&recovery);
    assert_eq!(recovery.len(), 2, "restart re-sends Cancel for attempts still outstanding: {recovery:?}");
    assert!(j.state().is_globally_stopped(), "STOP is durable across restart");
    for worker in 0..8 {
        assert_eq!(starts(&apply(&mut j, &mut x, 3003, Command::Dispatch { worker, entropy: 1 })), 0);
    }
    assert_eq!(snapshot(&work), before, "files preserved through STOP and restart");

    // Executor confirms the rest, owner resumes; every step completes exactly once.
    for lease in std::mem::take(&mut x.cancelling).into_values() {
        apply(&mut j, &mut x, 3004, Command::Quiesced(lease));
    }
    apply(&mut j, &mut x, 3005, Command::Resume(Scope::Global));
    let mut now = 3006;
    while !(j.state().is_finished(1) && j.state().is_finished(2)) {
        for worker in 0..3 {
            apply(&mut j, &mut x, now, Command::Dispatch { worker, entropy: now + worker });
        }
        for lease in x.live.clone().into_values() {
            x.live.remove(&lease.attempt);
            apply(&mut j, &mut x, now, Command::Complete { lease, success: true });
        }
        now += 1;
        assert!(now < 4000, "resume did not finish");
    }
    assert_eq!(x.completions.len(), 10);
    assert!(x.completions.values().all(|&n| n == 1), "one completion per step: {:?}", x.completions);
    let stored = common::store_completions(&j);
    assert_eq!(stored.len(), 10);
    assert!(stored.values().all(|&n| n == 1));
    let after = snapshot(&work);
    assert!(before.iter().all(|(p, c)| after.get(p) == Some(c)), "pre-STOP files still intact");
    j.store().audit_verify().unwrap();
    println!("resume: 10 steps, 10 completions, {} attempts started, {} files", x.starts, after.len());
}

#[test]
fn project_stop_leaves_other_projects_running() {
    let tmp = tempfile::tempdir().unwrap();
    let mut x = Executor { root: tmp.path().join("work"), live: BTreeMap::new(),
        cancelling: BTreeMap::new(), starts: 0, completions: BTreeMap::new() };
    let (mut j, _) = Journal::open(&tmp.path().join("journal"), LIMITS, 1).unwrap();
    apply(&mut j, &mut x, 1, Command::Add { project: 1, plan: plan(3) });
    apply(&mut j, &mut x, 1, Command::Add { project: 2, plan: plan(3) });
    apply(&mut j, &mut x, 2, Command::Stop(Scope::Project(1)));
    for worker in 0..3 {
        apply(&mut j, &mut x, 3, Command::Dispatch { worker, entropy: worker });
    }
    assert_eq!(x.live.len(), 3);
    assert!(x.live.values().all(|l| l.project == 2));
}

//! CORE-02: 50 seeded `kill -9` trials mid-DAG: no lost event, no duplicate step, hash chain intact.
//!
//! The parent re-runs this test binary as a child that drives a 12-step DAG through the
//! durable journal, logging every effect it observed after `apply` returned. The parent
//! SIGKILLs it at a seeded moment, restarts it until it finishes, then audits the store.

mod common;

use knobler_engine::journal::Journal;
use knobler_engine::sim::Rng;
use knobler_engine::{Command, Effect, Gate, Input, Limits, Plan, Status, Step};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::process::Command as Process;
use std::time::{Duration, Instant};

const LIMITS: Limits = Limits { parallel: 3, projects: 2, steps_per_project: 16, lease_seconds: 600 };
const STEPS: u64 = 12;
const CHILD: &str = "KNOBLER_KILL9_CHILD";

fn plan(seed: u64) -> Plan {
    let mut rng = Rng::new(seed);
    let steps = (1..=STEPS).map(|id| Step {
        id, depends_on: (1..id).filter(|_| rng.chance(25)).collect(), gate: Gate::Ready,
    }).collect();
    Plan { steps, seconds: 1_000_000, turns: 1_000, loops: 1_000, failures: 100 }
}

/// Child body: resumes from whatever the journal holds and drives the DAG to completion.
fn drive(dir: &Path, seed: u64) {
    let (mut j, recovery) = Journal::open(&dir.join("journal"), LIMITS, 0).unwrap();
    let mut log = OpenOptions::new().create(true).append(true).open(dir.join("observed.log")).unwrap();
    let mut observe = |j: &Journal, effects: &[Effect]| {
        let mut text = format!("ack {}\n", j.len());
        for e in effects {
            if let Effect::Completed { project, step } = e {
                text.push_str(&format!("completed {project} {step}\n"));
            }
        }
        log.write_all(text.as_bytes()).unwrap();
        log.sync_data().unwrap();
    };
    observe(&j, &recovery);
    if j.state().status(1, 1).is_none() {
        let e = j.apply(Input { now: 1, command: Command::Add { project: 1, plan: plan(seed) } }).unwrap();
        observe(&j, &e);
    }
    let mut rng = Rng::new(seed ^ j.len() as u64);
    while !j.state().is_finished(1) {
        let now = j.state().now() + 1;
        for lease in j.state().outstanding().collect::<Vec<_>>() {
            let command = if j.state().cancelling(lease) {
                Command::Quiesced(lease)
            } else {
                Command::Complete { lease, success: rng.chance(85) }
            };
            let e = j.apply(Input { now, command }).unwrap();
            observe(&j, &e);
        }
        let busy: Vec<u64> = j.state().outstanding().map(|l| l.worker).collect();
        let ready = j.state().steps(1).filter(|(_, s)| *s == Status::Ready).count();
        for worker in (0..LIMITS.parallel as u64).filter(|w| !busy.contains(w)).take(ready) {
            let e = j.apply(Input { now, command: Command::Dispatch { worker, entropy: rng.next_u64() } }).unwrap();
            observe(&j, &e);
        }
    }
}

#[test]
fn kill9_child() {
    if let Ok(spec) = std::env::var(CHILD) {
        let (seed, dir) = spec.split_once(':').unwrap();
        drive(Path::new(dir), seed.parse().unwrap());
    }
}

#[test]
fn fifty_seeded_kill9_trials() {
    let exe = std::env::current_exe().unwrap();
    let mut mid_dag = 0;
    let mut kills = 0;
    let mut progress = Vec::new();
    for seed in 0..50u64 {
        let tmp = tempfile::tempdir().unwrap();
        let mut rng = Rng::new(0x6b69_6c6c ^ seed);
        let mut runs = 0;
        loop {
            runs += 1;
            assert!(runs < 50, "seed {seed}: never finished");
            let mut child = Process::new(&exe)
                .args(["--exact", "kill9_child", "--test-threads=1", "--quiet"])
                .env(CHILD, format!("{seed}:{}", tmp.path().display()))
                .stdout(std::process::Stdio::null())
                .spawn().unwrap();
            // Run 1 dies once a seeded number of completions is durable (always mid-DAG);
            // run 2 dies at a seeded instant; later runs may finish.
            let target = 1 + rng.below(STEPS - 1) as usize;
            let deadline = Instant::now() + Duration::from_millis(if runs == 1 { 30_000 } else { 5 + rng.below(200) });
            let log_path = tmp.path().join("observed.log");
            let mut exited = None;
            while Instant::now() < deadline {
                if let Some(status) = child.try_wait().unwrap() { exited = Some(status); break; }
                if runs == 1 && fs::read_to_string(&log_path).unwrap_or_default()
                    .lines().filter(|l| l.starts_with("completed")).count() >= target {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if exited.is_none() && runs <= 2 {
                child.kill().unwrap(); // SIGKILL on Unix.
                child.wait().unwrap();
                kills += 1;
                let log = fs::read_to_string(tmp.path().join("observed.log")).unwrap_or_default();
                let done = log.lines().filter(|l| l.starts_with("completed")).count() as u64;
                // Mid-DAG: at least one completion durable, and not all of them.
                if done > 0 && done < STEPS {
                    mid_dag += 1;
                }
                progress.push(done);
                continue;
            }
            let status = match exited { Some(s) => s, None => child.wait().unwrap() };
            assert!(status.success(), "seed {seed}: child failed");
            break;
        }
        // Audit: reopen exactly as a restarted daemon would.
        let (j, _) = Journal::open(&tmp.path().join("journal"), LIMITS, 0).unwrap();
        j.store().audit_verify().expect("hash chain intact");
        let log = fs::read_to_string(tmp.path().join("observed.log")).unwrap();
        let acked = log.lines().filter_map(|l| l.strip_prefix("ack ")).map(|n| n.parse::<i64>().unwrap()).max().unwrap();
        assert!(acked <= j.len(), "seed {seed}: lost event: acked {acked}, journal {}", j.len());
        let mut observed = BTreeMap::<&str, usize>::new();
        for l in log.lines().filter(|l| l.starts_with("completed")) {
            *observed.entry(l).or_default() += 1;
        }
        assert!(observed.values().all(|&n| n == 1), "seed {seed}: duplicate completion observed");
        let stored = common::store_completions(&j);
        assert_eq!(stored.len() as u64, STEPS, "seed {seed}: every step completed");
        assert!(stored.values().all(|&n| n == 1), "seed {seed}: duplicate step in store");
        assert!(j.state().steps(1).all(|(_, s)| s == Status::Done));
    }
    println!("kill9: completions observed at each kill: {progress:?}");
    println!("kill9: 50 trials, {kills} SIGKILLs, {mid_dag} landed mid-DAG; no lost event, no duplicate step, chain intact");
    assert!(mid_dag >= 50, "too few kills landed mid-DAG: {mid_dag}");
}

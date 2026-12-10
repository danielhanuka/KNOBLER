//! CORE-03: intent is durable before the external call. A crash before the call replays
//! that intent. A crash after it reconciles with the provider or pauses as `outcome_unknown`.
//! Across 50 interrupted trials the provider log shows each effect at most once.

use knobler_engine::journal::Journal;
use knobler_engine::outbox::{Delivery, External, Observation, Outbox, OutboxError, Phase, Safety};
use knobler_engine::{Command, Effect, Gate, Input, Limits, Plan, Status, Step};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::time::{Duration, Instant};

const LIMITS: Limits = Limits {
    parallel: 2,
    projects: 2,
    steps_per_project: 4,
    lease_seconds: 60,
};
const CHILD: &str = "KNOBLER_OUTBOX_CHILD";

fn plan() -> Plan {
    Plan {
        steps: vec![Step {
            id: 1,
            depends_on: vec![],
            gate: Gate::Ready,
        }],
        seconds: 10_000,
        turns: 10,
        loops: 10,
        failures: 3,
    }
}

fn add_and_dispatch(outbox: &mut Outbox, now: u64, entropy: u64) -> Delivery {
    let added = outbox
        .apply(Input {
            now,
            command: Command::Add {
                project: 1,
                plan: plan(),
            },
        })
        .unwrap();
    assert!(added.deliver.is_empty());
    let dispatched = outbox
        .apply(Input {
            now,
            command: Command::Dispatch { worker: 1, entropy },
        })
        .unwrap();
    assert!(dispatched.paused.is_none());
    dispatched
        .deliver
        .into_iter()
        .find(|d| matches!(d.effect, External::Start { .. }))
        .unwrap()
}

fn counts_of(performed: &BTreeMap<u64, u32>) -> u32 {
    performed.values().sum()
}

/// Provider that records every call. It does not collapse duplicates.
fn perform(performed: &mut BTreeMap<u64, u32>, id: u64) {
    *performed.entry(id).or_default() += 1;
}

fn probe_of(down: bool, performed: &BTreeMap<u64, u32>, effect: &External) -> Observation {
    if down {
        return Observation::Unknown;
    }
    let id = effect.id().unwrap();
    if performed.get(&id).copied().unwrap_or(0) > 0 {
        Observation::Observed {
            receipt: "reconciled".into(),
        }
    } else {
        Observation::Absent
    }
}

fn open_at(
    dir: &Path,
    down: bool,
    performed: &BTreeMap<u64, u32>,
) -> (Outbox, knobler_engine::outbox::Recovery) {
    Outbox::open(dir, LIMITS, |effect| probe_of(down, performed, effect)).unwrap()
}

#[test]
fn intent_is_durable_before_the_external_call() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 7);
    assert!(!start.replay);
    let id = start.id;
    drop(outbox);

    let (reopened, recovery) = open_at(tmp.path(), false, &performed);
    let again = recovery.deliver.iter().find(|d| d.id == id).unwrap();
    assert!(again.replay);
    assert_eq!(again.effect, start.effect);
    assert_eq!(reopened.intent(id).unwrap().phase, Phase::Intent);
    assert!(recovery.unresolved.is_empty());
    assert_eq!(counts_of(&performed), 0);
    assert!(payloads(reopened.journal())
        .iter()
        .any(|text| text.starts_with("start ")));
}

#[test]
fn crash_before_the_call_replays_once() {
    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 7);
    // Hand-off durable, provider not called.
    outbox.begin(start.id).unwrap();
    drop(outbox);

    let (mut outbox, recovery) = open_at(tmp.path(), false, &performed);
    let replay = recovery
        .deliver
        .into_iter()
        .filter(|d| matches!(d.effect, External::Start { .. }))
        .collect::<Vec<_>>();
    assert_eq!(replay.len(), 1);
    assert!(recovery.reconciled.is_empty());
    outbox.begin(replay[0].id).unwrap();
    perform(&mut performed, replay[0].id);
    outbox.finish(replay[0].id, "replayed").unwrap();
    drop(outbox);

    let (outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert!(recovery
        .deliver
        .iter()
        .all(|d| matches!(d.effect, External::Cancel(_))));
    assert_eq!(outbox.intent(start.id).unwrap().phase, Phase::Done);
    assert_eq!(counts_of(&performed), 1);
}

#[test]
fn crash_after_the_call_reconciles_without_a_second_send() {
    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 7);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    drop(outbox);

    let (outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert!(recovery
        .deliver
        .iter()
        .all(|d| !matches!(d.effect, External::Start { .. })));
    assert_eq!(recovery.reconciled, vec![start.id]);
    assert!(recovery.unresolved.is_empty());
    assert_eq!(outbox.intent(start.id).unwrap().phase, Phase::Done);
    assert_eq!(outbox.outcome_unknown(), Vec::<u64>::new());
    assert_eq!(counts_of(&performed), 1);
    assert!(payloads(outbox.journal())
        .iter()
        .any(|text| text == "done reconciled"));
}

#[test]
fn unknown_provider_pauses_and_is_not_retried() {
    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 7);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    drop(outbox);

    let (outbox, recovery) = open_at(tmp.path(), true, &performed);
    assert_eq!(recovery.unresolved, vec![start.id]);
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
    assert_eq!(
        outbox.intent(start.id).unwrap().phase,
        Phase::OutcomeUnknown
    );
    assert!(recovery
        .deliver
        .iter()
        .all(|d| matches!(d.effect, External::Cancel(_))));
    drop(outbox);

    let before = performed.clone();
    let (outbox, recovery) = open_at(tmp.path(), true, &performed);
    assert_eq!(recovery.unresolved, vec![start.id]);
    assert!(recovery
        .deliver
        .iter()
        .all(|d| !matches!(d.effect, External::Start { .. })));
    assert_eq!(performed, before);
    assert_eq!(counts_of(&performed), 1);
    assert!(payloads(outbox.journal())
        .iter()
        .any(|text| text == "outcome_unknown"));
    assert_eq!(
        outbox.intent(start.id).unwrap().phase.as_str(),
        "outcome_unknown"
    );
}

#[test]
fn begin_is_rejected_once_outcome_is_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 9);
    outbox.begin(start.id).unwrap();
    drop(outbox);
    let (mut outbox, _) = open_at(tmp.path(), true, &performed);
    let err = outbox.begin(start.id).unwrap_err();
    assert!(matches!(
        err,
        OutboxError::Phase {
            phase: Phase::OutcomeUnknown,
            ..
        }
    ));
    let err = outbox.finish(start.id, "late").unwrap_err();
    assert!(matches!(
        err,
        OutboxError::Phase {
            phase: Phase::OutcomeUnknown,
            ..
        }
    ));
}

#[test]
fn paused_intent_reconciles_only_when_the_provider_answers() {
    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 11);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    drop(outbox);

    let (outbox, recovery) = open_at(tmp.path(), true, &performed);
    assert_eq!(recovery.unresolved, vec![start.id]);
    let mut probes = 0;
    drop(outbox);
    let (outbox, _) = Outbox::open(tmp.path(), LIMITS, |effect| {
        probes += 1;
        probe_of(true, &performed, effect)
    })
    .unwrap();
    assert_eq!(
        probes, 0,
        "a pause is not retried just because the process opened"
    );
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
    drop(outbox);

    let (mut outbox, _) = open_at(tmp.path(), true, &performed);
    let recovery = outbox
        .reconcile(|effect| probe_of(false, &performed, effect))
        .unwrap();
    assert_eq!(recovery.reconciled, vec![start.id]);
    assert!(recovery.deliver.is_empty());
    assert!(outbox.outcome_unknown().is_empty());
    assert_eq!(counts_of(&performed), 1);

    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 12);
    outbox.begin(start.id).unwrap();
    drop(outbox);
    let (mut outbox, _) = open_at(tmp.path(), true, &performed);
    let recovery = outbox.reconcile(|_| Observation::Unknown).unwrap();
    assert_eq!(recovery.unresolved, vec![start.id]);
    assert!(recovery.deliver.is_empty());
    let recovery = outbox.reconcile(|_| Observation::Absent).unwrap();
    assert_eq!(recovery.deliver.len(), 1);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    outbox.finish(start.id, "replayed").unwrap();
    drop(outbox);
    let (outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert!(recovery.deliver.iter().all(|d| d.id != start.id));
    assert_eq!(outbox.intent(start.id).unwrap().phase, Phase::Done);
    assert_eq!(counts_of(&performed), 1);
}

#[test]
fn cancel_is_retried_and_a_finished_start_is_not() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 3);
    outbox.begin(start.id).unwrap();
    outbox.finish(start.id, "ok").unwrap();
    let stopped = outbox
        .apply(Input {
            now: 1_001,
            command: Command::Stop(knobler_engine::Scope::Project(1)),
        })
        .unwrap();
    let cancel = stopped
        .deliver
        .into_iter()
        .find(|d| matches!(d.effect, External::Cancel(_)))
        .unwrap();
    assert_eq!(cancel.effect.safety(), Safety::Idempotent);
    assert_eq!(start.effect.safety(), Safety::AtMostOnce);
    outbox.begin(cancel.id).unwrap();
    drop(outbox);

    let (mut outbox, recovery) = open_at(tmp.path(), false, &performed);
    let retries: Vec<_> = recovery
        .deliver
        .iter()
        .filter(|d| matches!(d.effect, External::Cancel(_)))
        .collect();
    assert_eq!(retries.len(), 1);
    assert!(recovery
        .deliver
        .iter()
        .all(|d| !matches!(d.effect, External::Start { .. })));
    outbox.begin(retries[0].id).unwrap();
    outbox.finish(retries[0].id, "cancelled").unwrap();
    drop(outbox);

    let (_, recovery) = open_at(tmp.path(), false, &performed);
    assert!(recovery.deliver.is_empty());
}

#[test]
fn unresolved_start_pauses_the_next_dispatch() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 4);
    outbox.begin(start.id).unwrap();
    drop(outbox);

    let (mut outbox, recovery) = open_at(tmp.path(), true, &performed);
    assert_eq!(recovery.unresolved, vec![start.id]);
    let tick = outbox
        .apply(Input {
            now: 1_060,
            command: Command::Tick,
        })
        .unwrap();
    let lease = tick
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Cancel(lease) => Some(*lease),
            _ => None,
        })
        .unwrap();
    let cancel = tick
        .deliver
        .iter()
        .find(|d| matches!(d.effect, External::Cancel(_)))
        .unwrap();
    outbox.begin(cancel.id).unwrap();
    outbox.finish(cancel.id, "cancelled").unwrap();
    outbox
        .apply(Input {
            now: 1_060,
            command: Command::Quiesced(lease),
        })
        .unwrap();
    let len = outbox.journal().len();
    let paused = outbox
        .apply(Input {
            now: 1_061,
            command: Command::Dispatch {
                worker: 2,
                entropy: 99,
            },
        })
        .unwrap();
    assert_eq!(paused.paused, Some(start.id));
    assert!(paused.deliver.is_empty());
    assert!(paused.effects.is_empty());
    assert_eq!(outbox.journal().len(), len);
    assert!(outbox.state().outstanding().next().is_none());
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
}

#[test]
fn finish_before_begin_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 1);
    let err = outbox.finish(start.id, "early").unwrap_err();
    assert!(matches!(
        err,
        OutboxError::Phase {
            phase: Phase::Intent,
            ..
        }
    ));
}

/// Every seed crashes in a different window. The provider counts raw calls.
#[test]
fn seeded_windows_do_not_duplicate() {
    let mut replays = 0;
    let mut reconciles = 0;
    let mut pauses = 0;
    let mut calls = 0;
    for seed in 0..40u64 {
        let tmp = tempfile::tempdir().unwrap();
        let mut performed = BTreeMap::new();
        let (mut outbox, _) = open_at(tmp.path(), false, &performed);
        let start = add_and_dispatch(&mut outbox, 2_000, seed);
        let mode = seed % 4;
        if mode > 0 {
            outbox.begin(start.id).unwrap();
        }
        if mode == 2 || (mode == 3 && seed % 8 == 3) {
            perform(&mut performed, start.id);
        }
        drop(outbox);

        let down = mode == 3;
        let (mut outbox, recovery) = open_at(tmp.path(), down, &performed);
        if down {
            assert_eq!(recovery.unresolved, vec![start.id]);
            assert!(recovery
                .deliver
                .iter()
                .all(|d| !matches!(d.effect, External::Start { .. })));
            pauses += 1;
            let frozen = performed.clone();
            drop(outbox);
            let (outbox, again) = open_at(tmp.path(), true, &performed);
            assert_eq!(again.unresolved, vec![start.id]);
            assert_eq!(outbox.outcome_unknown(), vec![start.id]);
            assert_eq!(performed, frozen);
        } else if performed.get(&start.id).copied().unwrap_or(0) > 0 {
            assert_eq!(recovery.reconciled, vec![start.id]);
            assert!(recovery
                .deliver
                .iter()
                .all(|d| !matches!(d.effect, External::Start { .. })));
            reconciles += 1;
        } else {
            let replay: Vec<_> = recovery
                .deliver
                .into_iter()
                .filter(|d| d.id == start.id)
                .collect();
            assert_eq!(replay.len(), 1, "seed {seed} did not replay");
            assert!(replay[0].replay);
            replays += 1;
            outbox.begin(start.id).unwrap();
            perform(&mut performed, start.id);
            outbox.finish(start.id, "replayed").unwrap();
        }
        assert!(
            performed.values().all(|n| *n <= 1),
            "seed {seed}: {performed:?}"
        );
        calls += counts_of(&performed);
    }
    assert!(replays > 0 && reconciles > 0 && pauses > 0 && calls > 0);
    println!(
        "outbox matrix: replays {replays}, reconciles {reconciles}, pauses {pauses}, calls {calls}"
    );
}

fn payloads(journal: &Journal) -> Vec<String> {
    let mut seq = 0;
    let mut found = Vec::new();
    loop {
        let events = journal.store().events_after(seq, 1024).unwrap();
        let Some(last) = events.last() else { break };
        seq = last.seq;
        for event in events {
            if event.kind.starts_with("outbox.") {
                let bytes = journal.store().read_payload(&event.payload).unwrap();
                found.push(String::from_utf8(bytes).unwrap());
            }
        }
    }
    found
}

fn phase_name(seed: u64) -> &'static str {
    match seed % 3 {
        0 => "before",
        1 => "after",
        _ => "unknown",
    }
}

fn write_synced(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .unwrap();
    file.write_all(bytes).unwrap();
    file.sync_all().unwrap();
}

fn record_effect(dir: &Path, id: u64) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("effects.log"))
        .unwrap();
    writeln!(file, "effect {id}").unwrap();
    file.sync_all().unwrap();
}

fn effect_counts(dir: &Path) -> BTreeMap<u64, usize> {
    let text = fs::read_to_string(dir.join("effects.log")).unwrap_or_default();
    let mut counts = BTreeMap::new();
    for line in text.lines() {
        let id: u64 = line.strip_prefix("effect ").unwrap().parse().unwrap();
        *counts.entry(id).or_default() += 1;
    }
    counts
}

fn dir_probe(dir: &Path, effect: &External) -> Observation {
    if dir.join("provider-down").is_file() {
        return Observation::Unknown;
    }
    let id = effect.id().expect("intent id");
    let text = fs::read_to_string(dir.join("effects.log")).unwrap_or_default();
    if text.lines().any(|line| line == format!("effect {id}")) {
        Observation::Observed {
            receipt: "reconciled".into(),
        }
    } else {
        Observation::Absent
    }
}

/// Child body. The parent SIGKILLs the first run inside the crash window.
fn drive(dir: &Path, seed: u64) {
    let phase = phase_name(seed);
    let first = !dir.join("armed").is_file();
    let (mut outbox, recovery) = Outbox::open(&dir.join("journal"), LIMITS, |effect| {
        dir_probe(dir, effect)
    })
    .unwrap();
    if first {
        let start = add_and_dispatch(&mut outbox, 1_700_000_000, seed);
        match phase {
            "before" => {}
            "after" => {
                outbox.begin(start.id).unwrap();
                record_effect(dir, start.id);
            }
            "unknown" => {
                outbox.begin(start.id).unwrap();
                if seed % 2 == 0 {
                    record_effect(dir, start.id);
                }
                write_synced(&dir.join("provider-down"), b"1");
            }
            _ => unreachable!(),
        }
        write_synced(&dir.join("armed"), phase.as_bytes());
        std::thread::sleep(Duration::from_secs(120));
        std::process::exit(2);
    }

    match phase {
        "before" => {
            let start = recovery
                .deliver
                .into_iter()
                .find(|d| matches!(d.effect, External::Start { .. }))
                .expect("safe replay of the intent that never started");
            assert!(start.replay);
            outbox.begin(start.id).unwrap();
            record_effect(dir, start.id);
            outbox.finish(start.id, "replayed").unwrap();
            assert!(recovery.unresolved.is_empty());
        }
        "after" => {
            assert!(
                recovery
                    .deliver
                    .iter()
                    .all(|d| !matches!(d.effect, External::Start { .. })),
                "reconciled start was delivered again"
            );
            assert_eq!(recovery.reconciled.len(), 1);
            assert!(recovery.unresolved.is_empty());
        }
        "unknown" => {
            assert!(
                recovery
                    .deliver
                    .iter()
                    .all(|d| !matches!(d.effect, External::Start { .. })),
                "outcome_unknown start was retried"
            );
            assert!(!recovery.unresolved.is_empty());
            assert_eq!(outbox.outcome_unknown(), recovery.unresolved);
            write_synced(
                &dir.join("visible"),
                format!("outcome_unknown {:?}\n", outbox.outcome_unknown()).as_bytes(),
            );
        }
        _ => unreachable!(),
    }
}

#[test]
fn outbox_child() {
    if let Ok(spec) = std::env::var(CHILD) {
        let (seed, dir) = spec.split_once(':').unwrap();
        drive(Path::new(dir), seed.parse().unwrap());
    }
}

#[test]
fn fifty_trials_show_replay_or_outcome_unknown_without_duplicates() {
    let exe = std::env::current_exe().unwrap();
    let mut before = 0;
    let mut after = 0;
    let mut unknown = 0;
    let mut unknown_with_effect = 0;
    for seed in 0..50u64 {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut child = Process::new(&exe)
            .args(["--exact", "outbox_child", "--test-threads=1", "--quiet"])
            .env(CHILD, format!("{seed}:{}", dir.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let armed = dir.join("armed");
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if armed.is_file() {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            child.try_wait().unwrap().is_none(),
            "seed {seed}: child exited before the crash window"
        );
        assert!(armed.is_file(), "seed {seed}: crash window not reached");
        child.kill().unwrap();
        child.wait().unwrap();

        let mut restarted = Process::new(&exe)
            .args(["--exact", "outbox_child", "--test-threads=1", "--quiet"])
            .env(CHILD, format!("{seed}:{}", dir.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let status = restarted.wait().unwrap();
        if !status.success() {
            let mut err = String::new();
            restarted
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut err)
                .unwrap();
            panic!("seed {seed}: restart failed ({status}): {err}");
        }

        let counts = effect_counts(dir);
        assert!(
            counts.values().all(|n| *n <= 1),
            "seed {seed}: duplicate effect {counts:?}"
        );
        let (outbox, _) = Outbox::open(&dir.join("journal"), LIMITS, |effect| {
            dir_probe(dir, effect)
        })
        .unwrap();
        outbox.journal().store().audit_verify().unwrap();
        match phase_name(seed) {
            "before" => {
                before += 1;
                assert_eq!(
                    counts.values().sum::<usize>(),
                    1,
                    "seed {seed}: replay did not land once"
                );
                assert!(outbox.outcome_unknown().is_empty());
                assert!(outbox.intents().any(|intent| {
                    matches!(intent.effect, External::Start { .. }) && intent.phase == Phase::Done
                }));
            }
            "after" => {
                after += 1;
                assert_eq!(
                    counts.values().sum::<usize>(),
                    1,
                    "seed {seed}: reconciled effect missing"
                );
                assert!(
                    outbox.outcome_unknown().is_empty(),
                    "seed {seed}: a known effect paused"
                );
                assert!(outbox.intents().any(|intent| {
                    matches!(intent.effect, External::Start { .. }) && intent.phase == Phase::Done
                }));
            }
            "unknown" => {
                unknown += 1;
                let n = counts.values().sum::<usize>();
                assert!(n <= 1, "seed {seed}: paused effect duplicated");
                if seed % 2 == 0 {
                    assert_eq!(n, 1);
                    unknown_with_effect += 1;
                } else {
                    assert_eq!(n, 0);
                }
                assert!(
                    !outbox.outcome_unknown().is_empty(),
                    "seed {seed}: outcome_unknown not visible"
                );
                let visible = fs::read_to_string(dir.join("visible")).unwrap();
                assert!(visible.contains("outcome_unknown"), "{visible}");
                assert!(payloads(outbox.journal())
                    .iter()
                    .any(|text| text == "outcome_unknown"));
            }
            _ => unreachable!(),
        }
    }
    println!(
        "outbox: 50 trials, 50 SIGKILLs, before {before}, after {after}, unknown {unknown} ({unknown_with_effect} already had the effect); duplicate effects 0"
    );
    assert!(before >= 16 && after >= 16 && unknown >= 16 && unknown_with_effect >= 8);
}

fn input(now: u64, command: Command) -> Input {
    Input { now, command }
}

/// Defect 1a: a crash between the Dispatch input and its Start intent loses nothing.
#[test]
fn crash_between_dispatch_and_intent_rebuilds_the_start() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let mut journal = Journal::open_quiet(tmp.path(), LIMITS).unwrap();
        journal
            .apply(input(
                1_000,
                Command::Add {
                    project: 1,
                    plan: plan(),
                },
            ))
            .unwrap();
        journal
            .apply(input(
                1_000,
                Command::Dispatch {
                    worker: 1,
                    entropy: 3,
                },
            ))
            .unwrap();
    }
    let performed = BTreeMap::new();
    let (outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert_eq!(recovery.deliver.len(), 1);
    assert!(matches!(recovery.deliver[0].effect, External::Start { .. }));
    assert_eq!(outbox.intents().count(), 1);
}

/// Defect 1b: a crash between Stop and its Cancel intent still delivers the Cancel.
#[test]
fn crash_between_stop_and_intent_rebuilds_the_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 3);
    outbox.begin(start.id).unwrap();
    outbox.finish(start.id, "sent").unwrap();
    drop(outbox);
    {
        let mut journal = Journal::open_quiet(tmp.path(), LIMITS).unwrap();
        journal
            .apply(input(
                1_001,
                Command::Stop(knobler_engine::Scope::Project(1)),
            ))
            .unwrap();
    }
    let (_, recovery) = open_at(tmp.path(), false, &performed);
    assert!(recovery
        .deliver
        .iter()
        .any(|d| matches!(d.effect, External::Cancel(_))));
}

fn fenced_unknown_start(dir: &Path, performed: &BTreeMap<u64, u32>) -> (Outbox, u64) {
    let (mut outbox, _) = open_at(dir, false, performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 4);
    outbox.begin(start.id).unwrap();
    drop(outbox);
    let (mut outbox, recovery) = open_at(dir, true, performed);
    assert_eq!(recovery.unresolved, vec![start.id]);
    let tick = outbox.apply(input(1_060, Command::Tick)).unwrap();
    let lease = tick
        .effects
        .iter()
        .find_map(|e| {
            if let Effect::Cancel(l) = e {
                Some(*l)
            } else {
                None
            }
        })
        .unwrap();
    let cancel = tick
        .deliver
        .iter()
        .find(|d| matches!(d.effect, External::Cancel(_)))
        .unwrap();
    outbox.begin(cancel.id).unwrap();
    outbox.finish(cancel.id, "cancelled").unwrap();
    outbox
        .apply(input(1_060, Command::Quiesced(lease)))
        .unwrap();
    (outbox, start.id)
}

/// Defect 2: provider proves absence of a fenced start: it is retired, never delivered.
#[test]
fn absent_on_a_fenced_start_is_retired_not_delivered() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, id) = fenced_unknown_start(tmp.path(), &performed);
    let recovery = outbox.reconcile(|_| Observation::Absent).unwrap();
    assert!(recovery.deliver.is_empty());
    assert_eq!(outbox.intent(id).unwrap().phase, Phase::Done);
    let next = outbox
        .apply(input(
            1_061,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert!(next.paused.is_none());
}

/// Defect 3: an observed effect on a fenced start keeps the step paused for the owner.
#[test]
fn observed_on_a_fenced_start_stays_paused_until_the_owner_resolves() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, id) = fenced_unknown_start(tmp.path(), &performed);
    let recovery = outbox
        .reconcile(|_| Observation::Observed {
            receipt: "once".into(),
        })
        .unwrap();
    assert_eq!(recovery.unresolved, vec![id]);
    let next = outbox
        .apply(input(
            1_061,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert_eq!(next.paused, Some(id));
    outbox.resolve(id, "owner-confirmed").unwrap();
    assert_eq!(outbox.state().status(1, 1), Some(Status::Done));
    assert!(outbox.outcome_unknown().is_empty());
    let next = outbox
        .apply(input(
            1_062,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert!(next.paused.is_none());
    assert!(next
        .deliver
        .iter()
        .all(|delivery| !matches!(delivery.effect, External::Start { .. })));
    assert!(next
        .effects
        .iter()
        .all(|effect| !matches!(effect, Effect::Start { .. })));
}

fn lease_of(effect: &External) -> knobler_engine::Lease {
    match effect {
        External::Start { lease, .. } | External::Cancel(lease) => *lease,
    }
}

fn start_effect(outbox: &Outbox, id: u64) -> External {
    outbox.intent(id).unwrap().effect.clone()
}

/// A receipt stays reconciled across restart until Complete lands. A tick at lease
/// expiry pauses it instead of dispatching a second start.
#[test]
fn receipt_is_reconciled_until_complete_and_expiry_pauses() {
    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 4);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    drop(outbox);

    let (outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert_eq!(recovery.reconciled, vec![start.id]);
    let lease = lease_of(&start_effect(&outbox, start.id));
    drop(outbox);

    let (mut outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert_eq!(recovery.reconciled, vec![start.id]);
    assert!(recovery
        .deliver
        .iter()
        .all(|delivery| !matches!(delivery.effect, External::Start { .. })));
    let completed = outbox
        .apply(input(
            1_001,
            Command::Complete {
                lease,
                success: true,
            },
        ))
        .unwrap();
    assert!(completed
        .effects
        .iter()
        .any(|effect| matches!(effect, Effect::Completed { .. })));
    assert_eq!(outbox.state().status(1, 1), Some(Status::Done));
    let next = outbox
        .apply(input(
            1_002,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert!(next.paused.is_none());
    assert!(next
        .deliver
        .iter()
        .all(|delivery| !matches!(delivery.effect, External::Start { .. })));
    assert_eq!(counts_of(&performed), 1);

    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 4);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    outbox.finish(start.id, "sent").unwrap();
    let tick = outbox.apply(input(1_060, Command::Tick)).unwrap();
    assert!(tick
        .deliver
        .iter()
        .any(|delivery| matches!(delivery.effect, External::Cancel(_))));
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
    let lease = tick
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Cancel(lease) => Some(*lease),
            _ => None,
        })
        .unwrap();
    let cancel = tick
        .deliver
        .iter()
        .find(|delivery| matches!(delivery.effect, External::Cancel(_)))
        .unwrap();
    outbox.begin(cancel.id).unwrap();
    outbox.finish(cancel.id, "cancelled").unwrap();
    let complete = outbox
        .apply(input(
            1_060,
            Command::Complete {
                lease,
                success: true,
            },
        ))
        .unwrap();
    assert!(
        complete
            .effects
            .iter()
            .all(|effect| !matches!(effect, Effect::Completed { .. })),
        "a fenced completion does not land"
    );
    outbox
        .apply(input(1_060, Command::Quiesced(lease)))
        .unwrap();
    let paused = outbox
        .apply(input(
            1_061,
            Command::Dispatch {
                worker: 2,
                entropy: 8,
            },
        ))
        .unwrap();
    assert_eq!(paused.paused, Some(start.id));
    assert!(paused.deliver.is_empty());
    assert_eq!(counts_of(&performed), 1);
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
}

/// Quiesce at the expiry instant both fences and clears the lease. The stored receipt
/// still blocks the next start, and a crash before the cancel row rebuilds that cancel.
#[test]
fn quiesce_at_expiry_keeps_one_effect() {
    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 4);
    let lease = lease_of(&start.effect);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    outbox.finish(start.id, "sent").unwrap();
    let quiesced = outbox
        .apply(input(1_060, Command::Quiesced(lease)))
        .unwrap();
    assert!(quiesced
        .deliver
        .iter()
        .any(|delivery| matches!(delivery.effect, External::Cancel(_))));
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
    let paused = outbox
        .apply(input(
            1_061,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert_eq!(paused.paused, Some(start.id));
    assert!(paused
        .deliver
        .iter()
        .all(|delivery| !matches!(delivery.effect, External::Start { .. })));
    assert_eq!(counts_of(&performed), 1);

    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 4);
    let lease = lease_of(&start.effect);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    outbox.finish(start.id, "sent").unwrap();
    drop(outbox);
    {
        let mut journal = Journal::open_quiet(tmp.path(), LIMITS).unwrap();
        journal
            .apply(input(1_060, Command::Quiesced(lease)))
            .unwrap();
    }
    let (mut outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert!(
        recovery
            .deliver
            .iter()
            .any(|delivery| matches!(delivery.effect, External::Cancel(_))),
        "the cancel emitted by the clearing input is rebuilt"
    );
    assert_eq!(recovery.unresolved, vec![start.id]);
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
    let paused = outbox
        .apply(input(
            1_061,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert_eq!(paused.paused, Some(start.id));
    assert_eq!(counts_of(&performed), 1);
}

/// begin refuses a start once its lease is fenced, including one that was only an intent.
#[test]
fn begin_rejects_a_start_after_its_lease_is_fenced() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 3);
    let stopped = outbox
        .apply(input(1_001, Command::Stop(knobler_engine::Scope::Global)))
        .unwrap();
    let err = outbox.begin(start.id).unwrap_err();
    assert!(matches!(
        err,
        OutboxError::Phase {
            phase: Phase::Done,
            ..
        }
    ));
    let cancel = stopped
        .deliver
        .iter()
        .find(|delivery| matches!(delivery.effect, External::Cancel(_)))
        .unwrap();
    let lease = lease_of(&cancel.effect);
    outbox.begin(cancel.id).unwrap();
    outbox.finish(cancel.id, "cancelled").unwrap();
    outbox
        .apply(input(1_001, Command::Quiesced(lease)))
        .unwrap();
    outbox
        .apply(input(1_002, Command::Resume(knobler_engine::Scope::Global)))
        .unwrap();
    let again = outbox
        .apply(input(
            1_003,
            Command::Dispatch {
                worker: 2,
                entropy: 9,
            },
        ))
        .unwrap();
    assert!(again.paused.is_none());
    let second = again
        .deliver
        .iter()
        .find(|delivery| matches!(delivery.effect, External::Start { .. }))
        .unwrap();
    assert_ne!(second.id, start.id);

    let tmp = tempfile::tempdir().unwrap();
    let mut performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 3);
    outbox.begin(start.id).unwrap();
    perform(&mut performed, start.id);
    outbox
        .apply(input(1_001, Command::Stop(knobler_engine::Scope::Global)))
        .unwrap();
    let err = outbox.begin(start.id).unwrap_err();
    assert!(matches!(err, OutboxError::NotLive(_)));
    outbox.finish(start.id, "sent").unwrap();
    assert_eq!(outbox.outcome_unknown(), vec![start.id]);
    assert_eq!(counts_of(&performed), 1);
}

/// Defect 2b: Stop before begin, then crash: the dead start is not delivered.
#[test]
fn stop_before_begin_then_reopen_does_not_deliver_the_start() {
    let tmp = tempfile::tempdir().unwrap();
    let performed = BTreeMap::new();
    let (mut outbox, _) = open_at(tmp.path(), false, &performed);
    let start = add_and_dispatch(&mut outbox, 1_000, 3);
    outbox
        .apply(input(1_001, Command::Stop(knobler_engine::Scope::Global)))
        .unwrap();
    drop(outbox);
    let (outbox, recovery) = open_at(tmp.path(), false, &performed);
    assert!(!recovery
        .deliver
        .iter()
        .any(|d| matches!(d.effect, External::Start { .. })));
    assert_eq!(outbox.intent(start.id).unwrap().phase, Phase::Done);
}

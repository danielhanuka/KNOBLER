//! CORE-08 / CORE-09: seeded fault-injection simulation, run by `cargo test` in `scripts/ci.sh`.

use knobler_engine::sim::{run, Config, Outcome};

fn seeds() -> u64 {
    std::env::var("KNOBLER_SIM_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000)
}

#[test]
fn thousand_seeds_hold_every_invariant() {
    let config = Config::default();
    let n = seeds();
    assert!(n >= 1_000 || std::env::var("KNOBLER_SIM_SEEDS").is_ok());
    let mut totals = knobler_engine::sim::Stats::default();
    let mut failures = Vec::new();
    for seed in 0..n {
        let o = run(seed, &config);
        if let Some(v) = &o.violation {
            failures.push(format!("seed {seed}: {v}"));
        }
        let s = &o.stats;
        totals.inputs += s.inputs;
        totals.starts += s.starts;
        totals.completions += s.completions;
        totals.crashes += s.crashes;
        totals.stops += s.stops;
        totals.approval_timeouts += s.approval_timeouts;
        totals.approval_timeouts_approved += s.approval_timeouts_approved;
        totals.loop_halts += s.loop_halts;
        totals.fenced_reports += s.fenced_reports;
    }
    println!("sim: {n} seeds, {} failing; totals {totals:?}", failures.len());
    assert!(failures.is_empty(), "failing seeds (replay with KNOBLER_SIM_SEED):\n{}", failures.join("\n"));
    // The run must actually exercise the faults it claims to cover.
    assert!(totals.crashes > 0 && totals.stops > 0 && totals.fenced_reports > 0);
    assert!(totals.approval_timeouts > 0 && totals.loop_halts > 0);
    assert_eq!(totals.approval_timeouts_approved, 0);
}

#[test]
fn every_seed_replays_identically() {
    let config = Config::default();
    for seed in 0..50 {
        let (a, b) = (run(seed, &config), run(seed, &config));
        assert_eq!(a, b, "seed {seed} diverged");
        assert_eq!(a.digest(), b.digest());
    }
}

/// A checker deliberately stricter than the engine's real limit makes some seeds fail;
/// each failing seed must reproduce the same trace, digest and violation on replay.
#[test]
fn failing_seed_replays_identically() {
    let strict = Config { assert_parallel: Some(1), ..Config::default() };
    let failing: Vec<Outcome> = (0..200).map(|s| run(s, &strict)).filter(|o| o.violation.is_some()).take(5).collect();
    assert!(!failing.is_empty(), "the strict checker found no failing seed");
    for first in failing {
        let again = run(first.seed, &strict);
        assert_eq!(again.trace, first.trace);
        assert_eq!(again.violation, first.violation);
        assert_eq!(again.digest(), first.digest());
        println!("seed {} fails identically: digest {:016x}, {} trace lines, {}",
            first.seed, first.digest(), first.trace.len(), first.violation.as_deref().unwrap_or(""));
    }
}

/// `KNOBLER_SIM_SEED=<n> cargo test -p knobler-engine --test sim replay_seed -- --nocapture`
#[test]
fn replay_seed() {
    let Some(seed) = std::env::var("KNOBLER_SIM_SEED").ok().and_then(|v| v.parse().ok()) else { return };
    let strict = std::env::var("KNOBLER_SIM_STRICT").is_ok();
    let config = Config { assert_parallel: strict.then_some(1), ..Config::default() };
    let o = run(seed, &config);
    for line in &o.trace {
        println!("{line}");
    }
    println!("digest {:016x} violation {:?} stats {:?}", o.digest(), o.violation, o.stats);
}

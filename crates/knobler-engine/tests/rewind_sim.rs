//! CORE-12: seeded simulation of rewind and fork inputs keeps every journal invariant.

use knobler_engine::rewind::sim::{run, Stats};

fn seeds() -> u64 {
    std::env::var("KNOBLER_SIM_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1_000)
}

#[test]
fn thousand_seeds_with_rewind_and_fork_hold_every_invariant() {
    let n = seeds();
    assert!(n >= 1_000 || std::env::var("KNOBLER_SIM_SEEDS").is_ok());
    let mut totals = Stats::default();
    let mut failures = Vec::new();
    for seed in 0..n {
        let o = run(seed);
        if let Some(v) = &o.violation {
            failures.push(format!("seed {seed}: {v}"));
        }
        totals.snapshots += o.stats.snapshots;
        totals.rewinds += o.stats.rewinds;
        totals.forks += o.stats.forks;
        totals.rejected += o.stats.rejected;
        totals.crashes += o.stats.crashes;
    }
    println!("rewind sim: {n} seeds, {} failing; totals {totals:?}", failures.len());
    assert!(failures.is_empty(), "failing seeds:\n{}", failures.join("\n"));
    assert!(totals.snapshots > 0 && totals.rewinds > 0 && totals.forks > 0);
    assert!(totals.rejected > 0 && totals.crashes > 0);
}

#[test]
fn every_seed_replays_identically() {
    for seed in 0..50 {
        assert_eq!(run(seed), run(seed), "seed {seed} diverged");
    }
}

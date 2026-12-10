//! LRN-03 / T82: learned router versus the fixed-rule baseline on recorded sim outcomes.

use std::collections::BTreeMap;

use knobler_learn::router::{
    BenchConfig, Candidate, Decision, Outcome, Query, Reason, RouteError, Router, RouterConfig,
    Task, evaluate, parse_tasks, wilson_lower,
};

/// Deterministic xorshift so the recorded benchmark is reproducible.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

fn outcome(provider: &str, family: &str, verified: bool) -> Outcome {
    Outcome {
        provider: provider.into(),
        family: family.into(),
        verified,
        wall_ms: 1000,
        rework: u32::from(!verified),
        quota_units: 1,
        failure_mode: if verified { "-" } else { "gate-fail" }.into(),
    }
}

/// `rates[family][provider]` = true pass percent.
fn recorded(seed: u64, count: usize, rates: &[(&str, &[(&str, u64)])]) -> Vec<Task> {
    let mut rng = Rng(seed);
    (0..count)
        .map(|i| {
            let (family, providers) = rates[i % rates.len()];
            let outcomes = providers
                .iter()
                .map(|(p, pct)| (p.to_string(), outcome(p, family, rng.chance(*pct))))
                .collect::<BTreeMap<_, _>>();
            Task {
                family: family.into(),
                outcomes,
            }
        })
        .collect()
}

fn baselines(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(f, a)| (f.to_string(), a.to_string()))
        .collect()
}

fn free(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn router_adopted_when_it_beats_baseline_on_recorded_outcomes() {
    let tasks = recorded(
        7,
        600,
        &[
            ("rust", &[("sim-a", 55), ("sim-b", 85)]),
            ("web", &[("sim-a", 60), ("sim-b", 88)]),
        ],
    );
    let base = baselines(&[("rust", "sim-a"), ("web", "sim-a")]);
    let report = evaluate(
        &tasks,
        &base,
        &free(&["sim-a", "sim-b"]),
        &BenchConfig::default(),
    );
    println!("{}", report.render());
    assert_eq!(report.decision, Decision::Adopt);
    assert!(report.learned_rate > report.baseline_rate + 0.1);
}

#[test]
fn router_stays_on_baseline_when_baseline_is_best() {
    let tasks = recorded(
        11,
        600,
        &[
            ("rust", &[("sim-a", 90), ("sim-b", 50)]),
            ("web", &[("sim-a", 90), ("sim-b", 55)]),
        ],
    );
    let base = baselines(&[("rust", "sim-a"), ("web", "sim-a")]);
    let report = evaluate(
        &tasks,
        &base,
        &free(&["sim-a", "sim-b"]),
        &BenchConfig::default(),
    );
    println!("{}", report.render());
    assert_eq!(report.decision, Decision::StayOnBaseline);
    let mut router = Router::new(RouterConfig::default());
    router.apply_benchmark(&report);
    assert!(!router.is_adopted());
}

#[test]
fn identical_providers_do_not_adopt() {
    let tasks = recorded(3, 600, &[("rust", &[("sim-a", 70), ("sim-b", 70)])]);
    let base = baselines(&[("rust", "sim-a")]);
    let report = evaluate(
        &tasks,
        &base,
        &free(&["sim-a", "sim-b"]),
        &BenchConfig::default(),
    );
    assert_eq!(report.decision, Decision::StayOnBaseline);
}

#[test]
fn too_little_data_stays_on_baseline() {
    let tasks = recorded(5, 12, &[("rust", &[("sim-a", 20), ("sim-b", 95)])]);
    let base = baselines(&[("rust", "sim-a")]);
    let report = evaluate(
        &tasks,
        &base,
        &free(&["sim-a", "sim-b"]),
        &BenchConfig::default(),
    );
    assert_eq!(report.decision, Decision::StayOnBaseline);
}

fn trained(adopted: bool) -> Router {
    let mut router = Router::new(RouterConfig {
        min_samples: 10,
        explore_every: 0,
        low_quota_bp: 1_000,
    });
    for i in 0..40 {
        router.record(&outcome("sim-a", "rust", i % 2 == 0));
        router.record(&outcome("sim-b", "rust", i % 10 != 0));
    }
    if adopted {
        let report = evaluate(
            &recorded(7, 600, &[("rust", &[("sim-a", 50), ("sim-b", 90)])]),
            &baselines(&[("rust", "sim-a")]),
            &free(&["sim-a", "sim-b"]),
            &BenchConfig::default(),
        );
        router.apply_benchmark(&report);
        assert!(router.is_adopted());
    }
    router
}

fn query<'a>(candidates: &'a [Candidate]) -> Query<'a> {
    Query {
        family: "rust",
        candidates,
        baseline: "sim-a",
        pinned: None,
        long_step: false,
    }
}

#[test]
fn unadopted_router_returns_baseline() {
    let mut router = trained(false);
    let cands = [Candidate::free("sim-a"), Candidate::free("sim-b")];
    let c = router.choose(&query(&cands)).unwrap();
    assert_eq!((c.adapter.as_str(), c.reason), ("sim-a", Reason::Baseline));
}

#[test]
fn adopted_router_picks_better_provider() {
    let mut router = trained(true);
    let cands = [Candidate::free("sim-a"), Candidate::free("sim-b")];
    let c = router.choose(&query(&cands)).unwrap();
    assert_eq!((c.adapter.as_str(), c.reason), ("sim-b", Reason::Learned));
}

#[test]
fn metered_candidates_are_never_chosen() {
    let mut router = trained(true);
    let mut paid = Candidate::free("sim-b");
    paid.zero_cost = false;
    let cands = [Candidate::free("sim-a"), paid.clone()];
    assert_eq!(router.choose(&query(&cands)).unwrap().adapter, "sim-a");
    let only_paid = [paid];
    assert_eq!(
        router.choose(&query(&only_paid)),
        Err(RouteError::NoEligible)
    );
}

#[test]
fn exploration_only_among_zero_cost_adapters() {
    let mut router = Router::new(RouterConfig {
        min_samples: 10,
        explore_every: 1,
        low_quota_bp: 1_000,
    });
    let mut paid = Candidate::free("paid");
    paid.zero_cost = false;
    let cands = [Candidate::free("sim-a"), Candidate::free("sim-b"), paid];
    for _ in 0..50 {
        let c = router.choose(&query(&cands)).unwrap();
        assert_ne!(c.adapter, "paid");
        let (_, seen) = router.tally(&c.adapter, "rust");
        if seen < 10 {
            assert_eq!(c.reason, Reason::Explore);
        }
        router.record(&outcome(&c.adapter, "rust", true));
    }
    let (_, a) = router.tally("sim-a", "rust");
    let (_, b) = router.tally("sim-b", "rust");
    assert!(a >= 10 && b >= 10, "both sampled to the minimum: {a} {b}");
    assert_eq!(router.tally("paid", "rust"), (0, 0));
}

#[test]
fn pinned_session_model_is_never_overridden() {
    let mut router = trained(true);
    let cands = [Candidate::free("sim-a"), Candidate::free("sim-b")];
    let mut q = query(&cands);
    q.pinned = Some("sim-a");
    let c = router.choose(&q).unwrap();
    assert_eq!((c.adapter.as_str(), c.reason), ("sim-a", Reason::Pinned));
    let mut exploring = Router::new(RouterConfig {
        explore_every: 1,
        ..RouterConfig::default()
    });
    assert_eq!(exploring.choose(&q).unwrap().reason, Reason::Pinned);
}

#[test]
fn long_step_avoids_provider_near_quota_end() {
    let mut router = trained(true);
    let mut low = Candidate::free("sim-b");
    low.quota_remaining_bp = Some(200);
    let cands = [Candidate::free("sim-a"), low];
    let mut q = query(&cands);
    q.long_step = true;
    assert_eq!(router.choose(&q).unwrap().adapter, "sim-a");
    q.long_step = false;
    assert_eq!(router.choose(&q).unwrap().adapter, "sim-b");
}

#[test]
fn ineligible_baseline_falls_back_to_best_eligible() {
    let mut router = trained(false);
    let cands = [Candidate::free("sim-b")];
    let c = router.choose(&query(&cands)).unwrap();
    assert_eq!(
        (c.adapter.as_str(), c.reason),
        ("sim-b", Reason::BaselineIneligible)
    );
}

#[test]
fn small_samples_do_not_move_the_router() {
    let mut router = Router::new(RouterConfig::default());
    for _ in 0..5 {
        router.record(&outcome("sim-b", "rust", true));
        router.record(&outcome("sim-a", "rust", false));
    }
    let report = evaluate(
        &recorded(7, 600, &[("rust", &[("sim-a", 50), ("sim-b", 90)])]),
        &baselines(&[("rust", "sim-a")]),
        &free(&["sim-a", "sim-b"]),
        &BenchConfig::default(),
    );
    router.apply_benchmark(&report);
    let cands = [Candidate::free("sim-a"), Candidate::free("sim-b")];
    assert_eq!(
        router.choose(&query(&cands)).unwrap().reason,
        Reason::Baseline
    );
}

#[test]
fn wilson_bound_is_conservative() {
    assert!(wilson_lower(10, 10) < 1.0);
    assert!(wilson_lower(90, 100) > wilson_lower(9, 10));
    assert_eq!(wilson_lower(0, 0), 0.0);
}

#[test]
fn parse_tasks_groups_rows_and_rejects_garbage() {
    let text = "# c\nt1\trust\tsim-a\t1\t10\t0\t1\t-\nt1\trust\tsim-b\t0\t20\t1\t1\tgate-fail\n";
    let tasks = parse_tasks(text).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].outcomes.len(), 2);
    assert!(parse_tasks("t1\trust\tsim-a\tmaybe\t1\t0\t1\t-\n").is_err());
    assert!(parse_tasks("short\n").is_err());
}

#[test]
fn parse_tasks_rejects_duplicate_provider_rows() {
    let text = "t1\trust\tsim-a\t1\t10\t0\t1\t-\nt1\trust\tsim-a\t0\t20\t1\t1\tgate-fail\n";
    assert_eq!(
        parse_tasks(text).unwrap_err(),
        "line 2: duplicate outcome for task t1 provider sim-a"
    );
}

#[test]
fn parse_tasks_rejects_inconsistent_task_families() {
    let text = "t1\trust\tsim-a\t1\t10\t0\t1\t-\nt1\tweb\tsim-b\t0\t20\t1\t1\tgate-fail\n";
    assert_eq!(
        parse_tasks(text).unwrap_err(),
        "line 2: inconsistent family for task t1"
    );
}

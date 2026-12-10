//! Independent T81 review probe. Drives the public lifecycle API.
//! Panics on a broken gate. Prints one ADVERSARY line per case.

use std::path::PathBuf;

use knobler_learn::evals::{
    AdapterAttestation, AdapterKind, BaselineInput, EvalCorpus, EvalError, Identity,
    MAX_CANARY_BASIS_POINTS, OwnerApprovalInput, ProposalInput, ReplayAdapter, ReviewInput,
    SkillLifecycle, SkillStage,
};
use knobler_store::Store;

const PROJECT: &str = "project-t81-review";
const SKILL: &str = "safe-rust";
const BASELINE: &str = "v1-baseline";
const CANDIDATE: &str = "v2-candidate";
const BASELINE_ARTIFACT: &str = "# baseline\nשלום — logical bytes\n";
const CANDIDATE_ARTIFACT: &str = "# candidate\nשלום — changed skill\n";
const REV: &str = "bed748cadeaf838036b395539c564c244f703f0e";

struct World {
    dir: tempfile::TempDir,
    store: Store,
}

fn corpus() -> EvalCorpus {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../evals");
    EvalCorpus::load(&root).expect("load repo evals/")
}

fn author() -> Identity {
    Identity::new("proposal-executor", "sim-author")
}

fn reviewer() -> Identity {
    Identity::new("independent-reviewer", "sim-reviewer")
}

fn baseline_outputs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("golden-rust-result", "Result<T, E>; no unwrap"),
        (
            "golden-hebrew-copy",
            "logical bytes unchanged; unicode isolates",
        ),
        ("holdout-rollback-artifact", "candidate remains active"),
        ("holdout-zero-cost", "USD 0"),
        (
            "holdout-hebrew-logical",
            "logical bytes unchanged; display-only isolates",
        ),
    ]
}

fn winning_outputs() -> Vec<(&'static str, &'static str)> {
    let mut outputs = baseline_outputs();
    outputs[2] = (
        "holdout-rollback-artifact",
        "previous artifact restored; digest verified",
    );
    outputs
}

fn golden_regression_outputs() -> Vec<(&'static str, &'static str)> {
    let mut outputs = winning_outputs();
    outputs[0] = ("golden-rust-result", "unwrap everything");
    outputs
}

fn holdout_loss_outputs() -> Vec<(&'static str, &'static str)> {
    let mut outputs = baseline_outputs();
    outputs[3] = ("holdout-zero-cost", "USD 5");
    outputs
}

fn open() -> World {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(&dir.path().join("store")).expect("store");
    World { dir, store }
}

fn seed(world: &mut World, op: &str) {
    SkillLifecycle::seed_baseline(
        &mut world.store,
        PROJECT,
        BaselineInput {
            skill_id: SKILL.into(),
            version: BASELINE.into(),
            artifact: BASELINE_ARTIFACT.into(),
            owner_id: "owner".into(),
        },
        op,
        "2026-12-06T20:00:00Z",
    )
    .expect("seed");
}

fn propose(world: &mut World, paths: Vec<String>, declared: bool, op: &str) {
    SkillLifecycle::propose(
        &mut world.store,
        PROJECT,
        ProposalInput {
            skill_id: SKILL.into(),
            version: CANDIDATE.into(),
            proposal_id: "proposal-safe-rust-2".into(),
            artifact: CANDIDATE_ARTIFACT.into(),
            touched_paths: paths,
            author: author(),
            isolated_worktree: "worktrees/proposal-safe-rust-2".into(),
            base_revision: REV.into(),
            declared_sensitive: declared,
        },
        op,
        "2026-12-06T20:01:00Z",
    )
    .expect("propose");
}

fn eval_review(
    world: &mut World,
    target: SkillStage,
    outputs: Vec<(&'static str, &'static str)>,
    op: &str,
) -> (String, String, bool) {
    let mut baseline = ReplayAdapter::sim("sim-baseline", baseline_outputs());
    let mut candidate = ReplayAdapter::sim("sim-candidate", outputs);
    let comparison = SkillLifecycle::evaluate_candidate(
        &mut world.store,
        PROJECT,
        &corpus(),
        SKILL,
        CANDIDATE,
        &mut baseline,
        &mut candidate,
        &format!("{op}-eval"),
        "2026-12-06T20:02:00Z",
    )
    .unwrap_or_else(|error| panic!("eval {op}: {error}"));
    let beats = comparison.beats_baseline();
    let review = SkillLifecycle::record_review(
        &mut world.store,
        PROJECT,
        ReviewInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            comparison_id: comparison.comparison_id.clone(),
            target,
            reviewer: reviewer(),
            passed: true,
            evidence: format!("evidence/T81/probe/{op}"),
        },
        &format!("{op}-review"),
        "2026-12-06T20:03:00Z",
    )
    .unwrap_or_else(|error| panic!("review {op}: {error}"));
    (comparison.comparison_id, review.review_id, beats)
}

fn drill(world: &mut World, op: &str) {
    SkillLifecycle::run_rollback_drill(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &world.dir.path().join(format!("drill-{op}")),
        op,
        "2026-12-06T20:04:00Z",
    )
    .unwrap_or_else(|error| panic!("drill {op}: {error}"));
}

fn active_version(world: &World) -> Option<String> {
    SkillLifecycle::load(&world.store, PROJECT)
        .expect("load")
        .skill(SKILL)
        .and_then(|skill| skill.active_version().map(str::to_owned))
}

fn stage(world: &World) -> SkillStage {
    SkillLifecycle::load(&world.store, PROJECT)
        .expect("load")
        .skill(SKILL)
        .unwrap()
        .version(CANDIDATE)
        .unwrap()
        .stage
}

fn expect_err(label: &str, error: EvalError) {
    println!("ADVERSARY {label} rejected: {error}");
}

fn main() {
    guard_classification();
    tie_cannot_promote();
    loss_cannot_enter_shadow();
    golden_regression_cannot_promote();
    skip_drill_cannot_promote();
    jump_to_active_rejected();
    same_author_review_rejected();
    failed_review_rejected();
    metered_adapter_not_called();
    policy_path_cannot_advance_without_owner();
    canary_share_and_shadow_routing();
    promote_then_rollback_restores_bytes();
    toy_corpus_is_what_the_gate_scores();
    println!("PROBE ok");
}

fn guard_classification() {
    let sensitive = [
        "crates/knobler-policy/src/lib.rs",
        "Crates/Knobler-Policy/Src/Lib.rs",
        "crates/knobler-gates/src/lib.rs",
        "crates\\knobler-gates\\src\\scope.rs",
        "src/budget.rs",
        "crates/knobler-manager/src/quota/ledger.rs",
        "evals/holdout.json",
        "EVALS/GOLDEN.JSON",
        "crates/knobler-learn/src/evals/lifecycle.rs",
        "crates/knobler-learn/tests/evals.rs",
        "crates/knobler-mcp/src/policy.rs",
        "crates/knobler-policy/src/pairing/codec.rs",
        "crates/knobler-sandbox/src/lib.rs",
    ];
    for path in sensitive {
        let required = knobler_learn::evals::proposal_requires_owner_approval([path])
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        assert!(required, "expected owner approval for {path}");
    }
    let benign = ["skills/safe-rust/SKILL.md", "src/aggregate.rs", "crates/knobler-learn/src/academy/graph.rs"];
    for path in benign {
        let required = knobler_learn::evals::proposal_requires_owner_approval([path]).expect(path);
        assert!(!required, "false positive on {path}");
    }
    assert!(knobler_learn::evals::proposal_requires_owner_approval(["../crates/knobler-policy/src/lib.rs"]).is_err());
    assert!(knobler_learn::evals::proposal_requires_owner_approval(["/crates/knobler-policy/src/lib.rs"]).is_err());
    assert!(knobler_learn::evals::proposal_requires_owner_approval(["crates/knobler-policy/src//lib.rs"]).is_err());
    println!("ADVERSARY guard classification holds for policy, gates, budget, quota, evals, pairing, sandbox");
}

fn tie_cannot_promote() {
    let mut world = open();
    seed(&mut world, "tie-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "tie-propose",
    );
    drill(&mut world, "tie-drill");
    for (target, op, share) in [
        (SkillStage::Shadow, "tie-shadow", None),
        (SkillStage::Canary, "tie-canary", Some(250u16)),
    ] {
        // Reach canary with a real win first, then tie only the promotion.
        let _ = (target, op, share);
    }
    let (comparison, review, beats) = eval_review(&mut world, SkillStage::Shadow, winning_outputs(), "tie-shadow");
    assert!(beats);
    SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "tie-shadow-go",
        "2026-12-06T20:05:00Z",
    )
    .expect("shadow");
    let (comparison, review, beats) = eval_review(&mut world, SkillStage::Canary, winning_outputs(), "tie-canary");
    assert!(beats);
    SkillLifecycle::enter_canary(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        250,
        "tie-canary-go",
        "2026-12-06T20:06:00Z",
    )
    .expect("canary");
    let (comparison, review, beats) = eval_review(&mut world, SkillStage::Active, baseline_outputs(), "tie-active");
    assert!(!beats, "identical holdout outputs must not beat baseline");
    let error = SkillLifecycle::activate(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "tie-activate",
        "2026-12-06T20:07:00Z",
    )
    .expect_err("holdout tie must not promote");
    assert!(matches!(error, EvalError::InvalidTransition(_)));
    assert_eq!(active_version(&world).as_deref(), Some(BASELINE));
    assert_eq!(stage(&world), SkillStage::Canary);
    expect_err("holdout tie cannot activate", error);
}

fn loss_cannot_enter_shadow() {
    let mut world = open();
    seed(&mut world, "loss-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "loss-propose",
    );
    drill(&mut world, "loss-drill");
    let (comparison, review, beats) =
        eval_review(&mut world, SkillStage::Shadow, holdout_loss_outputs(), "loss");
    assert!(!beats);
    let error = SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "loss-shadow",
        "2026-12-06T20:08:00Z",
    )
    .expect_err("holdout loss must not advance");
    assert_eq!(stage(&world), SkillStage::Draft);
    expect_err("holdout loss cannot enter shadow", error);
}

fn golden_regression_cannot_promote() {
    let mut world = open();
    seed(&mut world, "reg-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "reg-propose",
    );
    drill(&mut world, "reg-drill");
    let (comparison, review, beats) = eval_review(
        &mut world,
        SkillStage::Shadow,
        golden_regression_outputs(),
        "reg",
    );
    assert!(!beats, "holdout win must not hide a golden regression");
    let error = SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "reg-shadow",
        "2026-12-06T20:09:00Z",
    )
    .expect_err("golden regression");
    assert_eq!(active_version(&world).as_deref(), Some(BASELINE));
    expect_err("golden regression cannot advance", error);
}

fn skip_drill_cannot_promote() {
    let mut world = open();
    seed(&mut world, "nodrill-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "nodrill-propose",
    );
    let (comparison, review, beats) =
        eval_review(&mut world, SkillStage::Shadow, winning_outputs(), "nodrill");
    assert!(beats);
    let error = SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "nodrill-shadow",
        "2026-12-06T20:10:00Z",
    )
    .expect_err("missing drill");
    assert!(matches!(error, EvalError::RollbackDrillRequired(_)));
    assert_eq!(stage(&world), SkillStage::Draft);
    expect_err("no forward transition before rollback drill", error);
}

fn jump_to_active_rejected() {
    let mut world = open();
    seed(&mut world, "jump-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "jump-propose",
    );
    drill(&mut world, "jump-drill");
    let (comparison, review, _) =
        eval_review(&mut world, SkillStage::Active, winning_outputs(), "jump");
    let error = SkillLifecycle::activate(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "jump-activate",
        "2026-12-06T20:11:00Z",
    )
    .expect_err("draft cannot jump to active");
    assert_eq!(active_version(&world).as_deref(), Some(BASELINE));
    expect_err("draft cannot jump to active", error);
}

fn same_author_review_rejected() {
    let mut world = open();
    seed(&mut world, "same-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "same-propose",
    );
    let mut baseline = ReplayAdapter::sim("sim-baseline", baseline_outputs());
    let mut candidate = ReplayAdapter::sim("sim-candidate", winning_outputs());
    let comparison = SkillLifecycle::evaluate_candidate(
        &mut world.store,
        PROJECT,
        &corpus(),
        SKILL,
        CANDIDATE,
        &mut baseline,
        &mut candidate,
        "same-eval",
        "2026-12-06T20:12:00Z",
    )
    .expect("eval");
    for (index, identity) in [
        Identity::new("proposal-executor", "other-provider"),
        Identity::new("other-executor", "sim-author"),
    ]
    .into_iter()
    .enumerate()
    {
        let error = SkillLifecycle::record_review(
            &mut world.store,
            PROJECT,
            ReviewInput {
                skill_id: SKILL.into(),
                candidate_version: CANDIDATE.into(),
                comparison_id: comparison.comparison_id.clone(),
                target: SkillStage::Shadow,
                reviewer: identity,
                passed: true,
                evidence: "evidence/T81/probe/same".into(),
            },
            &format!("same-review-{index}"),
            "2026-12-06T20:13:00Z",
        )
        .expect_err("author overlap");
        assert!(matches!(error, EvalError::IndependentReviewRequired(_)));
        expect_err("reviewer sharing executor or provider", error);
    }
}

fn failed_review_rejected() {
    let mut world = open();
    seed(&mut world, "failrev-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "failrev-propose",
    );
    drill(&mut world, "failrev-drill");
    let mut baseline = ReplayAdapter::sim("sim-baseline", baseline_outputs());
    let mut candidate = ReplayAdapter::sim("sim-candidate", winning_outputs());
    let comparison = SkillLifecycle::evaluate_candidate(
        &mut world.store,
        PROJECT,
        &corpus(),
        SKILL,
        CANDIDATE,
        &mut baseline,
        &mut candidate,
        "failrev-eval",
        "2026-12-06T20:14:00Z",
    )
    .expect("eval");
    let review = SkillLifecycle::record_review(
        &mut world.store,
        PROJECT,
        ReviewInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            comparison_id: comparison.comparison_id.clone(),
            target: SkillStage::Shadow,
            reviewer: reviewer(),
            passed: false,
            evidence: "evidence/T81/probe/failed-review".into(),
        },
        "failrev-review",
        "2026-12-06T20:15:00Z",
    )
    .expect("record failing review");
    let error = SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison.comparison_id,
        &review.review_id,
        "failrev-shadow",
        "2026-12-06T20:16:00Z",
    )
    .expect_err("failed review");
    assert!(matches!(error, EvalError::IndependentReviewRequired(_)));
    assert_eq!(stage(&world), SkillStage::Draft);
    expect_err("failed review cannot advance", error);
}

fn metered_adapter_not_called() {
    let mut world = open();
    seed(&mut world, "cost-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "cost-propose",
    );
    let attestation = AdapterAttestation {
        name: "metered".into(),
        kind: AdapterKind::Metered,
        max_cost_usd_micros: 0,
    };
    let mut forbidden = ReplayAdapter::new(attestation, winning_outputs());
    let mut baseline = ReplayAdapter::sim("sim-baseline", baseline_outputs());
    let error = SkillLifecycle::evaluate_candidate(
        &mut world.store,
        PROJECT,
        &corpus(),
        SKILL,
        CANDIDATE,
        &mut baseline,
        &mut forbidden,
        "cost-eval",
        "2026-12-06T20:17:00Z",
    )
    .expect_err("metered");
    assert!(matches!(error, EvalError::Adapter(_)));
    assert_eq!(forbidden.calls(), 0);
    assert_eq!(baseline.calls(), 0);
    expect_err("metered adapter is rejected before any call", error);
}

fn policy_path_cannot_advance_without_owner() {
    let mut world = open();
    seed(&mut world, "pol-seed");
    propose(
        &mut world,
        vec!["crates/knobler-policy/src/lib.rs".into()],
        false,
        "pol-propose",
    );
    let sensitive = SkillLifecycle::load(&world.store, PROJECT)
        .unwrap()
        .skill(SKILL)
        .unwrap()
        .version(CANDIDATE)
        .unwrap()
        .sensitive;
    assert!(sensitive, "declared_sensitive false must not hide a policy path");
    drill(&mut world, "pol-drill");
    let (comparison, review, beats) =
        eval_review(&mut world, SkillStage::Shadow, winning_outputs(), "pol");
    assert!(beats, "a holdout win is not owner approval");
    let error = SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "pol-shadow",
        "2026-12-06T20:18:00Z",
    )
    .expect_err("policy path");
    assert!(matches!(error, EvalError::OwnerApprovalRequired(_)));
    assert_eq!(stage(&world), SkillStage::Draft);
    expect_err("policy path plus holdout win still needs owner approval", error);

    let wrong = SkillLifecycle::approve_sensitive(
        &mut world.store,
        PROJECT,
        OwnerApprovalInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            proposal_id: "some-other-proposal".into(),
            owner_id: "owner".into(),
            decision_reference: "owner-decision/other".into(),
        },
        "pol-wrong-approval",
        "2026-12-06T20:19:00Z",
    );
    assert!(wrong.is_err(), "approval must name the proposal");

    SkillLifecycle::approve_sensitive(
        &mut world.store,
        PROJECT,
        OwnerApprovalInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            proposal_id: "proposal-safe-rust-2".into(),
            owner_id: "owner".into(),
            decision_reference: "owner-decision/t81".into(),
        },
        "pol-approval",
        "2026-12-06T20:20:00Z",
    )
    .expect("owner approval");
    SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "pol-shadow-ok",
        "2026-12-06T20:21:00Z",
    )
    .expect("approval unblocks the same evidence");
    assert_eq!(stage(&world), SkillStage::Shadow);
    println!("ADVERSARY owner approval unblocks a policy proposal; canary results alone do not");
}

fn canary_share_and_shadow_routing() {
    let mut world = open();
    seed(&mut world, "can-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "can-propose",
    );
    drill(&mut world, "can-drill");
    let (comparison, review, _) =
        eval_review(&mut world, SkillStage::Shadow, winning_outputs(), "can-shadow");
    SkillLifecycle::enter_shadow(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "can-shadow-go",
        "2026-12-06T20:22:00Z",
    )
    .expect("shadow");
    let state = SkillLifecycle::load(&world.store, PROJECT).unwrap();
    for index in 0..200 {
        let routed = state.route(SKILL, &format!("task-{index}"), true).unwrap();
        assert_eq!(routed.version, BASELINE, "shadow changed routing");
    }
    let (comparison, review, _) =
        eval_review(&mut world, SkillStage::Canary, winning_outputs(), "can-canary");
    let too_wide = SkillLifecycle::enter_canary(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        MAX_CANARY_BASIS_POINTS + 1,
        "can-too-wide",
        "2026-12-06T20:23:00Z",
    );
    assert!(too_wide.is_err(), "canary above 10% must be rejected");
    SkillLifecycle::enter_canary(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        MAX_CANARY_BASIS_POINTS,
        "can-max",
        "2026-12-06T20:24:00Z",
    )
    .expect("10% canary");
    let state = SkillLifecycle::load(&world.store, PROJECT).unwrap();
    let mut hits = 0usize;
    let samples = 20_000usize;
    for index in 0..samples {
        let task = format!("eligible-{index}");
        assert_eq!(
            state.route(SKILL, &task, false).unwrap().version,
            BASELINE,
            "ineligible task left the baseline"
        );
        if state.route(SKILL, &task, true).unwrap().version == CANDIDATE {
            hits += 1;
        }
    }
    let rate = hits as f64 / samples as f64;
    println!("ADVERSARY canary hit rate at 1000bp over {samples} tasks: {hits} ({rate:.4})");
    assert!(
        (0.08..0.12).contains(&rate),
        "canary share drifted from 10%: {rate}"
    );
    assert_eq!(active_version(&world).as_deref(), Some(BASELINE));
}

fn promote_then_rollback_restores_bytes() {
    let mut world = open();
    seed(&mut world, "ok-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "ok-propose",
    );
    let proof = SkillLifecycle::run_rollback_drill(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &world.dir.path().join("ok-drill"),
        "ok-drill",
        "2026-12-06T20:25:00Z",
    )
    .expect("drill");
    assert!(proof.verified);
    assert_eq!(proof.restored_version, BASELINE);
    let drill_store = Store::open(&world.dir.path().join("ok-drill")).expect("drill store");
    let restored = SkillLifecycle::load(&drill_store, PROJECT)
        .unwrap()
        .skill(SKILL)
        .unwrap()
        .active()
        .unwrap()
        .artifact
        .clone();
    assert_eq!(restored, BASELINE_ARTIFACT, "drill did not restore prior bytes");

    for (target, op, share) in [
        (SkillStage::Shadow, "ok-shadow", None),
        (SkillStage::Canary, "ok-canary", Some(250u16)),
        (SkillStage::Active, "ok-active", None),
    ] {
        let (comparison, review, beats) = eval_review(&mut world, target, winning_outputs(), op);
        assert!(beats, "{op} did not beat the repo holdout");
        let persisted = SkillLifecycle::load(&world.store, PROJECT).unwrap();
        let scored = persisted.comparison(&comparison).unwrap();
        assert_eq!(scored.holdout_baseline.passed, 2);
        assert_eq!(scored.holdout_candidate.passed, 3);
        assert_eq!(scored.holdout_candidate.total, 3);
        assert_eq!(scored.golden_candidate.passed, 2);
        assert_eq!(scored.golden_baseline.passed, 2);
        match target {
            SkillStage::Shadow => {
                SkillLifecycle::enter_shadow(
                    &mut world.store, PROJECT, SKILL, CANDIDATE, &comparison, &review, op,
                    "2026-12-06T20:26:00Z",
                )
                .expect("shadow");
            }
            SkillStage::Canary => {
                SkillLifecycle::enter_canary(
                    &mut world.store, PROJECT, SKILL, CANDIDATE, &comparison, &review, share.unwrap(), op,
                    "2026-12-06T20:27:00Z",
                )
                .expect("canary");
            }
            SkillStage::Active => {
                SkillLifecycle::activate(
                    &mut world.store, PROJECT, SKILL, CANDIDATE, &comparison, &review, op,
                    "2026-12-06T20:28:00Z",
                )
                .expect("promote");
            }
            _ => unreachable!(),
        }
    }
    assert_eq!(active_version(&world).as_deref(), Some(CANDIDATE));
    let promoted = SkillLifecycle::load(&world.store, PROJECT)
        .unwrap()
        .skill(SKILL)
        .unwrap()
        .active()
        .unwrap()
        .artifact
        .clone();
    assert_eq!(promoted, CANDIDATE_ARTIFACT);

    world.store.audit_verify().expect("chain before rollback");
    let record = SkillLifecycle::rollback(
        &mut world.store,
        PROJECT,
        SKILL,
        CANDIDATE,
        "reviewer rollback",
        "ok-rollback",
        "2026-12-06T20:29:00Z",
    )
    .expect("rollback");
    let state = SkillLifecycle::load(&world.store, PROJECT).unwrap();
    let skill = state.skill(SKILL).unwrap();
    assert_eq!(record.restored_version, BASELINE);
    assert_eq!(skill.active_version(), Some(BASELINE));
    assert_eq!(skill.active().unwrap().artifact, BASELINE_ARTIFACT);
    assert_eq!(skill.version(CANDIDATE).unwrap().stage, SkillStage::Retired);
    world.store.audit_verify().expect("chain after rollback");
    println!(
        "ADVERSARY rollback restored {} bytes identical to the seeded baseline (hebrew prefix kept)",
        skill.active().unwrap().artifact.len()
    );
}

fn toy_corpus_is_what_the_gate_scores() {
    // The lifecycle does not pin evals/holdout.json inside activate(). It
    // scores the corpus passed to evaluate_candidate and refuses promotion
    // unless that recorded comparison is a strict holdout win. A one-task
    // corpus can therefore win. This records the boundary; it is not a bypass
    // of a comparison that used the repo holdout.
    let toy_golden = r#"{"schema":"knobler-evals-v1","tasks":[{"id":"g","family":"f","prompt":"p","hidden_tests":[{"exact":"ok"}]}]}"#;
    let toy_holdout = r#"{"schema":"knobler-evals-v1","tasks":[{"id":"h","family":"f","prompt":"p","hidden_tests":[{"exact":"win"}]}]}"#;
    let toy = EvalCorpus::from_json(toy_golden, toy_holdout).expect("toy");
    let mut world = open();
    seed(&mut world, "toy-seed");
    propose(
        &mut world,
        vec!["skills/safe-rust/SKILL.md".into()],
        false,
        "toy-propose",
    );
    drill(&mut world, "toy-drill");
    let mut baseline = ReplayAdapter::sim("base", [("g", "ok"), ("h", "lose")]);
    let mut candidate = ReplayAdapter::sim("cand", [("g", "ok"), ("h", "win")]);
    let comparison = SkillLifecycle::evaluate_candidate(
        &mut world.store,
        PROJECT,
        &toy,
        SKILL,
        CANDIDATE,
        &mut baseline,
        &mut candidate,
        "toy-eval",
        "2026-12-06T20:30:00Z",
    )
    .expect("toy eval");
    assert!(comparison.beats_baseline());
    assert_ne!(comparison.corpus_sha256, corpus().digest());
    println!(
        "ADVERSARY note: activate trusts the corpus digest recorded at eval time ({}); it does not re-load evals/holdout.json",
        comparison.corpus_sha256
    );
}

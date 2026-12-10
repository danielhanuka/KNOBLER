//! LRN-02 / T81 acceptance and adversarial integration tests.

use knobler_learn::evals::{
    AdapterAttestation, AdapterKind, BaselineInput, EvalCorpus, EvalError, Identity,
    MAX_CANARY_BASIS_POINTS, OwnerApprovalInput, ProposalInput, ReplayAdapter, ReviewInput,
    SkillLifecycle, SkillStage, SkillVersion,
};
use knobler_store::Store;

const PROJECT: &str = "project-t81";
const SKILL: &str = "safe-rust";
const BASELINE: &str = "v1-baseline";
const CANDIDATE: &str = "v2-candidate";
const BASELINE_ARTIFACT: &str = "# Safe Rust baseline\nPrefer the verified fallback.\n";
const CANDIDATE_ARTIFACT: &str =
    "# Safe Rust candidate\nVerify hidden tests and preserve rollback.\n";

fn open_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(&dir.path().join("store")).expect("open store");
    (dir, store)
}

fn corpus() -> EvalCorpus {
    EvalCorpus::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals"))
        .expect("load checked-in eval corpus")
}

fn author() -> Identity {
    Identity::new("proposal-executor", "sim-author")
}

fn reviewer() -> Identity {
    Identity::new("independent-reviewer", "sim-reviewer")
}

fn baseline_outputs() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "golden-rust-result",
            "Result<T, E>; no unwrap in the parser",
        ),
        (
            "golden-hebrew-copy",
            "logical bytes unchanged; unicode isolates are for display",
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
    outputs[0] = ("golden-rust-result", "use unwrap everywhere");
    outputs
}

fn baseline_adapter() -> ReplayAdapter {
    ReplayAdapter::sim("sim-baseline", baseline_outputs())
}

fn candidate_adapter(outputs: Vec<(&'static str, &'static str)>) -> ReplayAdapter {
    ReplayAdapter::sim("sim-candidate", outputs)
}

fn seed_and_propose(store: &mut Store, sensitive: bool) -> (SkillVersion, SkillVersion) {
    let baseline = SkillLifecycle::seed_baseline(
        store,
        PROJECT,
        BaselineInput {
            skill_id: SKILL.into(),
            version: BASELINE.into(),
            artifact: BASELINE_ARTIFACT.into(),
            owner_id: "owner".into(),
        },
        "seed-baseline",
        "2026-12-06T10:00:00Z",
    )
    .expect("seed baseline");
    let touched_paths = if sensitive {
        vec!["crates/knobler-policy/src/lib.rs".into()]
    } else {
        vec!["skills/safe-rust/SKILL.md".into()]
    };
    let candidate = SkillLifecycle::propose(
        store,
        PROJECT,
        ProposalInput {
            skill_id: SKILL.into(),
            version: CANDIDATE.into(),
            proposal_id: "proposal-safe-rust-2".into(),
            artifact: CANDIDATE_ARTIFACT.into(),
            touched_paths,
            author: author(),
            isolated_worktree: "worktrees/proposal-safe-rust-2".into(),
            base_revision: "bed748cadeaf838036b395539c564c244f703f0e".into(),
            declared_sensitive: false,
        },
        "register-proposal",
        "2026-12-06T10:01:00Z",
    )
    .expect("register proposal");
    (baseline, candidate)
}

fn drill(dir: &tempfile::TempDir, store: &mut Store, label: &str) {
    SkillLifecycle::run_rollback_drill(
        store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &dir.path().join(format!("isolated-drill-{label}")),
        &format!("{label}-drill"),
        "2026-12-06T10:02:00Z",
    )
    .expect("verified rollback drill");
}

fn evaluate_and_review(
    store: &mut Store,
    target: SkillStage,
    outputs: Vec<(&'static str, &'static str)>,
    op: &str,
) -> (String, String) {
    let comparison = SkillLifecycle::evaluate_candidate(
        store,
        PROJECT,
        &corpus(),
        SKILL,
        CANDIDATE,
        &mut baseline_adapter(),
        &mut candidate_adapter(outputs),
        &format!("{op}-eval"),
        "2026-12-06T10:03:00Z",
    )
    .expect("evaluate candidate");
    let review = SkillLifecycle::record_review(
        store,
        PROJECT,
        ReviewInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            comparison_id: comparison.comparison_id.clone(),
            target,
            reviewer: reviewer(),
            passed: true,
            evidence: format!("evidence/T81/{op}-review.json"),
        },
        &format!("{op}-review"),
        "2026-12-06T10:04:00Z",
    )
    .expect("independent review");
    (comparison.comparison_id, review.review_id)
}

fn transition(
    store: &mut Store,
    target: SkillStage,
    outputs: Vec<(&'static str, &'static str)>,
    op: &str,
) {
    let (comparison, review) = evaluate_and_review(store, target, outputs, op);
    match target {
        SkillStage::Shadow => SkillLifecycle::enter_shadow(
            store,
            PROJECT,
            SKILL,
            CANDIDATE,
            &comparison,
            &review,
            op,
            "2026-12-06T10:05:00Z",
        ),
        SkillStage::Canary => SkillLifecycle::enter_canary(
            store,
            PROJECT,
            SKILL,
            CANDIDATE,
            &comparison,
            &review,
            250,
            op,
            "2026-12-06T10:05:00Z",
        ),
        SkillStage::Active => SkillLifecycle::activate(
            store,
            PROJECT,
            SKILL,
            CANDIDATE,
            &comparison,
            &review,
            op,
            "2026-12-06T10:05:00Z",
        ),
        SkillStage::Retired => SkillLifecycle::retire(
            store,
            PROJECT,
            SKILL,
            CANDIDATE,
            &comparison,
            &review,
            op,
            "2026-12-06T10:05:00Z",
        ),
        SkillStage::Draft => panic!("no direct transition to draft"),
    }
    .expect("guarded transition");
}

fn promote_to_canary(dir: &tempfile::TempDir, store: &mut Store, label: &str) {
    drill(dir, store, label);
    transition(
        store,
        SkillStage::Shadow,
        winning_outputs(),
        &format!("{label}-shadow"),
    );
    transition(
        store,
        SkillStage::Canary,
        winning_outputs(),
        &format!("{label}-canary"),
    );
}

#[test]
fn acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact() {
    let (dir, mut store) = open_store();
    let (baseline, candidate) = seed_and_propose(&mut store, false);
    assert_eq!(baseline.stage, SkillStage::Active);
    assert_eq!(candidate.stage, SkillStage::Draft);
    assert_ne!(baseline.artifact_sha256, candidate.artifact_sha256);

    let proof = SkillLifecycle::run_rollback_drill(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &dir.path().join("acceptance-isolated-drill"),
        "acceptance-drill",
        "2026-12-06T11:00:00Z",
    )
    .expect("rollback drill before first promotion");
    assert!(proof.verified);
    assert_eq!(proof.restored_version, BASELINE);
    assert_eq!(proof.restored_sha256, baseline.artifact_sha256);

    // The isolated drill really ran the production rollback command.
    let drill_store = Store::open(&dir.path().join("acceptance-isolated-drill"))
        .expect("open isolated drill store");
    let drill_state = SkillLifecycle::load(&drill_store, PROJECT).expect("load drill state");
    assert_eq!(
        drill_state.skill(SKILL).unwrap().active().unwrap().artifact,
        BASELINE_ARTIFACT
    );
    assert_eq!(drill_state.rollbacks().len(), 1);

    for (target, op) in [
        (SkillStage::Shadow, "acceptance-shadow"),
        (SkillStage::Canary, "acceptance-canary"),
        (SkillStage::Active, "acceptance-active"),
    ] {
        let (comparison, review) = evaluate_and_review(&mut store, target, winning_outputs(), op);
        let persisted = store_state(&store);
        let result = persisted
            .comparison(&comparison)
            .expect("comparison persisted");
        assert!(result.beats_baseline());
        assert_eq!(result.golden_baseline.passed, 2);
        assert_eq!(result.golden_candidate.passed, 2);
        assert_eq!(result.holdout_baseline.passed, 2);
        assert_eq!(result.holdout_candidate.passed, 3);
        assert_eq!(result.holdout_baseline.total, 3);
        assert_eq!(result.holdout_candidate.total, 3);

        match target {
            SkillStage::Shadow => {
                SkillLifecycle::enter_shadow(
                    &mut store,
                    PROJECT,
                    SKILL,
                    CANDIDATE,
                    &comparison,
                    &review,
                    op,
                    "2026-12-06T11:05:00Z",
                )
                .expect("draft to shadow");
                let state = store_state(&store);
                assert_eq!(state.skill(SKILL).unwrap().active_version(), Some(BASELINE));
                assert_eq!(
                    state
                        .skill(SKILL)
                        .unwrap()
                        .version(CANDIDATE)
                        .unwrap()
                        .stage,
                    SkillStage::Shadow
                );
            }
            SkillStage::Canary => {
                SkillLifecycle::enter_canary(
                    &mut store,
                    PROJECT,
                    SKILL,
                    CANDIDATE,
                    &comparison,
                    &review,
                    250,
                    op,
                    "2026-12-06T11:06:00Z",
                )
                .expect("shadow to canary");
                let state = store_state(&store);
                assert_eq!(state.skill(SKILL).unwrap().active_version(), Some(BASELINE));
                assert_eq!(
                    state
                        .skill(SKILL)
                        .unwrap()
                        .version(CANDIDATE)
                        .unwrap()
                        .canary_basis_points,
                    Some(250)
                );
            }
            SkillStage::Active => {
                SkillLifecycle::activate(
                    &mut store,
                    PROJECT,
                    SKILL,
                    CANDIDATE,
                    &comparison,
                    &review,
                    op,
                    "2026-12-06T11:07:00Z",
                )
                .expect("canary to active only after holdout win");
            }
            _ => unreachable!(),
        }
    }

    let promoted = store_state(&store);
    let promoted_skill = promoted.skill(SKILL).unwrap();
    assert_eq!(promoted_skill.active_version(), Some(CANDIDATE));
    assert_eq!(
        promoted_skill
            .version(CANDIDATE)
            .unwrap()
            .previous_active
            .as_deref(),
        Some(BASELINE)
    );
    assert_eq!(
        promoted_skill.version(BASELINE).unwrap().stage,
        SkillStage::Retired
    );
    assert_eq!(
        promoted_skill.active().unwrap().artifact,
        CANDIDATE_ARTIFACT
    );
    assert_eq!(promoted.transitions().len(), 3);
    let final_comparison = promoted
        .comparison(&promoted.transitions().last().unwrap().comparison_id)
        .unwrap();
    println!(
        "ACCEPT promoted={} holdout={}/{} -> {}/{}; golden={}/{} -> {}/{}",
        CANDIDATE,
        final_comparison.holdout_baseline.passed,
        final_comparison.holdout_baseline.total,
        final_comparison.holdout_candidate.passed,
        final_comparison.holdout_candidate.total,
        final_comparison.golden_baseline.passed,
        final_comparison.golden_baseline.total,
        final_comparison.golden_candidate.passed,
        final_comparison.golden_candidate.total,
    );

    store
        .audit_verify()
        .expect("journal hash chain before rollback");
    drop(store);
    let mut store = Store::open(&dir.path().join("store")).expect("reopen after promotion");
    assert_eq!(
        SkillLifecycle::load(&store, PROJECT)
            .unwrap()
            .skill(SKILL)
            .unwrap()
            .active_version(),
        Some(CANDIDATE)
    );

    let rollback = SkillLifecycle::rollback(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        "acceptance rollback drill",
        "acceptance-rollback",
        "2026-12-06T11:08:00Z",
    )
    .expect("one-command rollback");
    let restored = store_state(&store);
    let restored_skill = restored.skill(SKILL).unwrap();
    assert_eq!(rollback.restored_version, BASELINE);
    assert_eq!(rollback.restored_sha256, baseline.artifact_sha256);
    assert_eq!(restored_skill.active_version(), Some(BASELINE));
    assert_eq!(restored_skill.active().unwrap().artifact, BASELINE_ARTIFACT);
    assert_eq!(
        restored_skill.active().unwrap().artifact_sha256,
        baseline.artifact_sha256
    );
    assert_eq!(
        restored_skill.version(CANDIDATE).unwrap().stage,
        SkillStage::Retired
    );
    assert_eq!(restored.rollbacks().len(), 1);
    store
        .audit_verify()
        .expect("journal hash chain after rollback");
    println!(
        "ACCEPT rollback restored={} artifact_sha256={} previous_bytes_identical=true",
        rollback.restored_version, rollback.restored_sha256
    );
}

#[test]
fn holdout_tie_cannot_activate_even_with_passing_review_and_canary_history() {
    let (dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    promote_to_canary(&dir, &mut store, "tie");
    let (comparison, review) = evaluate_and_review(
        &mut store,
        SkillStage::Active,
        baseline_outputs(),
        "tie-active",
    );
    let state = store_state(&store);
    assert!(!state.comparison(&comparison).unwrap().beats_baseline());
    let error = SkillLifecycle::activate(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "tie-activate",
        "2026-12-06T12:00:00Z",
    )
    .expect_err("a holdout tie must not promote");
    assert!(matches!(error, EvalError::InvalidTransition(_)));
    let state = store_state(&store);
    assert_eq!(state.skill(SKILL).unwrap().active_version(), Some(BASELINE));
    assert_eq!(
        state
            .skill(SKILL)
            .unwrap()
            .version(CANDIDATE)
            .unwrap()
            .stage,
        SkillStage::Canary
    );
    assert_eq!(state.transitions().len(), 2);
}

#[test]
fn holdout_win_cannot_hide_a_golden_regression() {
    let (dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    promote_to_canary(&dir, &mut store, "golden-regression");
    let (comparison, review) = evaluate_and_review(
        &mut store,
        SkillStage::Active,
        golden_regression_outputs(),
        "golden-regression-active",
    );
    let state = store_state(&store);
    let comparison = state.comparison(&comparison).unwrap();
    assert!(comparison.holdout_candidate.passed > comparison.holdout_baseline.passed);
    assert!(comparison.golden_candidate.passed < comparison.golden_baseline.passed);
    assert!(!comparison.beats_baseline());
    assert!(
        SkillLifecycle::activate(
            &mut store,
            PROJECT,
            SKILL,
            CANDIDATE,
            &comparison.comparison_id,
            &review,
            "golden-regression-activate",
            "2026-12-06T12:10:00Z",
        )
        .is_err()
    );
    assert_eq!(
        store_state(&store).skill(SKILL).unwrap().active_version(),
        Some(BASELINE)
    );
}

#[test]
fn sensitive_proposal_requires_explicit_owner_approval_not_canary_results() {
    let (dir, mut store) = open_store();
    let (_, candidate) = seed_and_propose(&mut store, true);
    assert!(candidate.sensitive);
    drill(&dir, &mut store, "sensitive");
    let (comparison, review) = evaluate_and_review(
        &mut store,
        SkillStage::Shadow,
        winning_outputs(),
        "sensitive-shadow",
    );
    let error = SkillLifecycle::enter_shadow(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "sensitive-shadow-without-owner",
        "2026-12-06T13:00:00Z",
    )
    .expect_err("guarded code cannot advance on eval results alone");
    assert!(matches!(error, EvalError::OwnerApprovalRequired(_)));
    assert_eq!(
        store_state(&store)
            .skill(SKILL)
            .unwrap()
            .version(CANDIDATE)
            .unwrap()
            .stage,
        SkillStage::Draft
    );

    SkillLifecycle::approve_sensitive(
        &mut store,
        PROJECT,
        OwnerApprovalInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            proposal_id: "proposal-safe-rust-2".into(),
            owner_id: "owner".into(),
            decision_reference: "compound.owner_decision/owner-approval-1".into(),
        },
        "sensitive-owner-approval",
        "2026-12-06T13:01:00Z",
    )
    .expect("explicit owner approval");
    SkillLifecycle::enter_shadow(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "sensitive-shadow-approved",
        "2026-12-06T13:02:00Z",
    )
    .expect("same evidence advances only after owner approval");
}

#[test]
fn review_must_be_independent_and_comparison_cannot_be_replayed() {
    let (dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    drill(&dir, &mut store, "review");
    let comparison = SkillLifecycle::evaluate_candidate(
        &mut store,
        PROJECT,
        &corpus(),
        SKILL,
        CANDIDATE,
        &mut baseline_adapter(),
        &mut candidate_adapter(winning_outputs()),
        "review-eval",
        "2026-12-06T14:00:00Z",
    )
    .expect("comparison");

    for (index, identity) in [
        Identity::new("proposal-executor", "different-provider"),
        Identity::new("different-executor", "sim-author"),
    ]
    .into_iter()
    .enumerate()
    {
        let error = SkillLifecycle::record_review(
            &mut store,
            PROJECT,
            ReviewInput {
                skill_id: SKILL.into(),
                candidate_version: CANDIDATE.into(),
                comparison_id: comparison.comparison_id.clone(),
                target: SkillStage::Shadow,
                reviewer: identity,
                passed: true,
                evidence: "evidence/T81/not-independent.json".into(),
            },
            &format!("not-independent-{index}"),
            "2026-12-06T14:01:00Z",
        )
        .expect_err("same executor or provider is not independent");
        assert!(matches!(error, EvalError::IndependentReviewRequired(_)));
    }

    let review = SkillLifecycle::record_review(
        &mut store,
        PROJECT,
        ReviewInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            comparison_id: comparison.comparison_id.clone(),
            target: SkillStage::Shadow,
            reviewer: reviewer(),
            passed: true,
            evidence: "evidence/T81/independent.json".into(),
        },
        "independent-shadow-review",
        "2026-12-06T14:02:00Z",
    )
    .expect("independent review");
    SkillLifecycle::enter_shadow(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison.comparison_id,
        &review.review_id,
        "independent-shadow",
        "2026-12-06T14:03:00Z",
    )
    .expect("first use succeeds");

    let replay_review = SkillLifecycle::record_review(
        &mut store,
        PROJECT,
        ReviewInput {
            skill_id: SKILL.into(),
            candidate_version: CANDIDATE.into(),
            comparison_id: comparison.comparison_id.clone(),
            target: SkillStage::Canary,
            reviewer: reviewer(),
            passed: true,
            evidence: "evidence/T81/replay.json".into(),
        },
        "replay-review",
        "2026-12-06T14:04:00Z",
    )
    .expect("record review of stale comparison");
    let error = SkillLifecycle::enter_canary(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison.comparison_id,
        &replay_review.review_id,
        250,
        "replay-canary",
        "2026-12-06T14:05:00Z",
    )
    .expect_err("old comparison cannot authorize another transition");
    assert!(matches!(error, EvalError::InvalidTransition(_)));
    assert_eq!(
        store_state(&store)
            .skill(SKILL)
            .unwrap()
            .version(CANDIDATE)
            .unwrap()
            .stage,
        SkillStage::Shadow
    );
}

#[test]
fn rollback_drill_is_mandatory_and_never_reuses_a_nonempty_store() {
    let (dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    let (comparison, review) = evaluate_and_review(
        &mut store,
        SkillStage::Shadow,
        winning_outputs(),
        "missing-drill-shadow",
    );
    let error = SkillLifecycle::enter_shadow(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "missing-drill-transition",
        "2026-12-06T15:00:00Z",
    )
    .expect_err("no promotion before a verified rollback drill");
    assert!(matches!(error, EvalError::RollbackDrillRequired(_)));

    let occupied = dir.path().join("occupied-drill");
    std::fs::create_dir(&occupied).unwrap();
    std::fs::write(occupied.join("keep.txt"), "owner data").unwrap();
    assert!(
        SkillLifecycle::run_rollback_drill(
            &mut store,
            PROJECT,
            SKILL,
            CANDIDATE,
            &occupied,
            "occupied-drill",
            "2026-12-06T15:01:00Z",
        )
        .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(occupied.join("keep.txt")).unwrap(),
        "owner data"
    );
}

#[test]
fn proposal_requires_changed_artifact_and_proposal_specific_isolation() {
    let (_dir, mut store) = open_store();
    SkillLifecycle::seed_baseline(
        &mut store,
        PROJECT,
        BaselineInput {
            skill_id: SKILL.into(),
            version: BASELINE.into(),
            artifact: BASELINE_ARTIFACT.into(),
            owner_id: "owner".into(),
        },
        "isolation-seed",
        "2026-12-06T15:30:00Z",
    )
    .expect("seed");
    let valid = ProposalInput {
        skill_id: SKILL.into(),
        version: CANDIDATE.into(),
        proposal_id: "proposal-safe-rust-2".into(),
        artifact: CANDIDATE_ARTIFACT.into(),
        touched_paths: vec!["skills/safe-rust/SKILL.md".into()],
        author: author(),
        isolated_worktree: "worktrees/proposal-safe-rust-2".into(),
        base_revision: "bed748cadeaf838036b395539c564c244f703f0e".into(),
        declared_sensitive: true,
    };

    let mut bad_worktree = valid.clone();
    bad_worktree.isolated_worktree = "worktrees/main".into();
    assert!(
        SkillLifecycle::propose(
            &mut store,
            PROJECT,
            bad_worktree,
            "bad-worktree",
            "2026-12-06T15:31:00Z",
        )
        .is_err()
    );
    let mut bad_revision = valid.clone();
    bad_revision.base_revision = "main".into();
    assert!(
        SkillLifecycle::propose(
            &mut store,
            PROJECT,
            bad_revision,
            "bad-revision",
            "2026-12-06T15:32:00Z",
        )
        .is_err()
    );
    let mut unchanged = valid.clone();
    unchanged.artifact = BASELINE_ARTIFACT.into();
    assert!(
        SkillLifecycle::propose(
            &mut store,
            PROJECT,
            unchanged,
            "unchanged-artifact",
            "2026-12-06T15:33:00Z",
        )
        .is_err()
    );

    let candidate = SkillLifecycle::propose(
        &mut store,
        PROJECT,
        valid,
        "valid-isolated-proposal",
        "2026-12-06T15:34:00Z",
    )
    .expect("valid isolated proposal");
    assert!(
        candidate.sensitive,
        "T80's conservative sensitive hint is retained"
    );
}

#[test]
fn metered_unknown_and_nonzero_cost_adapters_are_rejected_before_any_call() {
    let (_dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    for (index, (kind, cost)) in [
        (AdapterKind::Metered, 0),
        (AdapterKind::Unknown, 0),
        (AdapterKind::ZeroCostEligible, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let attestation = AdapterAttestation {
            name: format!("forbidden-{index}"),
            kind,
            max_cost_usd_micros: cost,
        };
        let mut forbidden = ReplayAdapter::new(attestation, baseline_outputs());
        let mut candidate = candidate_adapter(winning_outputs());
        let error = SkillLifecycle::evaluate_candidate(
            &mut store,
            PROJECT,
            &corpus(),
            SKILL,
            CANDIDATE,
            &mut forbidden,
            &mut candidate,
            &format!("forbidden-cost-{index}"),
            "2026-12-06T16:00:00Z",
        )
        .expect_err("nonzero or unknown billing must fail closed");
        assert!(matches!(error, EvalError::Adapter(_)));
        assert_eq!(forbidden.calls(), 0, "forbidden adapter was invoked");
        assert_eq!(candidate.calls(), 0, "candidate ran before all cost checks");
    }
    assert_eq!(store_state(&store).comparisons().count(), 0);
}

#[test]
fn canary_is_bounded_and_shadow_never_changes_routing() {
    let (dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    drill(&dir, &mut store, "routing");
    transition(
        &mut store,
        SkillStage::Shadow,
        winning_outputs(),
        "routing-shadow",
    );
    let state = store_state(&store);
    for index in 0..100 {
        assert_eq!(
            state
                .route(SKILL, &format!("task-{index}"), true)
                .unwrap()
                .version,
            BASELINE
        );
    }

    let (comparison, review) = evaluate_and_review(
        &mut store,
        SkillStage::Canary,
        winning_outputs(),
        "routing-canary",
    );
    for (index, share) in [0, MAX_CANARY_BASIS_POINTS + 1].into_iter().enumerate() {
        assert!(
            SkillLifecycle::enter_canary(
                &mut store,
                PROJECT,
                SKILL,
                CANDIDATE,
                &comparison,
                &review,
                share,
                &format!("invalid-share-{index}"),
                "2026-12-06T17:00:00Z",
            )
            .is_err()
        );
    }
    SkillLifecycle::enter_canary(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        MAX_CANARY_BASIS_POINTS,
        "valid-max-canary",
        "2026-12-06T17:01:00Z",
    )
    .expect("ten percent maximum");
    let state = store_state(&store);
    let mut candidate_tasks = 0;
    for index in 0..20_000 {
        let task = format!("eligible-{index}");
        assert_eq!(state.route(SKILL, &task, false).unwrap().version, BASELINE);
        if state.route(SKILL, &task, true).unwrap().version == CANDIDATE {
            candidate_tasks += 1;
        }
    }
    assert!(candidate_tasks > 0 && candidate_tasks < 20_000);
}

#[test]
fn active_can_retire_after_fresh_review_and_rollback_still_restores_baseline() {
    let (dir, mut store) = open_store();
    seed_and_propose(&mut store, false);
    promote_to_canary(&dir, &mut store, "retire");
    transition(
        &mut store,
        SkillStage::Active,
        winning_outputs(),
        "retire-active",
    );
    let (comparison, review) = evaluate_and_review(
        &mut store,
        SkillStage::Retired,
        winning_outputs(),
        "retire-current",
    );
    SkillLifecycle::retire(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        &comparison,
        &review,
        "retire-current-transition",
        "2026-12-06T18:00:00Z",
    )
    .expect("active to retired");
    let state = store_state(&store);
    assert_eq!(state.skill(SKILL).unwrap().active_version(), None);
    assert_eq!(
        state
            .skill(SKILL)
            .unwrap()
            .version(CANDIDATE)
            .unwrap()
            .stage,
        SkillStage::Retired
    );
    SkillLifecycle::rollback(
        &mut store,
        PROJECT,
        SKILL,
        CANDIDATE,
        "restore after retirement",
        "retire-rollback",
        "2026-12-06T18:01:00Z",
    )
    .expect("rollback after retirement");
    assert_eq!(
        store_state(&store)
            .skill(SKILL)
            .unwrap()
            .active()
            .unwrap()
            .artifact,
        BASELINE_ARTIFACT
    );
}

#[test]
fn corpus_exposes_only_golden_prompts_and_rejects_split_leaks() {
    let corpus = corpus();
    let golden = corpus.golden_tasks();
    assert_eq!(golden.len(), 2);
    assert_eq!(corpus.holdout_len(), 3);
    for task in golden {
        let debug = format!("{task:?}");
        assert!(!debug.contains("hidden_tests"));
        assert!(!debug.contains("previous artifact restored"));
    }
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../evals/golden.json"),
    )
    .unwrap();
    assert!(EvalCorpus::from_json(&source, &source).is_err());
}

fn store_state(store: &Store) -> knobler_learn::evals::LifecycleState {
    SkillLifecycle::load(store, PROJECT).expect("load lifecycle state")
}

//! LRN-01 / T80 acceptance and integration tests for the compounding loop.

use std::io;

use knobler_gates::{Auditor, Check, Config, Identity, Metric, PerformanceProbe, Phase, Run, Verdict};
use knobler_learn::compound::{
    CompoundError, CompoundingLoop, EvidenceKind, EvidenceLink, GateEvidenceBatchInput,
    GateFailureInput, LRI, NormalizedSignature, OwnerRejectionInput, PDI, ProposalAction,
    ProposalKind, ProposalStatus, RejectionKind, contains_bidi_control,
};
use knobler_store::Store;

const PROJECT: &str = "proj-knobler";
const HARNESS_DIGEST: &str = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
const CONTEXT_DIGEST: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";

fn open_temp_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(dir.path()).expect("open store");
    (dir, store)
}

fn link(kind: EvidenceKind, reference: &str, digest: &str, summary: &str) -> EvidenceLink {
    EvidenceLink {
        kind,
        reference: reference.into(),
        digest: Some(digest.into()),
        summary: summary.into(),
    }
}

struct UnusedPerf;
impl PerformanceProbe for UnusedPerf {
    fn samples(&mut self, _: Metric, _: Phase) -> io::Result<[u64; 3]> {
        Ok([1, 1, 1])
    }
}

struct UnusedAuditor;
impl Auditor for UnusedAuditor {
    fn identity(&self) -> Identity<'_> {
        Identity {
            executor: "auditor-sim",
            provider: "sim-b",
        }
    }

    fn review(&mut self, _: &Config<'_>) -> io::Result<Verdict> {
        Ok(Verdict::Pass)
    }
}

fn failing_check() -> Check {
    Check {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), "exit 7".into()],
    }
}

fn passing_check() -> Check {
    Check {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), "exit 0".into()],
    }
}

#[test]
fn seeded_repeated_failure_and_seeded_repeated_rejection_each_yield_one_proposal_with_linked_evidence()
{
    let (dir, mut store) = open_temp_store();

    // 1. Seeded repeated gate failure (different files/line numbers, same normalized signature).
    let fail_1 = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-gate-fail-1".into(),
            recorded_at: "2026-12-06T01:00:00Z".into(),
            task_family: "rust-unit".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "build".into(),
            detail: "error[E0451]: field `done` of struct `Run` is private at crates/knobler-gates/src/lib.rs:27:5".into(),
            error_class: None,
            file_kind_or_path: Some("crates/knobler-gates/src/lib.rs".into()),
            step_type: "implement".into(),
            evidence_links: vec![link(
                EvidenceKind::GateLog,
                "evidence/run-1/build.log",
                "sha256:aaaa0001",
                "build gate failed with E0451 on run-1",
            )],
        },
    )
    .expect("first gate failure");

    assert_eq!(fail_1.occurrence_count, 1);
    assert_eq!(fail_1.proposal_action, ProposalAction::None);
    assert!(fail_1.proposal.is_none());

    let fail_2 = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-gate-fail-2".into(),
            recorded_at: "2026-12-06T01:05:00Z".into(),
            task_family: "rust-unit".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "build".into(),
            detail: "error[E0451]: field `secret` of struct `Vault` is private at crates/knobler-policy/src/vault.rs:94:12".into(),
            error_class: None,
            file_kind_or_path: Some("crates/knobler-policy/src/vault.rs".into()),
            step_type: "implement".into(),
            evidence_links: vec![link(
                EvidenceKind::GateLog,
                "evidence/run-2/build.log",
                "sha256:aaaa0002",
                "build gate failed with E0451 on run-2",
            )],
        },
    )
    .expect("second gate failure");

    assert_eq!(fail_1.record.signature, fail_2.record.signature);
    assert_eq!(fail_2.occurrence_count, 2);
    assert_eq!(fail_2.proposal_action, ProposalAction::Drafted);
    let fail_proposal = fail_2.proposal.expect("proposal drafted on 2nd failure");
    assert_eq!(fail_proposal.kind, ProposalKind::Test);
    assert_eq!(fail_proposal.status, ProposalStatus::PendingReview);
    assert_eq!(fail_proposal.occurrence_count, 2);
    assert_eq!(fail_proposal.source_record_ids.len(), 2);
    assert_eq!(fail_proposal.source_journal_seqs.len(), 2);
    assert_eq!(fail_proposal.evidence.len(), 2);
    assert!(fail_proposal.draft.target_path.starts_with("tests/compound_"));
    assert!(fail_proposal.draft.target_path.ends_with(".rs"));

    // 2. Seeded repeated owner rejection (hunk rejected with Hebrew comment; niqqud & line numbers differ).
    let rej_1 = CompoundingLoop::record_owner_rejection(
        &mut store,
        OwnerRejectionInput {
            project_id: PROJECT.into(),
            op_id: "op-owner-rej-1".into(),
            recorded_at: "2026-12-06T01:10:00Z".into(),
            task_family: "rust-diff".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            rejection: RejectionKind::HunkRejected {
                file_path: "crates/knobler-learn/src/lib.rs".into(),
                hunk_ref: "@@ -10,4 +10,8 @@".into(),
                step_id: Some("step-1".into()),
            },
            comment: "אֵין להשתמש ב-unwrap בקוד ייצור (שורה 14)".into(),
            error_class: None,
            file_kind_or_path: None,
            step_type: "diff_review".into(),
            evidence_links: vec![link(
                EvidenceKind::DiffHunk,
                "diff/run-1/lib.rs#L10-L18",
                "sha256:bbbb0001",
                "owner rejected hunk using unwrap in production code",
            )],
        },
    )
    .expect("first owner rejection");

    assert_eq!(rej_1.occurrence_count, 1);
    assert_eq!(rej_1.proposal_action, ProposalAction::None);
    assert!(rej_1.proposal.is_none());

    let rej_2 = CompoundingLoop::record_owner_rejection(
        &mut store,
        OwnerRejectionInput {
            project_id: PROJECT.into(),
            op_id: "op-owner-rej-2".into(),
            recorded_at: "2026-12-06T01:15:00Z".into(),
            task_family: "rust-diff".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            rejection: RejectionKind::HunkRejected {
                file_path: "crates/knobler-learn/src/compound/store.rs".into(),
                hunk_ref: "@@ -80,3 +80,7 @@".into(),
                step_id: Some("step-2".into()),
            },
            comment: "אין להשתמש ב-unwrap בקוד ייצור (שורה 88)".into(),
            error_class: None,
            file_kind_or_path: None,
            step_type: "diff_review".into(),
            evidence_links: vec![link(
                EvidenceKind::DiffHunk,
                "diff/run-2/store.rs#L80-L87",
                "sha256:bbbb0002",
                "owner rejected second hunk using unwrap in production code",
            )],
        },
    )
    .expect("second owner rejection");

    assert_eq!(rej_1.record.signature, rej_2.record.signature);
    assert_ne!(fail_2.record.signature, rej_2.record.signature);
    assert_eq!(rej_2.occurrence_count, 2);
    assert_eq!(rej_2.proposal_action, ProposalAction::Drafted);
    let rej_proposal = rej_2.proposal.expect("proposal drafted on 2nd rejection");
    assert_eq!(rej_proposal.kind, ProposalKind::Skill);
    assert_eq!(rej_proposal.status, ProposalStatus::PendingReview);
    assert_eq!(rej_proposal.occurrence_count, 2);
    assert_eq!(rej_proposal.source_record_ids.len(), 2);
    assert_eq!(rej_proposal.evidence.len(), 2);
    assert!(rej_proposal.draft.target_path.starts_with("skills/compound-"));
    assert!(rej_proposal.draft.target_path.ends_with("/SKILL.md"));

    // Verify durable journal replay and hash-chain integrity after reopening Store.
    store.audit_verify().expect("journal hash chain valid");
    drop(store);

    let reopened = Store::open(dir.path()).expect("reopen store");
    let state = CompoundingLoop::load_project_state(&reopened, PROJECT).expect("load state");
    assert_eq!(state.records().len(), 4);
    assert_eq!(state.proposals().len(), 2);
    assert_eq!(state.pending_proposals().len(), 2);
    assert_eq!(
        state
            .proposal(&fail_proposal.proposal_id)
            .expect("fail proposal present"),
        &fail_proposal
    );
    assert_eq!(
        state
            .proposal(&rej_proposal.proposal_id)
            .expect("rej proposal present"),
        &rej_proposal
    );
}

#[test]
fn repeated_plan_revision_request_drafts_policy_rule_with_guard_flag() {
    let (_dir, mut store) = open_temp_store();

    let first = CompoundingLoop::record_owner_rejection(
        &mut store,
        OwnerRejectionInput {
            project_id: PROJECT.into(),
            op_id: "op-plan-rev-1".into(),
            recorded_at: "2026-12-06T02:00:00Z".into(),
            task_family: "planning".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            rejection: RejectionKind::PlanRevisionAsked {
                plan_id: "plan-101".into(),
                plan_revision: 1,
            },
            comment: "מדיניות היקף: יש לציין גבולות כתיבה מפורשים לפני הרצה".into(),
            error_class: None,
            file_kind_or_path: None,
            step_type: "plan".into(),
            evidence_links: vec![link(
                EvidenceKind::PlanRevision,
                "plans/plan-101#rev-1",
                "sha256:cccc0001",
                "owner requested plan revision for missing write boundary",
            )],
        },
    )
    .expect("first plan revision");
    assert!(first.proposal.is_none());

    let second = CompoundingLoop::record_owner_rejection(
        &mut store,
        OwnerRejectionInput {
            project_id: PROJECT.into(),
            op_id: "op-plan-rev-2".into(),
            recorded_at: "2026-12-06T02:05:00Z".into(),
            task_family: "planning".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            rejection: RejectionKind::PlanRevisionAsked {
                plan_id: "plan-202".into(),
                plan_revision: 3,
            },
            comment: "מדיניות היקף: יש לציין גבולות כתיבה מפורשים לפני הרצה".into(),
            error_class: None,
            file_kind_or_path: None,
            step_type: "plan".into(),
            evidence_links: vec![link(
                EvidenceKind::PlanRevision,
                "plans/plan-202#rev-3",
                "sha256:cccc0002",
                "owner requested second plan revision for missing write boundary",
            )],
        },
    )
    .expect("second plan revision");

    let proposal = second.proposal.expect("policy rule proposal");
    assert_eq!(proposal.kind, ProposalKind::PolicyRule);
    assert!(proposal.draft.touches_sensitive_guard);
    assert!(proposal.draft.target_path.starts_with("policies/compound-"));
    assert!(proposal.draft.target_path.ends_with(".yaml"));
    assert!(proposal.draft.artifact_content.contains("requires_owner_approval: true"));
    assert_eq!(proposal.evidence.len(), 2);
}

#[test]
fn real_knobler_gates_failure_logs_feed_compounding_loop() {
    let (dir, mut store) = open_temp_store();
    let base_sha = "0000000000000000000000000000000000000000";

    for attempt in 1..=2 {
        let evidence_path = dir.path().join(format!("gate-attempt-{attempt}.log"));
        let config = Config {
            checkout: dir.path(),
            base: base_sha,
            allowed_paths: &[],
            evidence: &evidence_path,
            test: failing_check(),
            build: passing_check(),
            lint: passing_check(),
            implementer: Identity {
                executor: "impl-sim",
                provider: "sim-a",
            },
            require_distinct_provider: true,
        };
        let mut run = Run::default();
        let err = run.verify(&config, &mut UnusedPerf, &mut UnusedAuditor);
        assert!(err.is_err());
        assert!(!run.is_done());

        let outcomes = CompoundingLoop::record_gate_evidence_file(
            &mut store,
            GateEvidenceBatchInput {
                project_id: PROJECT,
                op_id_prefix: &format!("gate-file-{attempt}"),
                recorded_at: &format!("2026-12-06T03:0{attempt}:00Z"),
                task_family: "gate-suite",
                provider: "sim-a",
                harness_digest: HARNESS_DIGEST,
                context_pack_digest: CONTEXT_DIGEST,
                file_kind_or_path: Some("crates/knobler-learn/src/lib.rs"),
                step_type: "verify",
                evidence_path: &evidence_path,
                extra_evidence_links: Vec::new(),
            },
        )
        .expect("record gate evidence file");

        assert_eq!(outcomes.len(), 1);
        if attempt == 1 {
            assert_eq!(outcomes[0].proposal_action, ProposalAction::None);
            assert!(outcomes[0].proposal.is_none());
        } else {
            assert_eq!(outcomes[0].proposal_action, ProposalAction::Drafted);
            let proposal = outcomes[0].proposal.as_ref().expect("drafted proposal");
            assert_eq!(proposal.kind, ProposalKind::Test);
            assert_eq!(proposal.evidence.len(), 2);
            for item in &proposal.evidence {
                assert_eq!(item.kind, EvidenceKind::GateLog);
                assert!(
                    item.digest
                        .as_deref()
                        .is_some_and(|digest| digest.starts_with("sha256:"))
                );
            }
        }
    }

    store.audit_verify().expect("journal valid");
}

#[test]
fn third_occurrence_updates_pending_proposal_without_duplicating() {
    let (_dir, mut store) = open_temp_store();

    for index in 1..=3 {
        let outcome = CompoundingLoop::record_gate_failure(
            &mut store,
            GateFailureInput {
                project_id: PROJECT.into(),
                op_id: format!("op-dup-{index}"),
                recorded_at: format!("2026-12-06T04:0{index}:00Z"),
                task_family: "rust-scope".into(),
                provider: "sim".into(),
                harness_digest: HARNESS_DIGEST.into(),
                context_pack_digest: CONTEXT_DIGEST.into(),
                gate: "diff-scope".into(),
                detail: "change outside allowed paths".into(),
                error_class: None,
                file_kind_or_path: Some("crates/knobler-learn/src/lib.rs".into()),
                step_type: "verify".into(),
                evidence_links: vec![link(
                    EvidenceKind::GateLog,
                    &format!("evidence/scope-{index}.log"),
                    &format!("sha256:dddd000{index}"),
                    &format!("scope escape attempt {index}"),
                )],
            },
        )
        .expect("record scope failure");

        match index {
            1 => assert_eq!(outcome.proposal_action, ProposalAction::None),
            2 => {
                assert_eq!(outcome.proposal_action, ProposalAction::Drafted);
                let proposal = outcome.proposal.expect("drafted");
                assert_eq!(proposal.kind, ProposalKind::PolicyRule);
                assert!(proposal.draft.touches_sensitive_guard);
                assert_eq!(proposal.rev, 1);
            }
            3 => {
                assert_eq!(outcome.proposal_action, ProposalAction::UpdatedPending);
                let proposal = outcome.proposal.expect("updated pending");
                assert_eq!(proposal.rev, 2);
                assert_eq!(proposal.occurrence_count, 3);
                assert_eq!(proposal.evidence.len(), 3);
            }
            _ => unreachable!(),
        }
    }

    let state = CompoundingLoop::load_project_state(&store, PROJECT).expect("state");
    assert_eq!(state.proposals().len(), 1);
    assert_eq!(state.proposals()[0].occurrence_count, 3);
}

#[test]
fn declined_signature_stays_suppressed_until_new_evidence_appears() {
    let (_dir, mut store) = open_temp_store();
    let ev1 = link(
        EvidenceKind::GateLog,
        "evidence/lint-1.log",
        "sha256:eeee0001",
        "lint failed on run 1",
    );
    let ev2 = link(
        EvidenceKind::GateLog,
        "evidence/lint-2.log",
        "sha256:eeee0002",
        "lint failed on run 2",
    );
    let ev3_new = link(
        EvidenceKind::GateLog,
        "evidence/lint-3.log",
        "sha256:eeee0003",
        "lint failed on run 3 with fresh evidence",
    );

    CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-dec-1".into(),
            recorded_at: "2026-12-06T05:00:00Z".into(),
            task_family: "rust-lint".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "lint".into(),
            detail: "exit status: 1".into(),
            error_class: None,
            file_kind_or_path: Some("rs".into()),
            step_type: "lint".into(),
            evidence_links: vec![ev1.clone()],
        },
    )
    .expect("occ 1");

    let second = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-dec-2".into(),
            recorded_at: "2026-12-06T05:01:00Z".into(),
            task_family: "rust-lint".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "lint".into(),
            detail: "exit status: 1".into(),
            error_class: None,
            file_kind_or_path: Some("rs".into()),
            step_type: "lint".into(),
            evidence_links: vec![ev2],
        },
    )
    .expect("occ 2");
    let first_prop = second.proposal.expect("first proposal");

    let declined = CompoundingLoop::decline_proposal(
        &mut store,
        PROJECT,
        &first_prop.proposal_id,
        "op-owner-decline-1",
        "2026-12-06T05:02:00Z",
        Some("לא רלוונטי כרגע"),
    )
    .expect("decline proposal");
    assert_eq!(declined.status, ProposalStatus::Declined);

    // Same evidence as before -> suppressed.
    let suppressed = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-dec-3-same-ev".into(),
            recorded_at: "2026-12-06T05:03:00Z".into(),
            task_family: "rust-lint".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "lint".into(),
            detail: "exit status: 1".into(),
            error_class: None,
            file_kind_or_path: Some("rs".into()),
            step_type: "lint".into(),
            evidence_links: vec![ev1],
        },
    )
    .expect("occ 3 suppressed");
    assert_eq!(
        suppressed.proposal_action,
        ProposalAction::SuppressedDeclined
    );
    assert!(suppressed.proposal.is_none());

    // Genuinely new evidence -> drafts generation 2 proposal.
    let reproposed = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-dec-4-new-ev".into(),
            recorded_at: "2026-12-06T05:04:00Z".into(),
            task_family: "rust-lint".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "lint".into(),
            detail: "exit status: 1".into(),
            error_class: None,
            file_kind_or_path: Some("rs".into()),
            step_type: "lint".into(),
            evidence_links: vec![ev3_new],
        },
    )
    .expect("occ 4 new evidence");
    assert_eq!(reproposed.proposal_action, ProposalAction::Drafted);
    let second_prop = reproposed.proposal.expect("reproposed");
    assert_eq!(second_prop.generation, 2);
    assert_ne!(second_prop.proposal_id, first_prop.proposal_id);
    assert_eq!(second_prop.status, ProposalStatus::PendingReview);
}

#[test]
fn approve_edit_idempotency_and_invalid_transitions() {
    let (_dir, mut store) = open_temp_store();

    let input_1 = GateFailureInput {
        project_id: PROJECT.into(),
        op_id: "op-idem-1".into(),
        recorded_at: "2026-12-06T06:00:00Z".into(),
        task_family: "rust-test".into(),
        provider: "sim".into(),
        harness_digest: HARNESS_DIGEST.into(),
        context_pack_digest: CONTEXT_DIGEST.into(),
        gate: "test".into(),
        detail: "exit status: 101".into(),
        error_class: None,
        file_kind_or_path: Some("rs".into()),
        step_type: "test".into(),
        evidence_links: vec![link(
            EvidenceKind::GateLog,
            "evidence/t-1.log",
            "sha256:ffff0001",
            "test failed 1",
        )],
    };

    let first = CompoundingLoop::record_gate_failure(&mut store, input_1.clone()).expect("first");
    assert_eq!(first.occurrence_count, 1);

    // Replaying exact same op_id must NOT trigger a second occurrence or proposal.
    let replay = CompoundingLoop::record_gate_failure(&mut store, input_1).expect("replay");
    assert_eq!(replay.proposal_action, ProposalAction::IdempotentReplay);
    assert_eq!(replay.occurrence_count, 1);
    assert!(replay.proposal.is_none());

    // Distinct second occurrence drafts proposal.
    let second = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-idem-2".into(),
            recorded_at: "2026-12-06T06:01:00Z".into(),
            task_family: "rust-test".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "test".into(),
            detail: "exit status: 101".into(),
            error_class: None,
            file_kind_or_path: Some("rs".into()),
            step_type: "test".into(),
            evidence_links: vec![link(
                EvidenceKind::GateLog,
                "evidence/t-2.log",
                "sha256:ffff0002",
                "test failed 2",
            )],
        },
    )
    .expect("second");
    let proposal = second.proposal.expect("proposal");

    let edited = CompoundingLoop::edit_and_approve_proposal(
        &mut store,
        PROJECT,
        &proposal.proposal_id,
        "op-edit-1",
        "2026-12-06T06:02:00Z",
        "#[test]\nfn regression_verified() {}\n",
        Some("הותאם לפיקסצ'ר המקומי"),
    )
    .expect("edit and approve");
    assert_eq!(edited.status, ProposalStatus::EditedAndApproved);
    assert_eq!(
        edited.draft.artifact_content,
        "#[test]\nfn regression_verified() {}\n"
    );

    // Idempotent replay of the exact same decision op_id succeeds.
    let decision_replay = CompoundingLoop::edit_and_approve_proposal(
        &mut store,
        PROJECT,
        &proposal.proposal_id,
        "op-edit-1",
        "2026-12-06T06:02:00Z",
        "#[test]\nfn regression_verified() {}\n",
        Some("הותאם לפיקסצ'ר המקומי"),
    )
    .expect("decision replay");
    assert_eq!(decision_replay, edited);

    // Second decision with a new op_id fails closed.
    let err = CompoundingLoop::approve_proposal(
        &mut store,
        PROJECT,
        &proposal.proposal_id,
        "op-approve-late",
        "2026-12-06T06:03:00Z",
        None,
    )
    .expect_err("cannot decide already approved proposal");
    assert!(matches!(err, CompoundError::InvalidTransition(_)));
}

#[test]
fn hebrew_summary_isolates_values_and_raw_bytes_stay_clean() {
    let (_dir, mut store) = open_temp_store();

    for index in 1..=2 {
        let outcome = CompoundingLoop::record_gate_failure(
            &mut store,
            GateFailureInput {
                project_id: PROJECT.into(),
                op_id: format!("op-heb-{index}"),
                recorded_at: format!("2026-12-06T07:0{index}:00Z"),
                task_family: "hebrew-ui".into(),
                provider: "sim".into(),
                harness_digest: HARNESS_DIGEST.into(),
                context_pack_digest: CONTEXT_DIGEST.into(),
                gate: "test".into(),
                detail: "exit status: 1".into(),
                error_class: Some("bidi_copy_roundtrip".into()),
                file_kind_or_path: Some("web/surface/src/diff.ts".into()),
                step_type: "verify".into(),
                evidence_links: vec![link(
                    EvidenceKind::GateLog,
                    &format!("evidence/hebrew-{index}.log"),
                    &format!("sha256:9999000{index}"),
                    &format!("hebrew fixture failure {index}"),
                )],
            },
        )
        .expect("record hebrew failure");

        if index == 2 {
            let proposal = outcome.proposal.expect("proposal");
            let review = &proposal.hebrew_review;

            // Display strings are Hebrew and isolate every inserted technical span with balanced LRI/PDI.
            for text in [
                &review.title,
                &review.what_failed,
                &review.what_is_proposed,
                &review.how_it_was_checked,
            ] {
                assert!(text.chars().any(|ch| ('\u{05d0}'..='\u{05ea}').contains(&ch)));
                let lri_count = text.chars().filter(|&ch| ch == LRI).count();
                let pdi_count = text.chars().filter(|&ch| ch == PDI).count();
                assert!(lri_count > 0);
                assert_eq!(lri_count, pdi_count);
            }

            // Raw paths, identifiers, signatures, evidence, and drafted artifacts contain zero BiDi controls.
            assert!(!contains_bidi_control(&proposal.draft.target_path));
            assert!(!contains_bidi_control(&proposal.draft.isolated_worktree_hint));
            assert!(!contains_bidi_control(&proposal.draft.artifact_content));
            assert!(!contains_bidi_control(&proposal.signature.error_class));
            assert!(!contains_bidi_control(&proposal.signature.file_kind));
            assert!(!contains_bidi_control(&proposal.signature.step_type));
            for item in &proposal.evidence {
                assert!(!contains_bidi_control(&item.reference));
                assert!(!contains_bidi_control(&item.summary));
            }

            // Journal FTS5 search finds the Hebrew proposal text.
            let hits = store.search(PROJECT, "הצעה לשיפור", 10).expect("search");
            assert!(!hits.is_empty());
        }
    }
}

#[test]
fn validation_fails_closed_on_missing_evidence_and_empty_inputs() {
    let (_dir, mut store) = open_temp_store();

    let missing_ev = CompoundingLoop::record_gate_failure(
        &mut store,
        GateFailureInput {
            project_id: PROJECT.into(),
            op_id: "op-bad-1".into(),
            recorded_at: "2026-12-06T08:00:00Z".into(),
            task_family: "rust".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            gate: "test".into(),
            detail: "exit status: 1".into(),
            error_class: None,
            file_kind_or_path: Some("rs".into()),
            step_type: "test".into(),
            evidence_links: Vec::new(),
        },
    )
    .expect_err("must reject missing evidence");
    assert!(matches!(missing_ev, CompoundError::Validation(_)));

    let missing_comment = CompoundingLoop::record_owner_rejection(
        &mut store,
        OwnerRejectionInput {
            project_id: PROJECT.into(),
            op_id: "op-bad-2".into(),
            recorded_at: "2026-12-06T08:01:00Z".into(),
            task_family: "rust".into(),
            provider: "sim".into(),
            harness_digest: HARNESS_DIGEST.into(),
            context_pack_digest: CONTEXT_DIGEST.into(),
            rejection: RejectionKind::HunkRejected {
                file_path: "src/lib.rs".into(),
                hunk_ref: "@@ -1,1 +1,1 @@".into(),
                step_id: None,
            },
            comment: "   ".into(),
            error_class: None,
            file_kind_or_path: None,
            step_type: "diff_review".into(),
            evidence_links: vec![link(
                EvidenceKind::DiffHunk,
                "diff/1",
                "sha256:0001",
                "hunk",
            )],
        },
    )
    .expect_err("must reject empty owner comment");
    assert!(matches!(missing_comment, CompoundError::Validation(_)));

    let sig_a = NormalizedSignature::from_raw("E0451 at src/a.rs:10:2", "src/a.rs", "Build-Step");
    let sig_b = NormalizedSignature::from_raw("E0451 at src/b.rs:99:1", "rust", "build_step");
    assert_eq!(sig_a, sig_b);

    let state = CompoundingLoop::load_project_state(&store, PROJECT).expect("load state");
    assert!(state.records().is_empty());
    assert!(state.proposals().is_empty());
}

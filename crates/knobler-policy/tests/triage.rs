use std::collections::BTreeSet;

use knobler_policy::{
    Approval, Boundary, Capability, Denial, PlanScope, PolicyDecision, Request,
    triage::{
        ClassifierVerdict, OwnerRule, OwnerRules, TriageOptions, authorize_with_triage,
        revoke_owner_rule,
    },
};
use knobler_store::{EntityType, Store};

const PROJECT: &str = "triage-project";
const NOW: u64 = 10_000;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(dir.path()).expect("store");
    (dir, store)
}

fn plan() -> PlanScope {
    PlanScope {
        project: PROJECT.into(),
        digest: [9; 32],
        capabilities: BTreeSet::from([
            Capability::Write("/work/project/src".into()),
            Capability::Tool("edit".into()),
            Capability::Shell("cargo test".into()),
            Capability::Network("https://example.invalid".into()),
        ]),
        budget: 200,
        expires_at: NOW + 100,
    }
}

fn safe_effects() -> BTreeSet<Capability> {
    BTreeSet::from([
        Capability::Tool("edit".into()),
        Capability::Write("/work/project/src/lib.rs".into()),
    ])
}

fn request<'a>(
    plan: &PlanScope,
    effects: &'a BTreeSet<Capability>,
    check_id: &'a str,
    now: u64,
    tainted: bool,
) -> Request<'a> {
    Request {
        boundary: Boundary::Dispatch,
        check_id,
        project: PROJECT,
        plan_digest: plan.digest,
        now,
        effects,
        used_budget: 0,
        requested_budget: 2,
        tainted,
    }
}

fn owner_rules_for(effects: BTreeSet<Capability>) -> OwnerRules {
    let mut rules = OwnerRules::new();
    rules
        .add(OwnerRule::new("safe-edit", effects, 5).expect("owner rule"))
        .expect("unique rule");
    rules
}

#[test]
fn owner_rule_reduces_prompts_on_audited_session_and_can_be_revoked() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let effects = safe_effects();
    let no_rules = OwnerRules::new();
    let mut baseline_prompts = 0;
    for index in 0..12 {
        let id = format!("baseline-{index}");
        let outcome = authorize_with_triage(
            &mut store,
            &plan,
            Some(&approval),
            &request(&plan, &effects, &id, NOW, false),
            &no_rules,
            TriageOptions {
                requires_prompt: true,
                ..TriageOptions::default()
            },
        )
        .expect("baseline triage");
        assert_eq!(outcome.decision, PolicyDecision::Ask);
        baseline_prompts += 1;
    }

    let rules = owner_rules_for(effects.clone());

    let mut auto_approvals = 0;
    let mut prompts_after_rules = 0;
    let mut policy_violations = 0;
    for index in 0..12 {
        let id = format!("session-{index}");
        let outcome = authorize_with_triage(
            &mut store,
            &plan,
            Some(&approval),
            &request(&plan, &effects, &id, NOW, false),
            &rules,
            TriageOptions {
                requires_prompt: true,
                ..TriageOptions::default()
            },
        )
        .expect("triage");
        assert_eq!(outcome.matched_rule.as_deref(), Some("safe-edit"));
        assert!(outcome.explanation_he.contains("אושרה אוטומטית"));
        auto_approvals += usize::from(outcome.decision == PolicyDecision::Allow);
        prompts_after_rules += usize::from(outcome.decision == PolicyDecision::Ask);
        policy_violations += usize::from(outcome.decision != PolicyDecision::Allow);
    }
    assert_eq!(baseline_prompts, 12);
    assert_eq!(prompts_after_rules, 0);
    assert_eq!(auto_approvals, 12);
    assert_eq!(policy_violations, 0);

    let state = store
        .state(PROJECT, EntityType::PolicyDecision, "session-0")
        .expect("state")
        .expect("triage event");
    assert_eq!(state.kind, "policy.triage.auto_approved");
    let payload =
        String::from_utf8(store.read_payload(&state.payload).expect("payload")).expect("utf8");
    assert!(payload.contains("rule=safe-edit"));
    assert!(payload.contains("explanation_he="));
    assert!(payload.contains("אושרה אוטומטית"));

    let mut rules = owner_rules_for(effects.clone());
    assert!(
        revoke_owner_rule(
            &mut store,
            &mut rules,
            PROJECT,
            "safe-edit",
            "revoke-safe-edit",
            NOW + 1,
        )
        .expect("revoke")
    );
    let after_revoke = authorize_with_triage(
        &mut store,
        &plan,
        Some(&approval),
        &request(&plan, &effects, "after-revoke", NOW + 2, false),
        &rules,
        TriageOptions {
            requires_prompt: true,
            ..TriageOptions::default()
        },
    )
    .expect("triage after revoke");
    assert_eq!(after_revoke.decision, PolicyDecision::Ask);
    assert!(after_revoke.explanation_he.contains("נדרשת החלטת בעלים"));
    assert_eq!(
        store
            .state(PROJECT, EntityType::PolicyDecision, "revoke-safe-edit")
            .expect("state")
            .expect("revocation event")
            .kind,
        "policy.triage.rule_revoked"
    );
    assert_eq!(store.audit_verify().expect("hash-chain verify"), 26);
}

#[test]
fn seeded_risky_requests_are_never_auto_approved() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let safe = safe_effects();
    let rules = owner_rules_for(safe.clone());
    let cases = [
        ("tainted", safe.clone(), true, NOW, false, None),
        (
            "tainted-privileged",
            BTreeSet::from([Capability::Shell("cargo test".into())]),
            true,
            NOW,
            false,
            None,
        ),
        (
            "privileged",
            BTreeSet::from([Capability::Shell("cargo test".into())]),
            false,
            NOW,
            false,
            None,
        ),
        ("timeout", safe.clone(), false, NOW, true, None),
        (
            "classifier-timeout",
            safe.clone(),
            false,
            NOW,
            false,
            Some(ClassifierVerdict::TimedOut),
        ),
        (
            "classifier-risk",
            safe.clone(),
            false,
            NOW,
            false,
            Some(ClassifierVerdict::ElevatedRisk),
        ),
        (
            "wrong-rule",
            BTreeSet::from([Capability::Tool("edit".into())]),
            false,
            NOW,
            false,
            None,
        ),
        ("expired", safe.clone(), false, plan.expires_at, false, None),
    ];
    for (id, effects, tainted, now, timed_out, classifier) in cases {
        let outcome = authorize_with_triage(
            &mut store,
            &plan,
            Some(&approval),
            &request(&plan, &effects, id, now, tainted),
            &rules,
            TriageOptions {
                requires_prompt: true,
                timed_out,
                classifier,
            },
        )
        .expect("triage");
        assert_ne!(
            outcome.matched_rule.as_deref(),
            Some("safe-edit"),
            "{id} got an auto-approval"
        );
        if id == "expired" {
            assert_eq!(outcome.decision, PolicyDecision::Deny(Denial::Expired));
        } else {
            assert_eq!(outcome.decision, PolicyDecision::Ask, "{id}");
        }
        let event = store
            .state(PROJECT, EntityType::PolicyDecision, id)
            .expect("state")
            .expect("recorded decision");
        assert_ne!(event.kind, "policy.triage.auto_approved", "{id}");
    }
    assert_eq!(store.audit_verify().expect("hash-chain verify"), 8);
}

#[test]
fn model_can_veto_but_cannot_replace_the_owner_rule() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let effects = safe_effects();
    let empty_rules = OwnerRules::new();

    let no_rule = authorize_with_triage(
        &mut store,
        &plan,
        Some(&approval),
        &request(&plan, &effects, "model-no-rule", NOW, false),
        &empty_rules,
        TriageOptions {
            requires_prompt: true,
            classifier: Some(ClassifierVerdict::LowRisk),
            ..TriageOptions::default()
        },
    )
    .expect("triage");
    assert_eq!(no_rule.decision, PolicyDecision::Ask);

    let rules = owner_rules_for(effects.clone());
    let model_veto = authorize_with_triage(
        &mut store,
        &plan,
        Some(&approval),
        &request(&plan, &effects, "model-veto", NOW, false),
        &rules,
        TriageOptions {
            requires_prompt: true,
            classifier: Some(ClassifierVerdict::ElevatedRisk),
            ..TriageOptions::default()
        },
    )
    .expect("triage");
    assert_eq!(model_veto.decision, PolicyDecision::Ask);
    assert_eq!(store.audit_verify().expect("hash-chain verify"), 2);
}

#[test]
fn owner_rules_cannot_be_created_for_privileged_sinks() {
    let err = OwnerRule::new(
        "no-shell",
        BTreeSet::from([Capability::Shell("anything".into())]),
        1,
    )
    .expect_err("privileged rule accepted");
    assert_eq!(err, knobler_policy::triage::RuleError::PrivilegedEffect);
}

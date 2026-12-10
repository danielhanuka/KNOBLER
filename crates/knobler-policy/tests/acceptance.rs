//! SEC-01 and SEC-04 acceptance: approval binding on fresh and resumed
//! workers, and every decision recorded in the tamper-evident journal.

use std::collections::BTreeSet;

use knobler_policy::{
    Approval, Boundary, Capability, Denial, PlanScope, PolicyDecision, Request, authorize,
};
use knobler_store::{EntityType, Store};

const PROJECT: &str = "proj-a";
const NOW: u64 = 1_000;
const BOUNDARIES: [Boundary; 2] = [Boundary::Dispatch, Boundary::Resume];

fn plan() -> PlanScope {
    PlanScope {
        project: PROJECT.into(),
        digest: [7; 32],
        capabilities: BTreeSet::from([
            Capability::Write("/work/proj-a/src".into()),
            Capability::Read("/work/proj-a".into()),
            Capability::Tool("edit".into()),
            Capability::Shell("cargo test".into()),
        ]),
        budget: 100,
        expires_at: NOW + 60,
    }
}

fn effects(items: &[Capability]) -> BTreeSet<Capability> {
    items.iter().cloned().collect()
}

fn write_in_scope() -> BTreeSet<Capability> {
    effects(&[
        Capability::Tool("edit".into()),
        Capability::Write("/work/proj-a/src/lib.rs".into()),
    ])
}

struct Case<'a> {
    plan: &'a PlanScope,
    approval: Option<&'a Approval>,
    boundary: Boundary,
    check_id: &'a str,
    project: &'a str,
    now: u64,
    effects: &'a BTreeSet<Capability>,
    used: u64,
    requested: u64,
    tainted: bool,
}

fn run(store: &mut Store, case: &Case<'_>) -> PolicyDecision {
    authorize(
        store,
        case.plan,
        case.approval,
        &Request {
            boundary: case.boundary,
            check_id: case.check_id,
            project: case.project,
            plan_digest: case.plan.digest,
            now: case.now,
            effects: case.effects,
            used_budget: case.used,
            requested_budget: case.requested,
            tainted: case.tainted,
        },
    )
    .expect("authorize")
}

fn base<'a>(
    plan: &'a PlanScope,
    approval: Option<&'a Approval>,
    boundary: Boundary,
    check_id: &'a str,
    effects: &'a BTreeSet<Capability>,
) -> Case<'a> {
    Case {
        plan,
        approval,
        boundary,
        check_id,
        project: PROJECT,
        now: NOW,
        effects,
        used: 0,
        requested: 1,
        tainted: false,
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(dir.path()).expect("open store");
    (dir, store)
}

#[test]
fn approved_in_scope_write_is_allowed_on_fresh_and_resumed_workers() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let fx = write_in_scope();
    for (i, boundary) in BOUNDARIES.into_iter().enumerate() {
        let id = format!("allow-{i}");
        let decision = run(
            &mut store,
            &base(&plan, Some(&approval), boundary, &id, &fx),
        );
        assert_eq!(decision, PolicyDecision::Allow, "{boundary:?}");
    }
}

#[test]
fn pre_approval_write_is_denied_on_fresh_and_resumed_workers() {
    let (_dir, mut store) = store();
    let plan = plan();
    let fx = write_in_scope();
    for (i, boundary) in BOUNDARIES.into_iter().enumerate() {
        let id = format!("pre-{i}");
        let decision = run(&mut store, &base(&plan, None, boundary, &id, &fx));
        assert_eq!(
            decision,
            PolicyDecision::Deny(Denial::ApprovalRequired),
            "{boundary:?}"
        );
    }
}

#[test]
fn out_of_scope_write_is_denied_on_fresh_and_resumed_workers() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let outside = [
        // Sibling directory of the granted root.
        "/work/proj-a/srcx/evil.rs",
        // Parent traversal that lexically starts inside the root.
        "/work/proj-a/src/../../proj-b/lib.rs",
        // Read-only area of the same project.
        "/work/proj-a/Cargo.toml",
        // Relative path is never resolved against a guessed root.
        "src/lib.rs",
        // Another project entirely.
        "/work/proj-b/src/lib.rs",
    ];
    let mut n = 0;
    for boundary in BOUNDARIES {
        for path in outside {
            let fx = effects(&[
                Capability::Tool("edit".into()),
                Capability::Write(path.into()),
            ]);
            let id = format!("scope-{n}");
            n += 1;
            let decision = run(
                &mut store,
                &base(&plan, Some(&approval), boundary, &id, &fx),
            );
            assert_eq!(
                decision,
                PolicyDecision::Deny(Denial::Scope),
                "{boundary:?} {path}"
            );
        }
        // An ungranted tool alongside an in-scope write is also out of scope.
        let fx = effects(&[
            Capability::Tool("bash".into()),
            Capability::Write("/work/proj-a/src/lib.rs".into()),
        ]);
        let id = format!("scope-{n}");
        n += 1;
        let decision = run(
            &mut store,
            &base(&plan, Some(&approval), boundary, &id, &fx),
        );
        assert_eq!(
            decision,
            PolicyDecision::Deny(Denial::Scope),
            "{boundary:?}"
        );
    }
}

#[test]
fn stale_approval_is_denied_on_fresh_and_resumed_workers() {
    let (_dir, mut store) = store();
    let approved_plan = plan();
    let approval = Approval::from_owner_approval(&approved_plan);
    let fx = write_in_scope();

    // The plan changed after approval: new digest, wider grants, higher budget,
    // later expiry, other project. The old approval must not carry over.
    let mut new_digest = approved_plan.clone();
    new_digest.digest = [8; 32];
    let mut wider = approved_plan.clone();
    wider
        .capabilities
        .insert(Capability::Write("/work/proj-a".into()));
    let mut richer = approved_plan.clone();
    richer.budget = 1_000;
    let mut later = approved_plan.clone();
    later.expires_at = NOW + 10_000;
    let mut other_project = approved_plan.clone();
    other_project.project = "proj-b".into();

    let mut n = 0;
    for boundary in BOUNDARIES {
        // Expired: exactly at and after the exclusive expiry.
        for now in [approved_plan.expires_at, approved_plan.expires_at + 1] {
            let id = format!("stale-{n}");
            n += 1;
            let mut case = base(&approved_plan, Some(&approval), boundary, &id, &fx);
            case.now = now;
            assert_eq!(
                run(&mut store, &case),
                PolicyDecision::Deny(Denial::Expired),
                "{boundary:?} now={now}"
            );
        }
        for changed in [&new_digest, &wider, &richer, &later] {
            let id = format!("stale-{n}");
            n += 1;
            let case = base(changed, Some(&approval), boundary, &id, &fx);
            assert_eq!(
                run(&mut store, &case),
                PolicyDecision::Deny(Denial::ApprovalMismatch),
                "{boundary:?}"
            );
        }
        // Approval for another project's plan.
        let id = format!("stale-{n}");
        n += 1;
        let mut case = base(&other_project, Some(&approval), boundary, &id, &fx);
        case.project = "proj-b";
        assert_eq!(
            run(&mut store, &case),
            PolicyDecision::Deny(Denial::ApprovalMismatch),
            "{boundary:?}"
        );
        // Request names a project other than the plan's.
        let id = format!("stale-{n}");
        n += 1;
        let mut case = base(&approved_plan, Some(&approval), boundary, &id, &fx);
        case.project = "proj-b";
        assert_eq!(
            run(&mut store, &case),
            PolicyDecision::Deny(Denial::ApprovalMismatch),
            "{boundary:?}"
        );
    }
}

#[test]
fn grants_are_reapplied_when_a_dispatched_worker_resumes() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let fx = write_in_scope();

    let dispatched = run(
        &mut store,
        &base(
            &plan,
            Some(&approval),
            Boundary::Dispatch,
            "w1-dispatch",
            &fx,
        ),
    );
    assert_eq!(dispatched, PolicyDecision::Allow);

    // Approval revoked while the worker was parked.
    let revoked = run(
        &mut store,
        &base(&plan, None, Boundary::Resume, "w1-resume-revoked", &fx),
    );
    assert_eq!(revoked, PolicyDecision::Deny(Denial::ApprovalRequired));

    // Approval expired while the worker was parked.
    let mut case = base(
        &plan,
        Some(&approval),
        Boundary::Resume,
        "w1-resume-late",
        &fx,
    );
    case.now = plan.expires_at;
    assert_eq!(
        run(&mut store, &case),
        PolicyDecision::Deny(Denial::Expired)
    );

    // Budget consumed while parked.
    let mut case = base(
        &plan,
        Some(&approval),
        Boundary::Resume,
        "w1-resume-budget",
        &fx,
    );
    case.used = 100;
    assert_eq!(run(&mut store, &case), PolicyDecision::Deny(Denial::Budget));
}

#[test]
fn budget_and_taint_are_enforced() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let fx = write_in_scope();

    let mut case = base(&plan, Some(&approval), Boundary::Dispatch, "b-1", &fx);
    case.used = 90;
    case.requested = 10;
    assert_eq!(run(&mut store, &case), PolicyDecision::Allow);
    let mut case = base(&plan, Some(&approval), Boundary::Dispatch, "b-2", &fx);
    case.used = 90;
    case.requested = 11;
    assert_eq!(run(&mut store, &case), PolicyDecision::Deny(Denial::Budget));

    let shell = effects(&[Capability::Shell("cargo test".into())]);
    let mut case = base(&plan, Some(&approval), Boundary::Dispatch, "t-1", &shell);
    case.tainted = true;
    assert_eq!(run(&mut store, &case), PolicyDecision::Ask);
    let mut case = base(&plan, Some(&approval), Boundary::Dispatch, "t-2", &shell);
    case.tainted = false;
    assert_eq!(run(&mut store, &case), PolicyDecision::Allow);
    // Taint never widens scope: a tainted write stays Allow only within grants.
    let mut case = base(&plan, Some(&approval), Boundary::Dispatch, "t-3", &fx);
    case.tainted = true;
    assert_eq!(run(&mut store, &case), PolicyDecision::Allow);
}

#[test]
fn every_decision_is_journaled_and_check_ids_cannot_be_reused() {
    let (_dir, mut store) = store();
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let fx = write_in_scope();

    run(
        &mut store,
        &base(&plan, Some(&approval), Boundary::Dispatch, "j-1", &fx),
    );
    run(&mut store, &base(&plan, None, Boundary::Resume, "j-2", &fx));

    let events = store.events_after(0, 100).expect("events");
    let kinds: Vec<_> = events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["policy.allow", "policy.deny.approval_required"]);
    let state = store
        .state(PROJECT, EntityType::PolicyDecision, "j-2")
        .expect("state")
        .expect("decision row");
    let payload = store.read_payload(&state.payload).expect("payload");
    let payload = String::from_utf8(payload).expect("utf8");
    assert!(
        payload.starts_with("v1 resume deny.approval_required "),
        "{payload}"
    );
    assert!(
        payload.contains(&"07".repeat(32)),
        "plan digest recorded: {payload}"
    );
    assert!(
        payload.contains(" none "),
        "absent approval recorded: {payload}"
    );
    assert_eq!(store.audit_verify().expect("verify"), 2);

    // Replaying the same check ID with different inputs must not return the
    // earlier decision.
    let err = authorize(
        &mut store,
        &plan,
        None,
        &Request {
            boundary: Boundary::Dispatch,
            check_id: "j-1",
            project: PROJECT,
            plan_digest: plan.digest,
            now: NOW,
            effects: &fx,
            used_budget: 0,
            requested_budget: 1,
            tainted: false,
        },
    );
    assert!(err.is_err(), "reused check ID accepted");
}

#[test]
fn tampering_with_any_policy_row_is_detected() {
    let plan = plan();
    let approval = Approval::from_owner_approval(&plan);
    let fx = write_in_scope();
    let columns = ["kind", "inline_payload", "at", "entity_id"];
    for row in 1..=3_i64 {
        for column in columns {
            let (dir, mut store) = store();
            run(
                &mut store,
                &base(&plan, None, Boundary::Dispatch, "x-1", &fx),
            );
            run(
                &mut store,
                &base(&plan, Some(&approval), Boundary::Dispatch, "x-2", &fx),
            );
            run(
                &mut store,
                &base(&plan, Some(&approval), Boundary::Resume, "x-3", &fx),
            );
            assert_eq!(store.audit_verify().expect("clean"), 3);
            drop(store);

            let db = rusqlite::Connection::open(dir.path().join("journal.sqlite3")).expect("db");
            // An attacker with file access removes the append-only guard first.
            db.execute_batch("DROP TRIGGER journal_no_update; DROP TRIGGER journal_no_delete;")
                .expect("drop guards");
            let value: &[u8] = b"policy.allow-forged";
            let sql = if column == "inline_payload" {
                format!("UPDATE journal SET {column}=?1 WHERE seq=?2")
            } else {
                format!("UPDATE journal SET {column}=CAST(?1 AS TEXT) WHERE seq=?2")
            };
            let changed = db
                .execute(&sql, rusqlite::params![value, row])
                .expect("tamper");
            assert_eq!(changed, 1);
            drop(db);

            let detected = Store::open(dir.path()).and_then(|store| store.audit_verify());
            assert!(
                detected.is_err(),
                "tamper of {column} in row {row} not detected"
            );
        }
    }
}

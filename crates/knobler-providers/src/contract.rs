//! The adapter contract suite. It runs against any `Provider`: live, replayed or the sim.

use knobler_proto::{
    BillingPath, ErrorKind, GrantSet, ProviderTurn, ResumeSpec, SandboxProfile, SessionSpec,
};

use crate::Provider;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

pub fn grants() -> GrantSet {
    GrantSet {
        sandbox: SandboxProfile {
            read_roots: vec![".".into()],
            write_roots: vec![],
            network_destinations: vec![],
            commands: vec![],
            git_operations: vec![],
            expires_at: "2099-01-01T00:00:00Z".into(),
        },
    }
}

fn spec(model: Option<&str>) -> SessionSpec {
    SessionSpec {
        grants: grants(),
        provider: None,
        model: model.map(String::from),
        context_pack: None,
    }
}

fn turn(prompt: &str) -> ProviderTurn {
    ProviderTurn {
        content: prompt.into(),
        context_pack: None,
    }
}

fn check(out: &mut Vec<Check>, name: &'static str, ok: bool, detail: impl Into<String>) {
    out.push(Check {
        name,
        ok,
        detail: detail.into(),
    });
}

pub fn passed(checks: &[Check]) -> bool {
    !checks.is_empty() && checks.iter().all(|c| c.ok)
}

/// Contract for a session that completes normally. `make` returns a fresh provider each call.
pub fn run(
    make: &mut dyn FnMut() -> Box<dyn Provider>,
    prompt: &str,
    model: Option<&str>,
) -> Vec<Check> {
    let mut out = Vec::new();

    let mut p = make();
    let caps = p.capabilities();
    check(
        &mut out,
        "capabilities_declared",
        !caps.version.is_empty() && !caps.evidence_at.is_empty(),
        format!("version={} evidence_at={}", caps.version, caps.evidence_at),
    );
    if caps.billing != BillingPath::Included {
        let r = p.start_session(spec(model));
        check(
            &mut out,
            "zero_cost_gate",
            r == Err(ErrorKind::BudgetBlocked),
            format!("billing={:?} start={r:?}", caps.billing),
        );
        return out;
    }
    check(&mut out, "zero_cost_gate", true, "billing included");

    let early = p.send(turn(prompt));
    check(
        &mut out,
        "send_before_start_rejected",
        early.is_err(),
        format!("{early:?}"),
    );
    let started = p.start_session(spec(model));
    check(
        &mut out,
        "start_session",
        started.is_ok(),
        format!("{started:?}"),
    );
    check(&mut out, "grants_active_after_start", p.has_grants(), "");
    let sent = p.send(turn(prompt));
    check(&mut out, "send", sent.is_ok(), format!("{sent:?}"));
    let events = p.stream_events();
    let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
    check(
        &mut out,
        "no_protocol_drift",
        !kinds.contains(&"drift"),
        format!("kinds={kinds:?}"),
    );
    check(
        &mut out,
        "text_event",
        kinds.contains(&"text"),
        format!("kinds={kinds:?}"),
    );
    check(
        &mut out,
        "turn_done_last",
        kinds.last() == Some(&"turn_done"),
        format!("kinds={kinds:?}"),
    );
    check(
        &mut out,
        "no_error_event",
        !kinds.contains(&"error"),
        format!("kinds={kinds:?}"),
    );
    check(&mut out, "grants_cleared_after_turn", !p.has_grants(), "");
    check(
        &mut out,
        "spawned_once",
        p.spawn_count() == 1 || p.spawn_count() == 0,
        format!("spawns={}", p.spawn_count()),
    );

    if caps.cancel {
        let mut p = make();
        let r = p
            .start_session(spec(model))
            .and_then(|_| p.send(turn(prompt)))
            .and_then(|_| p.cancel());
        check(&mut out, "cancel", r.is_ok(), format!("{r:?}"));
        let kinds: Vec<String> = p.stream_events().into_iter().map(|e| e.kind).collect();
        check(
            &mut out,
            "cancelled_event",
            kinds.iter().any(|k| k == "cancelled"),
            format!("kinds={kinds:?}"),
        );
        check(&mut out, "grants_cleared_after_cancel", !p.has_grants(), "");
        let again = p.cancel();
        check(
            &mut out,
            "cancel_twice_rejected",
            again.is_err(),
            format!("{again:?}"),
        );
        if caps.resume {
            let r = p.resume(ResumeSpec {
                session_ref: started.clone().unwrap_or_default(),
                grants: grants(),
            });
            check(
                &mut out,
                "resume_with_fresh_grants",
                r.is_ok() && p.has_grants(),
                format!("{r:?}"),
            );
        } else {
            let r = p.resume(ResumeSpec {
                session_ref: started.clone().unwrap_or_default(),
                grants: grants(),
            });
            check(
                &mut out,
                "resume_rejected_when_unsupported",
                r.is_err() && !p.has_grants(),
                format!("{r:?}"),
            );
        }
    }
    out
}

/// Contract for quota exhaustion: a typed event, no retry, and later sends fail with the same type.
pub fn run_quota(make: &mut dyn FnMut() -> Box<dyn Provider>, prompt: &str) -> Vec<Check> {
    let mut out = Vec::new();
    let mut p = make();
    let _ = p.start_session(spec(None));
    let _ = p.send(turn(prompt));
    let events = p.stream_events();
    let quota = events.iter().find(|e| e.kind == "quota_exhausted");
    check(
        &mut out,
        "quota_event_typed",
        quota.is_some_and(|e| e.quota.as_ref().is_some_and(|q| q.exhausted)),
        format!(
            "kinds={:?}",
            events.iter().map(|e| &e.kind).collect::<Vec<_>>()
        ),
    );
    check(
        &mut out,
        "quota_status_exhausted",
        p.quota_status().exhausted,
        "",
    );
    check(
        &mut out,
        "no_turn_done_after_quota",
        !events.iter().any(|e| e.kind == "turn_done"),
        "",
    );
    let again = p.send(turn(prompt));
    check(
        &mut out,
        "quota_not_retried",
        again == Err(ErrorKind::QuotaExhausted) && p.spawn_count() == 1,
        format!("send={again:?} spawns={}", p.spawn_count()),
    );
    check(&mut out, "grants_cleared_after_quota", !p.has_grants(), "");
    out
}

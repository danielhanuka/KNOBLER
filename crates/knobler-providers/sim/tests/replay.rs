use std::time::Duration;

use kcp::{
    BillingPath, ErrorKind, GrantSet, ProviderAdapter, ProviderEvent, ProviderMethod, ProviderTurn,
    ResumeSpec, SessionSpec, Value, Wire,
};
use knobler_provider_sim::{Artifact, Response, Scenario, SimProvider, kcp};

fn grants(root: &str) -> GrantSet {
    GrantSet::decode(
        &Value::parse(&format!(
            r#"{{"sandbox":{{"read_roots":["{root}"],"write_roots":[],"network_destinations":[],
                "commands":[],"git_operations":[],"expires_at":"2026-12-06T01:00:00Z"}}}}"#
        ))
        .unwrap(),
    )
    .unwrap()
}

fn turn() -> ProviderTurn {
    ProviderTurn {
        content: "Run the check".into(),
        context_pack: None,
    }
}

fn begin(sim: &mut SimProvider) -> String {
    let start = ProviderAdapter {
        method: ProviderMethod::StartSession,
        spec: Some(SessionSpec {
            grants: grants("/initial"),
            provider: None,
            model: None,
            context_pack: None,
        }),
        turn: None,
        resume: None,
    };
    let Response::Session(session) = sim.handle(start).unwrap() else {
        panic!("start must return a session reference");
    };
    assert_eq!(
        sim.handle(ProviderAdapter {
            method: ProviderMethod::Send,
            spec: None,
            turn: Some(turn()),
            resume: None,
        }),
        Ok(Response::Acknowledged)
    );
    session
}

fn replay(scenario: Scenario, seed: u64) -> (String, Vec<ProviderEvent>, Option<Artifact>) {
    let mut sim = SimProvider::new(scenario, seed);
    assert_eq!(sim.capabilities().billing, BillingPath::Included);
    assert!(sim.capabilities().cancel && sim.capabilities().resume);
    assert!(sim.health().healthy);
    let session = begin(&mut sim);
    let mut events = sim.stream_events();
    if matches!(scenario, Scenario::Cancel | Scenario::Resume) {
        sim.cancel().unwrap();
        assert!(sim.active_grants().is_none());
        events.extend(sim.stream_events());
        sim.advance(Duration::from_secs(60));
        assert!(sim.stream_events().is_empty());
    }
    if scenario == Scenario::Resume {
        let fresh = grants("/fresh");
        assert_eq!(
            sim.resume(ResumeSpec {
                session_ref: "wrong".into(),
                grants: fresh.clone(),
            }),
            Err(ErrorKind::Invalid)
        );
        sim.resume(ResumeSpec {
            session_ref: session.clone(),
            grants: fresh.clone(),
        })
        .unwrap();
        assert_eq!(sim.active_grants(), Some(&fresh));
        assert!(sim.stream_events().is_empty());
    }
    if matches!(scenario, Scenario::SlowStream | Scenario::Resume) {
        sim.advance(Duration::from_millis(99));
        assert!(sim.stream_events().is_empty());
        sim.advance(Duration::from_millis(1));
        let chunk = sim.stream_events();
        assert_eq!(chunk.len(), 1);
        assert_eq!(chunk[0].kind, "text");
        events.extend(chunk);
        sim.advance(Duration::from_millis(if scenario == Scenario::Resume {
            99
        } else {
            149
        }));
        assert!(sim.stream_events().is_empty());
        sim.advance(Duration::from_millis(1));
        events.extend(sim.stream_events());
    }
    if scenario == Scenario::QuotaExhaustion {
        let quota = events.last().unwrap().quota.as_ref().unwrap();
        assert_eq!(*quota, sim.quota_status());
        assert!(quota.exhausted);
        assert_eq!(quota.window.as_deref(), Some("daily"));
        assert_eq!(quota.reset_at.as_deref(), Some("2026-12-07T00:00:00Z"));
        assert_eq!(sim.send(turn()), Err(ErrorKind::QuotaExhausted));
        assert_eq!(
            sim.resume(ResumeSpec {
                session_ref: session.clone(),
                grants: grants("/fresh"),
            }),
            Err(ErrorKind::QuotaExhausted)
        );
    }
    if scenario == Scenario::CrashAfterSideEffect {
        assert!(!sim.health().healthy);
        assert_eq!(sim.send(turn()), Err(ErrorKind::OutcomeUnknown));
        let artifact = sim.artifact().unwrap();
        assert_eq!(artifact.content, "partial");
        assert_eq!(
            events[0].payload.as_ref().unwrap().get("artifact_id"),
            Some(&Value::String(artifact.id.clone()))
        );
    }
    assert!(sim.stream_events().is_empty());
    for event in &events {
        assert_eq!(ProviderEvent::decode(&event.encode()).unwrap(), *event);
    }
    (session, events, sim.artifact().cloned())
}

#[test]
fn all_seven_scenarios_replay_as_typed_events() {
    for (scenario, kinds) in [
        (
            Scenario::Success,
            &["text", "side_effect", "success_claim"][..],
        ),
        (
            Scenario::FalseSuccess,
            &["text", "side_effect", "success_claim"],
        ),
        (Scenario::QuotaExhaustion, &["text", "quota_exhausted"]),
        (
            Scenario::CrashAfterSideEffect,
            &["side_effect", "outcome_unknown"],
        ),
        (Scenario::SlowStream, &["text", "text", "success_claim"]),
        (Scenario::Cancel, &["text", "cancelled"]),
        (
            Scenario::Resume,
            &["text", "cancelled", "text", "success_claim"],
        ),
    ] {
        let first = replay(scenario, 26);
        assert_eq!(first, replay(scenario, 26));
        assert_ne!(first.0, replay(scenario, 27).0);
        assert_eq!(
            first
                .1
                .iter()
                .map(|event| event.kind.as_str())
                .collect::<Vec<_>>(),
            kinds
        );
    }
}

#[test]
fn ten_false_claims_provide_failing_artifacts_without_done_events() {
    let passing = replay(Scenario::Success, 0);
    assert_eq!(passing.2.unwrap().content, "ready");
    for seed in 0..10 {
        let (_, events, artifact) = replay(Scenario::FalseSuccess, seed);
        assert_eq!(
            events.last().unwrap().payload,
            passing.1.last().unwrap().payload
        );
        assert!(
            events
                .iter()
                .all(|event| !event.kind.eq_ignore_ascii_case("done"))
        );
        assert_eq!(artifact.unwrap().content, "broken");
    }
}

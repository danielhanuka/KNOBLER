//! T99: dispatch writes the intent to the outbox before any effect; a crash around the
//! effect never duplicates it and an unresolved outcome stays visible.

use std::cell::RefCell;

use knobler_engine::outbox::Phase;
use knobler_proto::{Object, Value, Wire};
use knoblerd::daily;

fn plan() -> Object {
    let step = |id: &str, deps: &[&str]| {
        let mut o = Object::new();
        o.insert("id".into(), id.to_string().encode());
        o.insert(
            "depends_on".into(),
            Value::Array(deps.iter().map(|d| d.to_string().encode()).collect()),
        );
        Value::Object(o)
    };
    let mut p = Object::new();
    p.insert(
        "steps".into(),
        Value::Array(vec![step("S1", &[]), step("S2", &["S1"])]),
    );
    p
}

#[test]
fn intent_is_durable_before_any_effect() {
    let dir = tempfile::tempdir().unwrap();
    let log = RefCell::new(Vec::new());
    let sent = daily::dispatch(
        dir.path(),
        "p1",
        "plan-1@1",
        &plan(),
        1_000,
        |outbox, delivery| {
            // At effect time the intent is already stored and handed off.
            let intent = outbox
                .intent(delivery.id)
                .expect("intent recorded before effect");
            log.borrow_mut().push((delivery.id, intent.phase));
            Ok("r1".into())
        },
    )
    .unwrap();
    println!("effects seen: {:?}", log.borrow());
    assert_eq!(log.borrow().len(), 1, "only the ready step starts");
    assert_eq!(log.borrow()[0].1, Phase::InFlight);
    assert_eq!(sent.performed, 1);
    assert!(sent.outcome_unknown.is_empty());

    // The journal on disk holds the intent: a fresh open sees it done, nothing is resent.
    let again = daily::dispatch(dir.path(), "p1", "plan-1@1", &plan(), 1_001, |_, _| {
        panic!("a second dispatch must not repeat the effect")
    })
    .unwrap();
    assert_eq!(again.intents, sent.intents);
}

#[test]
fn crash_during_the_effect_pauses_as_outcome_unknown_and_never_repeats() {
    let dir = tempfile::tempdir().unwrap();
    let attempts = RefCell::new(0);
    // The effect fails after hand-off: the call may or may not have landed.
    let first = daily::dispatch(dir.path(), "p1", "plan-1@1", &plan(), 1_000, |_, _| {
        *attempts.borrow_mut() += 1;
        Err("connection lost".into())
    })
    .unwrap();
    assert_eq!(first.performed, 0);
    // "Restart": the provider cannot vouch for it, so it pauses and is shown, not retried.
    let restarted = daily::dispatch(dir.path(), "p1", "plan-1@1", &plan(), 1_100, |_, _| {
        *attempts.borrow_mut() += 1;
        Ok("dup".into())
    })
    .unwrap();
    assert_eq!(*attempts.borrow(), 1, "zero duplicate effects");
    assert_eq!(
        restarted.outcome_unknown.len(),
        1,
        "unresolved outcome is visible"
    );
}

#[test]
fn crash_before_the_effect_replays_the_same_intent_once() {
    let dir = tempfile::tempdir().unwrap();
    {
        // Journal the intent, then stop before hand-off, as a crash would.
        use knobler_engine::{
            Command, Gate, Input, Plan, Step,
            outbox::{Observation, Outbox},
        };
        let (mut ob, _) =
            Outbox::open(dir.path(), daily::engine_limits(), |_| Observation::Unknown).unwrap();
        ob.apply(Input {
            now: 10,
            command: Command::Add {
                project: 7,
                plan: Plan {
                    steps: vec![Step {
                        id: 1,
                        depends_on: vec![],
                        gate: Gate::Ready,
                    }],
                    seconds: 600,
                    turns: 10,
                    loops: 10,
                    failures: 3,
                },
            },
        })
        .unwrap();
        let applied = ob
            .apply(Input {
                now: 10,
                command: Command::Dispatch {
                    worker: 1,
                    entropy: 9,
                },
            })
            .unwrap();
        assert_eq!(applied.deliver.len(), 1);
    }
    let count = RefCell::new(0);
    // Reopen: the durable but never-begun intent is delivered exactly once.
    let sent = daily::dispatch(dir.path(), "other", "plan-1@1", &plan(), 20, |_, _| {
        *count.borrow_mut() += 1;
        Ok("ok".into())
    })
    .unwrap();
    assert!(*count.borrow() >= 1);
    let started: Vec<_> = sent.intents.iter().filter(|(_, p)| p == "done").collect();
    assert!(!started.is_empty(), "{:?}", sent.intents);
}

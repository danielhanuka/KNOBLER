mod support;

use std::time::Instant;

use knoblerd::notify::{
    Device, Kind, Notifier, State,
    apns::{H2Transport, Sealer, open_payload, random_nonce, unbase64},
};
use p256::{ecdsa::SigningKey, pkcs8::EncodePrivateKey};

const KEY: [u8; 32] = [7; 32];
const SECRET_TITLE: &str = "אישור נדרש: מחיקת קבצים";
const SECRET_BODY: &str = "SECRET-PLAN-DIGEST-0xDEADBEEF";

struct Rig {
    _dir: tempfile::TempDir,
    stub: support::Stub,
    notifier: Notifier<H2Transport>,
}

fn rig() -> Rig {
    let signing = SigningKey::from_slice(&[9u8; 32]).unwrap();
    let pem = signing.to_pkcs8_pem(Default::default()).unwrap();
    let stub = support::start(*signing.verifying_key());
    let dir = tempfile::tempdir().unwrap();
    let sealer = Sealer::new(
        &pem,
        "KEYID12345",
        "TEAMID6789",
        "com.knobler.app",
        random_nonce(),
    )
    .unwrap();
    let transport = H2Transport::plain(stub.addr, "localhost").unwrap();
    let mut notifier = Notifier::open(dir.path(), transport, sealer).unwrap();
    notifier.register(
        "phone",
        Device {
            token: "ab".repeat(32),
            key: KEY,
        },
    );
    Rig {
        _dir: dir,
        stub,
        notifier,
    }
}

#[test]
fn stub_receives_only_ciphertext_and_delivers_once() {
    let mut rig = rig();
    let started = Instant::now();
    rig.notifier
        .enqueue(
            "phone",
            "evt-1",
            Kind::Approval,
            SECRET_TITLE,
            SECRET_BODY,
            1_000_000,
        )
        .unwrap();
    let elapsed = started.elapsed();
    // Idempotent enqueue and a flush after success send nothing more.
    rig.notifier
        .enqueue(
            "phone",
            "evt-1",
            Kind::Approval,
            SECRET_TITLE,
            SECRET_BODY,
            1_000_001,
        )
        .unwrap();
    rig.notifier.flush(9_000_000).unwrap();

    let seen = rig.stub.seen.lock().unwrap();
    assert_eq!(seen.len(), 1, "exactly one push for one notice");
    let req = &seen[0];
    assert!(req.token_valid, "ES256 provider token verifies");
    assert_eq!(req.path, format!("/3/device/{}", "ab".repeat(32)));
    let header = |name: &str| {
        req.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(header("apns-topic"), Some("com.knobler.app"));
    assert_eq!(header("apns-priority"), Some("10"));
    assert_eq!(header("apns-push-type"), Some("alert"));
    assert_eq!(header("apns-collapse-id"), Some("n1"));

    // Nothing readable on the wire.
    let wire = String::from_utf8_lossy(&req.body).to_string();
    for secret in [SECRET_TITLE, SECRET_BODY, "evt-1", "approval"] {
        assert!(
            !wire.contains(secret),
            "plaintext {secret:?} leaked: {wire}"
        );
    }
    assert!(wire.contains("time-sensitive"));

    // The phone's extension can decrypt it.
    let v = knobler_proto::Value::parse(&wire).unwrap();
    let k = v.as_object().unwrap()["k"].as_object().unwrap();
    let get = |n: &str| match &k[n] {
        knobler_proto::Value::String(s) => s.clone(),
        _ => panic!(),
    };
    let plain = open_payload(
        &KEY,
        1,
        "phone",
        &unbase64(&get("n")).unwrap(),
        &unbase64(&get("c")).unwrap(),
    )
    .unwrap();
    assert!(plain.contains(SECRET_BODY) && plain.contains(SECRET_TITLE));
    // Wrong key, or wrong notice id (AAD), fails.
    assert!(
        open_payload(
            &[8; 32],
            1,
            "phone",
            &unbase64(&get("n")).unwrap(),
            &unbase64(&get("c")).unwrap()
        )
        .is_none()
    );
    assert!(
        open_payload(
            &KEY,
            2,
            "phone",
            &unbase64(&get("n")).unwrap(),
            &unbase64(&get("c")).unwrap()
        )
        .is_none()
    );
    assert_eq!(rig.notifier.outbox().state(1), Some(State::Delivered));
    println!("event-to-APNs-accept (local stub): {elapsed:?}");
}

#[test]
fn transient_failure_retries_then_delivers_once_and_survives_restart() {
    let mut rig = rig();
    rig.stub.script.lock().unwrap().statuses = vec![503, 500];
    rig.notifier
        .enqueue("phone", "evt-2", Kind::Result, "t", "b", 0)
        .unwrap();
    assert!(matches!(
        rig.notifier.outbox().state(1),
        Some(State::Pending { attempts: 1, .. })
    ));
    // Not due yet: no send.
    rig.notifier.flush(500).unwrap();
    assert_eq!(rig.stub.seen.lock().unwrap().len(), 1);
    rig.notifier.flush(2_000).unwrap(); // second try -> 500
    assert_eq!(rig.stub.seen.lock().unwrap().len(), 2);
    rig.notifier.flush(10_000).unwrap(); // third try -> 200
    assert_eq!(rig.stub.seen.lock().unwrap().len(), 3);
    assert_eq!(rig.notifier.outbox().state(1), Some(State::Delivered));
    rig.notifier.flush(99_000).unwrap();
    assert_eq!(rig.stub.seen.lock().unwrap().len(), 3);

    // Restart: journal replay restores the terminal state; nothing is re-sent.
    let Rig {
        _dir,
        stub,
        notifier,
    } = rig;
    drop(notifier);
    let signing = SigningKey::from_slice(&[9u8; 32]).unwrap();
    let pem = signing.to_pkcs8_pem(Default::default()).unwrap();
    let sealer = Sealer::new(&pem, "K", "T", "t", random_nonce()).unwrap();
    let mut again = Notifier::open(
        _dir.path(),
        H2Transport::plain(stub.addr, "localhost").unwrap(),
        sealer,
    )
    .unwrap();
    again.register(
        "phone",
        Device {
            token: "ab".repeat(32),
            key: KEY,
        },
    );
    again.flush(200_000).unwrap();
    assert_eq!(stub.seen.lock().unwrap().len(), 3);
    assert_eq!(again.outbox().state(1), Some(State::Delivered));
}

#[test]
fn missed_notice_is_reconciled_once_on_open() {
    let mut rig = rig();
    // APNs rejects permanently (e.g. device token gone): the notice is dead, not lost.
    rig.stub.script.lock().unwrap().statuses = vec![410];
    rig.notifier
        .enqueue("phone", "evt-3", Kind::Approval, "t3", "b3", 0)
        .unwrap();
    assert_eq!(rig.notifier.outbox().state(1), Some(State::Dead));
    rig.notifier
        .enqueue("phone", "evt-4", Kind::Result, "t4", "b4", 10)
        .unwrap();
    assert_eq!(rig.notifier.outbox().state(2), Some(State::Delivered));
    // The phone saw only #2 by push (cursor 0 would be wrong; it saw 2 but missed 1).
    let got = rig.notifier.reconcile("phone", 0, 20).unwrap();
    assert_eq!(got.iter().map(|n| n.id).collect::<Vec<_>>(), vec![1, 2]);
    assert_eq!(got[0].title, "t3");
    // Second open returns nothing: each notice is reconciled once.
    assert!(rig.notifier.reconcile("phone", 0, 30).unwrap().is_empty());
    // Other devices are not affected.
    assert!(rig.notifier.reconcile("other", 0, 30).unwrap().is_empty());
}

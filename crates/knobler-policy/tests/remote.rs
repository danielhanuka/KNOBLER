//! SEC-06 and NET-01 drills for the off-LAN link.
//!
//! Two local processes stand in for the Mac and the phone. Loopback is an
//! approved LAN, so the relay path is the off-LAN stand-in: the daemon still
//! requires `device.off_lan`, and approval plaintext is inside AES-GCM.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use knobler_policy::pairing::{
    ApprovalProof, DaemonIdentity, PairError, PairingRegistry, PhoneIdentity, PinnedPeer,
    connect_mutual,
};
use knobler_policy::remote::RemoteError;
use knobler_policy::remote::{
    DaemonClock, DialPlan, DirectListener, HostedRelay, LinkEvent, MacCmd, MacServe,
    PLAINTEXT_MARKER, PathKind, PhoneSession, PlanBinding, RelayService, RunGate, serve_direct,
    serve_relay, unix_now,
};
use knobler_store::Store;

const PROJECT: &str = "remote-link";
const PLAN: [u8; 32] = [9u8; 32];

struct Held {
    _dir: tempfile::TempDir,
    mac: DaemonIdentity,
    phone_id: String,
    registry: PairingRegistry,
    store: Store,
    gate: RunGate,
    rx: std::sync::mpsc::Receiver<MacCmd>,
    not_after: u64,
}

struct Ready {
    phone: PhoneIdentity,
    trust: u64,
    mac_id: String,
    mac_public: [u8; 32],
    held: Held,
}

fn ready(off_lan: bool) -> (Ready, std::sync::mpsc::Sender<MacCmd>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut store = Store::open(dir.path()).expect("store");
    let mut registry = PairingRegistry::open(PROJECT).expect("registry");
    let mac = DaemonIdentity::generate("mac").expect("mac");
    let phone = PhoneIdentity::generate("iphone").expect("phone");
    let now = unix_now();
    let trust = now + 3_600;
    let offer = registry.issue_code(&mac, now, now + 60).expect("code");
    let request = phone.pairing_request(&offer).expect("request");
    let confirm = registry
        .complete(
            &mut store,
            &mac,
            &request,
            now,
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            trust,
            "pair-remote",
        )
        .expect("complete");
    phone.verify_confirm(&offer, &confirm).expect("confirm");
    if off_lan {
        registry
            .allow_off_lan(&mut store, phone.id(), now, "offlan-remote")
            .expect("off-lan");
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let ready = Ready {
        mac_id: mac.id().to_owned(),
        mac_public: mac.public(),
        trust,
        phone,
        held: Held {
            mac,
            phone_id: confirm.device_id,
            registry,
            store,
            gate: RunGate::new(),
            rx,
            not_after: trust,
            _dir: dir,
        },
    };
    (ready, tx)
}

fn duty(held: &mut Held) -> MacServe<'_> {
    MacServe {
        mac: &held.mac,
        phone_id: &held.phone_id,
        registry: &mut held.registry,
        store: &mut held.store,
        clock: DaemonClock::System,
        plan: PlanBinding {
            digest: PLAN,
            revision: 1,
        },
        gate: &held.gate,
        commands: &held.rx,
        max_messages: 8,
        not_after: held.not_after,
    }
}

fn pin(public: [u8; 32], trust: u64, off_lan: bool) -> PinnedPeer {
    PinnedPeer {
        public,
        trust_expires_at: trust,
        off_lan,
    }
}

fn loopback() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
}

fn host(mac: [u8; 32], phone: [u8; 32], trust: u64) -> HostedRelay {
    HostedRelay::bind(loopback(), mac, phone, trust).expect("relay")
}

fn closed_port() -> SocketAddr {
    let listener = TcpListener::bind(loopback()).expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    addr
}

fn marker_payload() -> Vec<u8> {
    let mut payload = PLAINTEXT_MARKER.to_vec();
    payload.extend_from_slice(PLAINTEXT_MARKER);
    payload
}

fn approval(phone: &PhoneIdentity, digest: [u8; 32]) -> ApprovalProof {
    phone
        .sign_approval(digest, 1, unix_now() + 60, true)
        .expect("biometric")
}

fn expect_pair<T>(result: Result<T, RemoteError>, want: PairError) {
    match result {
        Err(RemoteError::Pair(got)) => assert_eq!(got, want),
        Err(other) => panic!("expected {want:?}, got {other}"),
        Ok(_) => panic!("expected {want:?}, got success"),
    }
}

fn names(events: &[LinkEvent]) -> Vec<&'static str> {
    events
        .iter()
        .map(|event| match event {
            LinkEvent::Marker => "marker",
            LinkEvent::Approved { .. } => "approved",
            LinkEvent::Stopped => "stopped",
        })
        .collect()
}

fn mac_seen(relay: &HostedRelay, mac: [u8; 32]) -> usize {
    relay
        .authenticated_peers()
        .iter()
        .filter(|key| **key == mac)
        .count()
}

fn wait_mac(relay: &HostedRelay, mac: [u8; 32], before: usize) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        if mac_seen(relay, mac) >= before + 2 {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("mac did not attach to the relay");
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn direct_listener_refuses_unauthenticated_public_bind() {
    let unspecified = DirectListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)), false);
    assert_eq!(unspecified.err(), Some(RemoteError::PublicBind));
    let v6 = DirectListener::bind(SocketAddr::from((std::net::Ipv6Addr::UNSPECIFIED, 0)), true);
    assert_eq!(v6.err(), Some(RemoteError::PublicBind));
    let multicast = DirectListener::bind(SocketAddr::from((Ipv4Addr::new(224, 0, 0, 1), 0)), true);
    assert_eq!(multicast.err(), Some(RemoteError::PublicBind));
    let public = DirectListener::bind(SocketAddr::from((Ipv4Addr::new(203, 0, 113, 9), 9)), false);
    assert_eq!(
        public.err(),
        Some(RemoteError::Pair(PairError::OffLanDenied))
    );
    let lan = DirectListener::bind(loopback(), false).expect("loopback is LAN");
    assert!(lan.local_addr().expect("addr").ip().is_loopback());
}

#[test]
fn relay_drops_unauthenticated_bytes() {
    let mac = DaemonIdentity::generate("mac").expect("mac");
    let phone = PhoneIdentity::generate("iphone").expect("phone");
    let trust = unix_now() + 3_600;
    let relay = host(mac.public(), phone.device_public(), trust);
    let mut tcp = TcpStream::connect(relay.local_addr()).expect("tcp");
    tcp.set_read_timeout(Some(Duration::from_millis(300)))
        .expect("timeout");
    tcp.write_all(PLAINTEXT_MARKER).expect("write");
    let mut echoed = [0u8; 64];
    let got = tcp.read(&mut echoed).unwrap_or(0);
    assert!(!contains(&echoed[..got], PLAINTEXT_MARKER));
    thread::sleep(Duration::from_millis(100));
    assert!(
        relay.forwarded().is_empty(),
        "unauthenticated bytes were copied"
    );
    assert!(relay.authenticated_peers().is_empty());

    let stranger = PhoneIdentity::generate("stranger").expect("stranger");
    let tls = stranger.tls(trust).expect("tls");
    assert!(connect_mutual(relay.local_addr(), &tls, &relay.pin()).is_err());
    assert!(
        !relay
            .authenticated_peers()
            .iter()
            .any(|key| *key == stranger.device_public())
    );
    assert!(relay.forwarded().is_empty());

    let open = HostedRelay::bind(
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        mac.public(),
        phone.device_public(),
        trust,
    )
    .expect("authenticated relay may bind an unspecified address");
    assert!(open.local_addr().ip().is_unspecified());
    drop(open);
}

#[test]
fn direct_path_is_chosen_when_both_are_configured() {
    let (ready, _tx) = ready(true);
    let listener = DirectListener::bind(loopback(), false).expect("listen");
    let addr = listener.local_addr().expect("addr");
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let plan = DialPlan {
        direct: Some(addr),
        relay: Some(RelayService::from_relay(&relay)),
        not_after: ready.trust,
    };
    let gate = ready.held.gate.clone();
    let worker = thread::spawn({
        let gate = gate.clone();
        move || {
            let start = Instant::now();
            while !gate.is_stopped() && start.elapsed() < Duration::from_secs(8) {
                thread::sleep(Duration::from_millis(5));
            }
            gate.is_stopped()
        }
    });
    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let mac_public = ready.mac_public;
    let events = thread::scope(|scope| {
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_direct(&listener, &mut duty)
        });
        let mut session =
            PhoneSession::connect(&phone, &mac_id, &pin(mac_public, trust, true), &plan)
                .expect("connect");
        assert_eq!(session.path(), PathKind::Direct);
        session
            .send_payload(&marker_payload(), unix_now())
            .expect("marker");
        session
            .approve(&approval(&phone, PLAN), unix_now())
            .expect("approve");
        session.stop(unix_now()).expect("stop");
        mac.join().expect("mac thread")
    });
    let events = events.expect("direct session");
    assert_eq!(names(&events), ["marker", "approved", "stopped"]);
    assert!(matches!(
        events[1],
        LinkEvent::Approved {
            digest: PLAN,
            revision: 1
        }
    ));
    assert!(worker.join().expect("worker"));
    assert!(gate.is_stopped());
    assert!(
        relay.forwarded().is_empty(),
        "direct path must not use the relay"
    );
}

#[test]
fn relay_carries_approval_and_stop_as_ciphertext() {
    let (ready, _tx) = ready(true);
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let closed = closed_port();
    let service = RelayService::from_relay(&relay);
    let plan = DialPlan {
        direct: Some(closed),
        relay: Some(service.clone()),
        not_after: ready.trust,
    };
    let gate = ready.held.gate.clone();
    let mac_public = ready.mac_public;
    let phone_public = ready.phone.device_public();
    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let events = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            let result = serve_relay(&service, &mut duty);
            let audit = held.store.audit_verify().expect("audit");
            (result, audit)
        });
        wait_mac(&relay, mac_public, attached);
        let mut session =
            PhoneSession::connect(&phone, &mac_id, &pin(mac_public, trust, true), &plan)
                .expect("relay fallback");
        assert_eq!(session.path(), PathKind::Relay);
        session
            .send_payload(&marker_payload(), unix_now())
            .expect("marker");
        session
            .approve(&approval(&phone, PLAN), unix_now())
            .expect("approve");
        session.stop(unix_now()).expect("stop");
        mac.join().expect("mac thread")
    });
    let (events, audit) = events;
    let events = events.expect("relay session");
    assert_eq!(names(&events), ["marker", "approved", "stopped"]);
    assert!(gate.is_stopped());
    assert!(audit > 0);
    let tap = relay.forwarded();
    assert!(
        contains(&tap, &phone_public),
        "capture missing the phone key"
    );
    assert!(
        !contains(&tap, PLAINTEXT_MARKER),
        "relay operator saw the plaintext marker"
    );
}

#[test]
fn off_lan_requires_an_owner_decision() {
    let (ready, _tx) = ready(false);
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let service = RelayService::from_relay(&relay);
    let refused = PhoneSession::connect(
        &ready.phone,
        &ready.mac_id,
        &pin(ready.mac_public, ready.trust, false),
        &DialPlan {
            direct: None,
            relay: Some(service.clone()),
            not_after: ready.trust,
        },
    );
    expect_pair(refused, PairError::OffLanDenied);
    assert!(relay.authenticated_peers().is_empty());

    let closed = closed_port();
    let missed = PhoneSession::connect(
        &ready.phone,
        &ready.mac_id,
        &pin(ready.mac_public, ready.trust, false),
        &DialPlan {
            direct: Some(closed),
            relay: Some(service.clone()),
            not_after: ready.trust,
        },
    );
    assert_eq!(missed.err(), Some(RemoteError::Unreachable));
    assert!(relay.authenticated_peers().is_empty());

    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let mac_public = ready.mac_public;
    let lied = pin(mac_public, trust, true);
    let denied = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let phone_err = PhoneSession::open_relay(&phone, &mac_id, &lied, &service, trust);
        let mac_err = mac.join().expect("mac thread");
        (phone_err, mac_err)
    });
    expect_pair(denied.0, PairError::OffLanDenied);
    match denied.1 {
        Err(RemoteError::Pair(PairError::OffLanDenied)) => {}
        other => panic!("mac should refuse off-LAN, got {other:?}"),
    }

    held.registry
        .allow_off_lan(&mut held.store, phone.id(), unix_now(), "offlan-after-deny")
        .expect("owner allows off-LAN");
    let service = RelayService::from_relay(&relay);
    let allowed = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let mut session =
            PhoneSession::open_relay(&phone, &mac_id, &lied, &service, trust).expect("allowed");
        session
            .send_payload(&marker_payload(), unix_now())
            .expect("marker");
        mac.join().expect("mac thread")
    });
    assert_eq!(names(&allowed.expect("session")), ["marker"]);
}

#[test]
fn stolen_phone_revoke_fails_closed() {
    let (ready, tx) = ready(true);
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let service = RelayService::from_relay(&relay);
    let mac_public = ready.mac_public;
    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let pin = pin(mac_public, trust, true);
    let events = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let mut session =
            PhoneSession::open_relay(&phone, &mac_id, &pin, &service, trust).expect("open");
        session
            .send_payload(&marker_payload(), unix_now())
            .expect("marker");
        thread::sleep(Duration::from_millis(30));
        tx.send(MacCmd::Revoke).expect("revoke command");
        let stolen = session.approve(&approval(&phone, PLAN), unix_now());
        let events = mac.join().expect("mac thread");
        (stolen, events)
    });
    expect_pair(events.0, PairError::Revoked);
    match events.1 {
        Err(RemoteError::Pair(PairError::Revoked)) => {}
        other => panic!("mac should close on revoke before the approval, got {other:?}"),
    }

    let denied = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let err = PhoneSession::open_relay(&phone, &mac_id, &pin, &service, trust);
        let mac_err = mac.join().expect("mac thread");
        (err, mac_err)
    });
    expect_pair(denied.0, PairError::Revoked);
    match denied.1 {
        Err(RemoteError::Pair(PairError::Revoked)) => {}
        other => panic!("revoked hello should fail before a command, got {other:?}"),
    }

    let before = relay.forwarded().len();
    relay.revoke_peer(&phone.device_public());
    let tls = phone.tls(trust).expect("tls");
    assert!(connect_mutual(relay.local_addr(), &tls, &relay.pin()).is_err());
    assert_eq!(relay.forwarded().len(), before);
}

#[test]
fn relay_rejects_a_role_claimed_by_the_wrong_device() {
    let mac = DaemonIdentity::generate("mac").expect("mac");
    let phone = PhoneIdentity::generate("iphone").expect("phone");
    let trust = unix_now() + 3_600;
    let relay = host(mac.public(), phone.device_public(), trust);

    let phone_tls = phone.tls(trust).expect("phone tls");
    let mut as_phone = connect_mutual(relay.local_addr(), &phone_tls, &relay.pin()).expect("phone");
    as_phone
        .write_frame(b"MS")
        .expect("phone claims the Mac slot");
    assert!(as_phone.read_frame().is_err());

    let mac_tls = mac.tls(trust).expect("mac tls");
    let mut as_mac = connect_mutual(relay.local_addr(), &mac_tls, &relay.pin()).expect("mac");
    as_mac
        .write_frame(b"PS")
        .expect("Mac claims the phone slot");
    assert!(as_mac.read_frame().is_err());

    thread::sleep(Duration::from_millis(150));
    assert!(
        relay.authenticated_peers().is_empty(),
        "a mismatched role was admitted"
    );
    assert!(relay.forwarded().is_empty());
}

#[test]
fn expired_trust_fails_closed() {
    let (ready, _tx) = ready(true);
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let service = RelayService::from_relay(&relay);
    let mac_public = ready.mac_public;
    let gate = ready.held.gate.clone();
    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let peer = pin(mac_public, trust, true);
    let denied = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            duty.clock = DaemonClock::Fixed(trust);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let err = PhoneSession::open_relay(&phone, &mac_id, &peer, &service, trust);
        let mac_err = mac.join().expect("mac thread");
        (err, mac_err)
    });
    expect_pair(denied.0, PairError::Expired);
    match denied.1 {
        Err(RemoteError::Pair(PairError::Expired)) => {}
        other => panic!("mac should refuse an expired device before a command, got {other:?}"),
    }
    assert!(!gate.is_stopped());
}

#[test]
fn replayed_message_and_ciphertext_fail() {
    let (ready, _tx) = ready(true);
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let service = RelayService::from_relay(&relay);
    let mac_public = ready.mac_public;
    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let proof = approval(&phone, PLAN);
    let events = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let mut session = PhoneSession::open_relay(
            &phone,
            &mac_id,
            &pin(mac_public, trust, true),
            &service,
            trust,
        )
        .expect("open");
        session.approve(&proof, unix_now()).expect("approve");
        let replay = session.replay_message();
        let sealed = session.replay_ciphertext();
        let events = mac.join().expect("mac thread");
        (replay, sealed, events)
    });
    expect_pair(events.0, PairError::Replayed);
    assert_eq!(events.1.err(), Some(RemoteError::Rejected));
    let events = events.2.expect("session");
    assert_eq!(names(&events), ["approved"]);
}

#[test]
fn approval_spoofing_fails() {
    let (ready, _tx) = ready(true);
    let relay = host(ready.mac_public, ready.phone.device_public(), ready.trust);
    let service = RelayService::from_relay(&relay);
    let mac_public = ready.mac_public;
    let mut held = ready.held;
    let phone = ready.phone;
    let trust = ready.trust;
    let mac_id = ready.mac_id;
    let events = thread::scope(|scope| {
        let attached = mac_seen(&relay, mac_public);
        let mac = scope.spawn(|| {
            let mut duty = duty(&mut held);
            serve_relay(&service, &mut duty)
        });
        wait_mac(&relay, mac_public, attached);
        let mut session = PhoneSession::open_relay(
            &phone,
            &mac_id,
            &pin(mac_public, trust, true),
            &service,
            trust,
        )
        .expect("open");
        let exp = unix_now() + 60;
        let no_biometric = ApprovalProof {
            plan_digest: PLAN,
            revision: 1,
            expires_at: exp,
            device_id: phone.id().to_owned(),
            biometric: false,
            signature: None,
        };
        expect_pair(
            session.approve(&no_biometric, unix_now()),
            PairError::BiometricRequired,
        );
        let bytes = phone.approval_signing_bytes(PLAN, 1, exp);
        let device_sig = phone.sign_device(&bytes).expect("device sig");
        let spoof = ApprovalProof {
            plan_digest: PLAN,
            revision: 1,
            expires_at: exp,
            device_id: phone.id().to_owned(),
            biometric: true,
            signature: Some(device_sig),
        };
        expect_pair(session.approve(&spoof, unix_now()), PairError::BadSignature);
        let wrong = phone
            .sign_approval([7u8; 32], 1, exp, true)
            .expect("other plan");
        expect_pair(session.approve(&wrong, unix_now()), PairError::Stale);
        let unsigned = ApprovalProof {
            plan_digest: PLAN,
            revision: 1,
            expires_at: exp,
            device_id: phone.id().to_owned(),
            biometric: true,
            signature: None,
        };
        expect_pair(session.approve(&unsigned, unix_now()), PairError::Unsigned);
        let good = approval(&phone, PLAN);
        session.approve(&good, unix_now()).expect("real approval");
        expect_pair(session.approve(&good, unix_now()), PairError::Replayed);
        session.stop(unix_now()).expect("stop still works");
        mac.join().expect("mac thread")
    });
    assert_eq!(names(&events.expect("session")), ["approved", "stopped"]);
}

#[test]
fn two_processes_approve_and_stop_over_the_relay() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bin = env!("CARGO_BIN_EXE_knobler-policy");
    let mut mac = Command::new(bin)
        .args(["link-mac", dir.path().to_str().expect("utf8")])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("mac process");
    let mut phone = Command::new(bin)
        .args(["link-phone", dir.path().to_str().expect("utf8")])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("phone process");

    let mac_pub = wait_pub(&dir.path().join("mac.pub"));
    let phone_pub = wait_pub(&dir.path().join("phone.pub"));
    let trust = unix_now() + 3_600;
    let relay = host(mac_pub, phone_pub, trust);
    let body = format!(
        "{}\n{}\n{trust}\n",
        relay.local_addr(),
        hex(&relay.pin().public)
    );
    std::fs::write(dir.path().join("relay.info"), body).expect("relay.info");

    let (mac_status, mac_err) = finish(&mut mac);
    let (phone_status, phone_err) = finish(&mut phone);
    assert!(
        mac_status.success(),
        "link-mac exit {mac_status}, stderr: {mac_err}"
    );
    assert!(
        phone_status.success(),
        "link-phone exit {phone_status}, stderr: {phone_err}"
    );
    let result = std::fs::read_to_string(dir.path().join("result")).expect("result");
    assert_eq!(result, "marker\napproved\nstopped\n");
    let tap = relay.forwarded();
    assert!(contains(&tap, &phone_pub), "capture missing the phone key");
    assert!(
        !contains(&tap, PLAINTEXT_MARKER),
        "relay operator saw the plaintext marker"
    );
}

fn wait_pub(path: &std::path::Path) -> [u8; 32] {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Some(line) = text.lines().nth(1) {
                if let Some(key) = unhex(line) {
                    return key;
                }
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("missing public key file");
}

fn finish(child: &mut std::process::Child) -> (std::process::ExitStatus, String) {
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() > Duration::from_secs(20) => {
                let _ = child.kill();
                break child.wait().expect("kill wait");
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(err) => panic!("wait failed: {err}"),
        }
    };
    let mut err = String::new();
    if let Some(pipe) = child.stderr.as_mut() {
        let _ = pipe.read_to_string(&mut err);
    }
    (status, err)
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_val(bytes[i * 2])?;
        let lo = hex_val(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

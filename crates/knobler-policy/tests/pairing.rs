//! SEC-06 and SEC-12: pairing, revocation, replay, and Secure Enclave approvals.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use knobler_policy::pairing::{
    ApprovalProof, DaemonIdentity, DeviceMessage, PairError, PairingRegistry, PhoneIdentity,
    PinnedPeer, accept_mutual, bind_approved_lan, connect_mutual, is_approved_lan,
};
use knobler_store::Store;

const PROJECT: &str = "proj-a";
const NOW: u64 = 1_700_000_000;
const LAN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
const OFF_LAN: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9));

struct Pairing {
    mac: DaemonIdentity,
    phone: PhoneIdentity,
    trust_expires_at: u64,
}

fn open() -> (tempfile::TempDir, Store, PairingRegistry) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(dir.path()).expect("store");
    let registry = PairingRegistry::open(PROJECT).expect("registry");
    (dir, store, registry)
}

fn identities() -> Pairing {
    Pairing {
        mac: DaemonIdentity::generate("mac").expect("mac"),
        phone: PhoneIdentity::generate("iphone").expect("phone"),
        trust_expires_at: NOW + 3_600,
    }
}

fn pair(
    registry: &mut PairingRegistry,
    store: &mut Store,
    parties: &Pairing,
    now: u64,
    op: &str,
) -> knobler_policy::pairing::PairConfirm {
    let offer = registry
        .issue_code(&parties.mac, now, now + 60)
        .expect("code");
    let request = parties.phone.pairing_request(&offer).expect("request");
    let confirm = registry
        .complete(
            store,
            &parties.mac,
            &request,
            now,
            LAN,
            parties.trust_expires_at,
            op,
        )
        .expect("complete");
    parties
        .phone
        .verify_confirm(&offer, &confirm)
        .expect("phone verifies mac");
    confirm
}

fn message(parties: &Pairing, seq: u64, sent_at: u64, payload: &[u8]) -> DeviceMessage {
    parties
        .phone
        .sign_message(parties.mac.id(), seq, sent_at, payload)
        .expect("sign")
}

#[test]
fn revoked_device_requests_fail() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    pair(&mut registry, &mut store, &parties, NOW, "pair-iphone");
    registry
        .accept_message(
            &mut store,
            &message(&parties, 1, NOW, b"status"),
            NOW,
            LAN,
            "msg-1",
        )
        .expect("live device");
    registry
        .revoke(&mut store, "iphone", NOW, "revoke-iphone")
        .expect("revoke");

    let request = registry.accept_message(
        &mut store,
        &message(&parties, 2, NOW, b"after-revoke"),
        NOW,
        LAN,
        "msg-2",
    );
    assert_eq!(request, Err(PairError::Revoked));

    let proof = parties
        .phone
        .sign_approval([9; 32], 1, NOW + 30, true)
        .expect("biometric signature");
    let approval = registry.verify_approval(&mut store, &proof, [9; 32], 1, NOW, "ap-revoked");
    assert_eq!(approval, Err(PairError::Revoked));
    assert_eq!(store.audit_verify().expect("audit"), 3);
}

#[test]
fn replayed_message_fails() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    pair(&mut registry, &mut store, &parties, NOW, "pair-replay");
    let first = message(&parties, 1, NOW, b"once");
    registry
        .accept_message(&mut store, &first, NOW, LAN, "msg-once")
        .expect("first");
    let replay = registry.accept_message(&mut store, &first, NOW, LAN, "msg-once-again");
    assert_eq!(replay, Err(PairError::Replayed));

    let retry = registry.accept_message(&mut store, &first, NOW, LAN, "msg-once");
    assert_eq!(retry, Ok(()));

    let gap = registry.accept_message(
        &mut store,
        &message(&parties, 3, NOW, b"skip"),
        NOW,
        LAN,
        "msg-gap",
    );
    assert_eq!(gap, Err(PairError::Replayed));

    let stale = registry.accept_message(
        &mut store,
        &message(&parties, 2, NOW - 121, b"old"),
        NOW,
        LAN,
        "msg-old",
    );
    assert_eq!(stale, Err(PairError::TimestampExpired));

    registry
        .accept_message(
            &mut store,
            &message(&parties, 2, NOW, b"next"),
            NOW,
            LAN,
            "msg-next",
        )
        .expect("next sequence");
}

#[test]
fn replay_survives_a_new_registry() {
    let (dir, mut store, mut registry) = open();
    let parties = identities();
    pair(&mut registry, &mut store, &parties, NOW, "pair-restart");
    registry
        .accept_message(
            &mut store,
            &message(&parties, 1, NOW, b"saved"),
            NOW,
            LAN,
            "msg-saved",
        )
        .expect("saved");
    drop(registry);
    drop(store);
    let mut store = Store::open(dir.path()).expect("reopen");
    let mut registry = PairingRegistry::open(PROJECT).expect("registry");
    let replay = registry.accept_message(
        &mut store,
        &message(&parties, 1, NOW, b"saved"),
        NOW,
        LAN,
        "msg-saved-replay",
    );
    assert_eq!(replay, Err(PairError::Replayed));
    registry
        .accept_message(
            &mut store,
            &message(&parties, 2, NOW, b"continue"),
            NOW,
            LAN,
            "msg-continue",
        )
        .expect("sequence resumed");
}

#[test]
fn pairing_code_expires() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    let refused = registry.issue_code(&parties.mac, NOW, NOW + 181);
    assert_eq!(refused.err(), Some(PairError::Invalid));

    let offer = registry
        .issue_code(&parties.mac, NOW, NOW + 60)
        .expect("code");
    let request = parties.phone.pairing_request(&offer).expect("request");
    let expired = registry.complete(
        &mut store,
        &parties.mac,
        &request,
        NOW + 60,
        LAN,
        parties.trust_expires_at,
        "pair-late",
    );
    assert_eq!(expired, Err(PairError::CodeExpired));

    let again = registry.complete(
        &mut store,
        &parties.mac,
        &request,
        NOW + 61,
        LAN,
        parties.trust_expires_at,
        "pair-later",
    );
    assert_eq!(again, Err(PairError::CodeUsed));

    let fresh = registry
        .issue_code(&parties.mac, NOW, NOW + 60)
        .expect("fresh code");
    let request = parties.phone.pairing_request(&fresh).expect("request");
    registry
        .complete(
            &mut store,
            &parties.mac,
            &request,
            NOW + 59,
            LAN,
            parties.trust_expires_at,
            "pair-in-time",
        )
        .expect("inside the window");
    let reused = registry.complete(
        &mut store,
        &parties.mac,
        &request,
        NOW + 59,
        LAN,
        parties.trust_expires_at,
        "pair-reuse",
    );
    assert_eq!(reused, Err(PairError::CodeUsed));

    let events = store.events_after(0, 20).expect("events");
    for event in &events {
        let payload = store.read_payload(&event.payload).expect("payload");
        assert!(
            !payload
                .windows(fresh.code.len())
                .any(|window| window == fresh.code.as_bytes()),
            "pairing code was journaled"
        );
    }
}

#[test]
fn stolen_phone_and_approval_spoofing_drills() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    let thief = PhoneIdentity::generate("thief").expect("thief");
    pair(&mut registry, &mut store, &parties, NOW, "pair-stolen");
    let digest = [4u8; 32];
    let honest = parties
        .phone
        .sign_approval(digest, 7, NOW + 50, true)
        .expect("honest approval");
    registry
        .verify_approval(&mut store, &honest, digest, 7, NOW, "ap-honest")
        .expect("honest");

    let forged_bytes = parties.phone.approval_signing_bytes(digest, 7, NOW + 50);
    let forged = ApprovalProof {
        plan_digest: digest,
        revision: 7,
        expires_at: NOW + 50,
        device_id: parties.phone.id().to_owned(),
        biometric: true,
        signature: Some(
            parties
                .phone
                .sign_device(&forged_bytes)
                .expect("device key"),
        ),
    };
    assert_eq!(
        registry.verify_approval(&mut store, &forged, digest, 7, NOW, "ap-forge"),
        Err(PairError::BadSignature)
    );

    let mut flipped = honest.clone();
    flipped.signature.as_mut().unwrap()[0] ^= 0xff;
    assert_eq!(
        registry.verify_approval(&mut store, &flipped, digest, 7, NOW, "ap-flip"),
        Err(PairError::BadSignature)
    );

    let other = thief
        .sign_approval(digest, 7, NOW + 50, true)
        .expect("other phone");
    let transplanted = ApprovalProof {
        device_id: parties.phone.id().to_owned(),
        ..other
    };
    assert_eq!(
        registry.verify_approval(&mut store, &transplanted, digest, 7, NOW, "ap-other"),
        Err(PairError::BadSignature)
    );

    let mut changed = parties
        .phone
        .sign_approval(digest, 7, NOW + 50, true)
        .expect("sign");
    changed.plan_digest = [5; 32];
    assert_eq!(
        registry.verify_approval(&mut store, &changed, digest, 7, NOW, "ap-digest"),
        Err(PairError::BadSignature)
    );
    changed.plan_digest = digest;
    changed.revision = 8;
    assert_eq!(
        registry.verify_approval(&mut store, &changed, digest, 8, NOW, "ap-rev"),
        Err(PairError::BadSignature)
    );

    let stale = parties
        .phone
        .sign_approval(digest, 6, NOW + 50, true)
        .expect("old revision");
    assert_eq!(
        registry.verify_approval(&mut store, &stale, digest, 7, NOW, "ap-stale"),
        Err(PairError::Stale)
    );

    registry
        .revoke(&mut store, "iphone", NOW, "revoke-stolen")
        .expect("owner revokes the stolen phone");
    let still_signed = parties
        .phone
        .sign_message(parties.mac.id(), 1, NOW, b"from-stolen-phone")
        .expect("thief still holds the key");
    assert_eq!(
        registry.accept_message(&mut store, &still_signed, NOW, LAN, "msg-stolen"),
        Err(PairError::Revoked)
    );
    let still_approved = parties
        .phone
        .sign_approval(digest, 7, NOW + 50, true)
        .expect("thief can still touch the sensor locally");
    assert_eq!(
        registry.verify_approval(&mut store, &still_approved, digest, 7, NOW, "ap-stolen"),
        Err(PairError::Revoked)
    );
}

#[test]
fn unsigned_replayed_and_expired_approvals_are_rejected() {
    let (dir, mut store, mut registry) = open();
    let parties = identities();
    pair(&mut registry, &mut store, &parties, NOW, "pair-ap");
    let digest = [2u8; 32];

    let unsigned = ApprovalProof {
        plan_digest: digest,
        revision: 3,
        expires_at: NOW + 20,
        device_id: parties.phone.id().to_owned(),
        biometric: true,
        signature: None,
    };
    assert_eq!(
        registry.verify_approval(&mut store, &unsigned, digest, 3, NOW, "ap-unsigned"),
        Err(PairError::Unsigned)
    );

    let proof = parties
        .phone
        .sign_approval(digest, 3, NOW + 20, true)
        .expect("signed");
    registry
        .verify_approval(&mut store, &proof, digest, 3, NOW, "ap-ok")
        .expect("first use");
    assert_eq!(
        registry.verify_approval(&mut store, &proof, digest, 3, NOW, "ap-replay"),
        Err(PairError::Replayed)
    );

    drop(registry);
    drop(store);
    let mut store = Store::open(dir.path()).expect("reopen");
    let mut registry = PairingRegistry::open(PROJECT).expect("registry");
    assert_eq!(
        registry.verify_approval(&mut store, &proof, digest, 3, NOW, "ap-replay-disk"),
        Err(PairError::Replayed)
    );

    let expired = parties
        .phone
        .sign_approval(digest, 3, NOW, true)
        .expect("expires now");
    assert_eq!(
        registry.verify_approval(&mut store, &expired, digest, 3, NOW, "ap-expired"),
        Err(PairError::Expired)
    );
    let boundary = parties
        .phone
        .sign_approval(digest, 3, NOW + 1, true)
        .expect("one second");
    assert_eq!(
        registry.verify_approval(&mut store, &boundary, digest, 3, NOW + 1, "ap-boundary"),
        Err(PairError::Expired)
    );
}

#[test]
fn approval_without_biometric_fails() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    pair(&mut registry, &mut store, &parties, NOW, "pair-bio");
    let refused = parties.phone.sign_approval([1; 32], 1, NOW + 10, false);
    assert_eq!(refused, Err(PairError::BiometricRequired));

    let signed = parties
        .phone
        .sign_approval([1; 32], 1, NOW + 10, true)
        .expect("with biometric");
    let without = ApprovalProof {
        biometric: false,
        ..signed
    };
    assert_eq!(
        registry.verify_approval(&mut store, &without, [1; 32], 1, NOW, "ap-nobio"),
        Err(PairError::BiometricRequired)
    );
}

#[test]
fn off_lan_requires_an_explicit_owner_decision() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    let offer = registry
        .issue_code(&parties.mac, NOW, NOW + 30)
        .expect("code");
    let request = parties.phone.pairing_request(&offer).expect("request");
    let remote = registry.complete(
        &mut store,
        &parties.mac,
        &request,
        NOW,
        OFF_LAN,
        parties.trust_expires_at,
        "pair-remote",
    );
    assert_eq!(remote, Err(PairError::OffLanDenied));
    registry
        .complete(
            &mut store,
            &parties.mac,
            &request,
            NOW,
            LAN,
            parties.trust_expires_at,
            "pair-lan",
        )
        .expect("lan pairing still works");

    let msg = message(&parties, 1, NOW, b"cellular");
    assert_eq!(
        registry.accept_message(&mut store, &msg, NOW, OFF_LAN, "msg-cellular"),
        Err(PairError::OffLanDenied)
    );
    registry
        .allow_off_lan(&mut store, "iphone", NOW, "allow-off-lan")
        .expect("owner allows off-LAN");
    registry
        .accept_message(&mut store, &msg, NOW, OFF_LAN, "msg-cellular")
        .expect("allowed");

    assert!(is_approved_lan(LAN));
    assert!(is_approved_lan(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    assert!(is_approved_lan(IpAddr::V4(Ipv4Addr::new(10, 1, 2, 3))));
    assert!(is_approved_lan(IpAddr::V4(Ipv4Addr::new(172, 16, 0, 1))));
    assert!(is_approved_lan(IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1))));
    assert!(is_approved_lan(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    assert!(is_approved_lan(IpAddr::V6("fc00::1".parse().unwrap())));
    assert!(is_approved_lan(IpAddr::V6("fe80::1".parse().unwrap())));
    assert!(is_approved_lan(IpAddr::V6(
        Ipv4Addr::new(192, 168, 0, 1).to_ipv6_mapped()
    )));
    assert!(!is_approved_lan(OFF_LAN));
    assert!(!is_approved_lan(IpAddr::V4(Ipv4Addr::UNSPECIFIED)));
    assert!(!is_approved_lan(IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1))));
    assert!(!is_approved_lan(IpAddr::V4(Ipv4Addr::new(172, 32, 0, 1))));
    assert!(!is_approved_lan(IpAddr::V6("2001:db8::1".parse().unwrap())));
    assert!(!is_approved_lan(IpAddr::V6(
        Ipv4Addr::new(8, 8, 8, 8).to_ipv6_mapped()
    )));

    let public: SocketAddr = "8.8.8.8:1".parse().unwrap();
    assert_eq!(
        bind_approved_lan(public).err(),
        Some(PairError::OffLanDenied)
    );
    let any: SocketAddr = "0.0.0.0:1".parse().unwrap();
    assert_eq!(bind_approved_lan(any).err(), Some(PairError::OffLanDenied));
}

#[test]
fn mutual_confirmation_rejects_a_forged_mac() {
    let (_dir, mut store, mut registry) = open();
    let parties = identities();
    let imposter = DaemonIdentity::generate("imposter").expect("imposter");
    let offer = registry
        .issue_code(&parties.mac, NOW, NOW + 60)
        .expect("code");
    let mut request = parties.phone.pairing_request(&offer).expect("request");
    request.se_public = [9; 32];
    assert_eq!(
        registry
            .complete(
                &mut store,
                &parties.mac,
                &request,
                NOW,
                LAN,
                parties.trust_expires_at,
                "pair-tampered",
            )
            .err(),
        Some(PairError::BadSignature)
    );
    let request = parties.phone.pairing_request(&offer).expect("request");
    let mut confirm = registry
        .complete(
            &mut store,
            &parties.mac,
            &request,
            NOW,
            LAN,
            parties.trust_expires_at,
            "pair-real",
        )
        .expect("complete");
    confirm.signature[0] ^= 0xff;
    assert_eq!(
        parties.phone.verify_confirm(&offer, &confirm),
        Err(PairError::BadSignature)
    );
    confirm.signature[0] ^= 0xff;
    confirm.mac_public = imposter.public();
    assert_eq!(
        parties.phone.verify_confirm(&offer, &confirm),
        Err(PairError::BadSignature)
    );
}

#[test]
fn tls_on_the_approved_lan_pins_device_keys() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let (_dir, mut store, mut registry) = open();
    let parties = Pairing {
        mac: DaemonIdentity::generate("mac").expect("mac"),
        phone: PhoneIdentity::generate("iphone").expect("phone"),
        trust_expires_at: now + 3_600,
    };
    let offer = registry
        .issue_code(&parties.mac, now, now + 60)
        .expect("code");
    let request = parties.phone.pairing_request(&offer).expect("request");
    let confirm = registry
        .complete(
            &mut store,
            &parties.mac,
            &request,
            now,
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            parties.trust_expires_at,
            "pair-tls",
        )
        .expect("pair");
    parties
        .phone
        .verify_confirm(&offer, &confirm)
        .expect("mutual");

    let listener = bind_approved_lan("127.0.0.1:0".parse().unwrap()).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let mac_tls = parties.mac.tls(parties.trust_expires_at).expect("mac cert");
    let phone_tls = parties
        .phone
        .tls(parties.trust_expires_at)
        .expect("phone cert");
    let peers = registry.pinned_peers(&store, now).expect("peers");
    assert_eq!(peers.len(), 1);
    let mac_pin = PinnedPeer {
        public: parties.mac.public(),
        trust_expires_at: parties.trust_expires_at,
        off_lan: false,
    };
    let body = message(&parties, 1, now, b"over-tls").encode();
    let server_peers = peers.clone();
    let server_tls = parties.mac.tls(parties.trust_expires_at).expect("mac cert");
    let server = thread::spawn(move || {
        let mut conn = accept_mutual(&listener, &server_tls, &server_peers).expect("accept");
        let frame = conn.read_frame().expect("frame");
        conn.write_frame(b"ok").expect("ack");
        (conn.peer_public, frame)
    });
    let mut client = connect_mutual(addr, &phone_tls, &mac_pin).expect("connect");
    assert_eq!(client.peer_public, parties.mac.public());
    client.write_frame(&body).expect("write");
    assert_eq!(client.read_frame().expect("ack"), b"ok");
    let (peer_public, frame) = server.join().expect("server");
    assert_eq!(peer_public, parties.phone.device_public());
    let decoded = DeviceMessage::decode(&frame).expect("decode");
    registry
        .accept_message(&mut store, &decoded, now, client.peer_addr.ip(), "msg-tls")
        .expect("accepted inside tls");
    assert_eq!(
        registry.accept_message(&mut store, &decoded, now, LAN, "msg-tls-replay"),
        Err(PairError::Replayed)
    );

    registry
        .revoke(&mut store, "iphone", now, "revoke-tls")
        .expect("revoke");
    let peers = registry.pinned_peers(&store, now).expect("no peers");
    assert!(peers.is_empty());
    let listener = bind_approved_lan("127.0.0.1:0".parse().unwrap()).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let phone_tls = parties
        .phone
        .tls(parties.trust_expires_at)
        .expect("phone cert");
    let mac_tls = mac_tls;
    let server = thread::spawn(move || accept_mutual(&listener, &mac_tls, &peers));
    let client = connect_mutual(addr, &phone_tls, &mac_pin);
    assert!(client.is_err(), "revoked device completed tls");
    assert!(
        server.join().expect("join").is_err(),
        "listener accepted a revoked device"
    );
}

#[test]
fn re_pair_list_keeps_live_devices_only() {
    let (_dir, mut store, mut registry) = open();
    let mac = DaemonIdentity::generate("mac").expect("mac");
    let iphone = PhoneIdentity::generate("iphone").expect("iphone");
    let old = PhoneIdentity::generate("old-mac").expect("old");
    for (phone, op) in [(&iphone, "pair-iphone"), (&old, "pair-old")] {
        let offer = registry.issue_code(&mac, NOW, NOW + 60).expect("code");
        let request = phone.pairing_request(&offer).expect("request");
        registry
            .complete(&mut store, &mac, &request, NOW, LAN, NOW + 3_600, op)
            .expect("pair");
    }
    registry
        .revoke(&mut store, "old-mac", NOW, "revoke-old")
        .expect("revoke");
    let inventory = store.inventory().expect("inventory");
    assert!(inventory.re_pair.iter().any(|item| item == "device:iphone"));
    assert!(
        !inventory
            .re_pair
            .iter()
            .any(|item| item == "device:old-mac")
    );
    assert!(inventory.re_pair.iter().any(|item| item == "device-keys"));
}

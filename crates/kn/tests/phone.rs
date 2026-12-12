//! T109 acceptance: the phone-facing listener. A test peer pairs over mutual
//! TLS 1.3 (driven by `kn device pair`), reads the same plan revision and
//! status as a local client, sends a revision-bound approve and a STOP, and is
//! refused and closed after `kn device revoke`. A replayed sequence number is
//! refused, two devices approving one revision yield one dispatch, and the
//! listener never binds a non-approved address.

use std::{
    io::{BufRead, BufReader},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Barrier},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use knobler_policy::pairing::{IssuedOffer, PhoneIdentity};
use knobler_proto::{Object, Value, Wire};
use knoblerd::{
    Client,
    phone::{Answer, PhoneSession, pair, unhex},
};

const KN: &str = env!("CARGO_BIN_EXE_kn");
const PROJECT: &str = "phone-p";

fn knoblerd() -> PathBuf {
    let path = Path::new(KN).with_file_name("knoblerd");
    assert!(
        path.exists(),
        "build the daemon first: cargo build -p knoblerd"
    );
    path
}

struct Daemon {
    child: Child,
    lan: Vec<SocketAddr>,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(root: &Path, lan: &[&str]) -> Daemon {
    let mut command = Command::new(knoblerd());
    command.arg("--root").arg(root).args(["--port", "0"]);
    for address in lan {
        command.args(["--lan", address]);
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let ready = Value::parse(ready.trim()).expect("ready line");
    let lan = match ready.as_object().unwrap().get("lan") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| String::decode(item).unwrap().parse().unwrap())
            .collect(),
        _ => Vec::new(),
    };
    Daemon { child, lan }
}

fn kn(root: &Path, args: &[&str]) -> (i32, Value, String) {
    let output = Command::new(KN)
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let json = stdout.lines().next().unwrap_or("null");
    (
        output.status.code().unwrap_or(-1),
        Value::parse(json).unwrap_or(Value::Null),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.as_object().unwrap().get(key).expect(key)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn hex(bytes: &[u8]) -> String {
    knoblerd::hex(bytes)
}

fn command(id: &str, method: &str, rev: u64, payload: Object) -> String {
    let mut params = knoblerd::params(id, PROJECT, rev);
    params.insert("payload".into(), Value::Object(payload));
    if method == "events.subscribe" {
        params.insert("from_seq".into(), 0u64.encode());
    }
    knoblerd::command(id, method, params).to_json()
}

fn plan_payload(plan: &str) -> Object {
    let mut payload = Object::new();
    payload.insert("plan_id".into(), plan.to_string().encode());
    payload
}

/// Local call over the private socket; returns the response and the events seen.
fn local(root: &Path, method: &str, rev: u64, payload: Object) -> Value {
    let mut client = Client::connect(root).unwrap();
    let id = knoblerd::random_id().unwrap();
    let mut params = knoblerd::params(&id, PROJECT, rev);
    params.insert("payload".into(), Value::Object(payload));
    client.call(method, params, |_| {}).unwrap()
}

fn local_events(root: &Path) -> Vec<Value> {
    let mut client = Client::connect(root).unwrap();
    client
        .set_read_timeout(Some(Duration::from_millis(400)))
        .unwrap();
    let id = knoblerd::random_id().unwrap();
    let mut params = knoblerd::params(&id, PROJECT, 0);
    params.insert("from_seq".into(), 0u64.encode());
    let mut events = Vec::new();
    client
        .call("events.subscribe", params, |event| events.push(event))
        .unwrap();
    while let Ok(Some(event)) = client.recv() {
        events.push(event);
    }
    events
}

/// (kind, entity, rev, state) for each event: what a client renders.
fn summary(events: &[Value]) -> Vec<(String, String, u64, Option<String>)> {
    events
        .iter()
        .map(|event| {
            // Events may be bare or wrapped in a notification envelope.
            let object = event.as_object().unwrap();
            let body = object
                .get("params")
                .and_then(|params| params.as_object().ok())
                .and_then(|params| params.get("event"))
                .unwrap_or(event)
                .as_object()
                .unwrap();
            (
                String::decode(body.get("kind").unwrap()).unwrap(),
                String::decode(body.get("entity").unwrap()).unwrap(),
                u64::decode(body.get("rev").unwrap()).unwrap(),
                body.get("payload")
                    .and_then(|payload| payload.as_object().ok())
                    .and_then(|payload| payload.get("state"))
                    .and_then(|state| String::decode(state).ok()),
            )
        })
        .collect()
}

struct Phone {
    identity: PhoneIdentity,
    addr: SocketAddr,
    mac_id: String,
    mac_public: [u8; 32],
    seq: u64,
}

impl Phone {
    fn pair(root: &Path, daemon: &Daemon, id: &str) -> Phone {
        let identity = PhoneIdentity::generate(id).unwrap();
        let (code, result, error) = kn(
            root,
            &[
                "device",
                "pair",
                "--project",
                PROJECT,
                "--device-public",
                &hex(&identity.device_public()),
            ],
        );
        assert_eq!(code, 0, "{error}");
        let result = result.clone();
        let offer = IssuedOffer {
            code: String::decode(field(&result, "code")).unwrap(),
            code_expires_at: u64::decode(field(&result, "code_expires_at")).unwrap(),
            mac_id: String::decode(field(&result, "mac_id")).unwrap(),
            mac_public: unhex(&String::decode(field(&result, "mac_public")).unwrap()).unwrap(),
        };
        let addr = daemon.lan[0];
        pair(addr, &identity, &offer, now()).expect("pairing over TLS");
        Phone {
            identity,
            addr,
            mac_id: offer.mac_id,
            mac_public: offer.mac_public,
            seq: 1,
        }
    }

    fn session(&self) -> PhoneSession {
        PhoneSession::connect(self.addr, &self.identity, self.mac_public, now()).unwrap()
    }

    fn message(&mut self, payload: &str) -> knobler_policy::pairing::DeviceMessage {
        let message = self
            .identity
            .sign_message(&self.mac_id, self.seq, now(), payload.as_bytes())
            .unwrap();
        self.seq += 1;
        message
    }

    fn call(&mut self, session: &mut PhoneSession, line: &str) -> (Value, Vec<Value>) {
        let message = self.message(line);
        match session.exchange(&message).expect("answer") {
            Answer::Reply { response, events } => (response, events),
            Answer::Refused { kind, .. } => panic!("refused: {kind}"),
        }
    }
}

fn error_kind(response: &Value) -> Option<String> {
    let error = response.as_object().ok()?.get("error")?;
    let data = field(error, "data");
    String::decode(field(data, "kind")).ok()
}

fn is_success(response: &Value) -> bool {
    response
        .as_object()
        .is_ok_and(|object| object.contains_key("result"))
}

#[test]
fn phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let daemon = start(root, &["127.0.0.1:0"]);
    assert_eq!(daemon.lan.len(), 1);

    // Local client: a project, a proposed plan.
    local(root, "project.create", 0, {
        let mut payload = Object::new();
        payload.insert("name".into(), "phone".to_string().encode());
        payload
    });
    let proposed = local(root, "plan.propose", 0, plan_payload("plan-1"));
    assert!(is_success(&proposed), "{}", proposed.to_json());

    let mut phone = Phone::pair(root, &daemon, "iphone-1");
    let (code, listed, _) = kn(root, &["device", "list", "--project", PROJECT]);
    assert_eq!(code, 0);
    assert!(listed.to_json().contains("iphone-1") && listed.to_json().contains("active"));

    // Same plan revision and status as the local client.
    let mut session = phone.session();
    let (subscribed, phone_events) = phone.call(
        &mut session,
        &command("sub-1", "events.subscribe", 0, Object::new()),
    );
    assert!(is_success(&subscribed), "{}", subscribed.to_json());
    let local_view = summary(&local_events(root));
    let phone_view = summary(&phone_events);
    assert!(
        local_view
            .iter()
            .any(|e| e.0 == "plan.proposed" && e.2 == 1 && e.3.as_deref() == Some("proposed")),
        "{local_view:?}"
    );
    assert_eq!(phone_view, local_view, "phone and Mac see the same plan");

    // A phone cannot call anything beyond its short list.
    for method in [
        "device.revoke",
        "device.list",
        "local.shutdown",
        "run.start",
    ] {
        let (response, _) = phone.call(&mut session, &command("x", method, 0, Object::new()));
        assert_eq!(
            error_kind(&response).as_deref(),
            Some("not_authorized"),
            "{method}"
        );
    }

    // Revision-bound approve: a stale revision is refused, the shown one lands.
    let (stale, _) = phone.call(
        &mut session,
        &command("approve-stale", "plan.approve", 7, plan_payload("plan-1")),
    );
    assert_eq!(
        error_kind(&stale).as_deref(),
        Some("stale_revision"),
        "{}",
        stale.to_json()
    );
    let (approved, _) = phone.call(
        &mut session,
        &command("approve-1", "plan.approve", 1, plan_payload("plan-1")),
    );
    assert!(is_success(&approved), "{}", approved.to_json());
    let mut stop = Object::new();
    stop.insert("run_id".into(), "run-1".to_string().encode());
    let (stopped, _) = phone.call(&mut session, &command("stop-1", "run.stop", 0, stop));
    assert!(is_success(&stopped), "{}", stopped.to_json());
    let after = summary(&local_events(root));
    assert!(
        after
            .iter()
            .any(|e| e.0 == "plan.approved" && e.1 == "plan-1")
    );
    assert!(after.iter().any(|e| e.0 == "run.stopped"));

    // Replay: the exact signed message sent again on a new connection.
    let replayed = phone
        .identity
        .sign_message(&phone.mac_id, 1, now(), b"{}")
        .unwrap();
    let mut other = phone.session();
    match other.exchange(&replayed).expect("refusal frame") {
        Answer::Refused { kind, next_seq } => {
            assert_eq!(kind, "replayed");
            assert_eq!(next_seq, Some(phone.seq));
        }
        Answer::Reply { .. } => panic!("a replayed sequence number was accepted"),
    }
    assert!(other.read().is_err(), "socket closed after the refusal");

    // Revoke through kn: the open session's next request is refused and closed.
    let (code, revoked, error) = kn(
        root,
        &[
            "device",
            "revoke",
            "--project",
            PROJECT,
            "--device",
            "iphone-1",
        ],
    );
    assert_eq!(code, 0, "{error}");
    assert_eq!(u64::decode(field(&revoked, "devices_revoked")).unwrap(), 1);
    let next = phone.message(&command(
        "after-revoke",
        "events.subscribe",
        0,
        Object::new(),
    ));
    match session.exchange(&next).expect("refusal frame") {
        Answer::Refused { kind, .. } => assert_eq!(kind, "device_revoked"),
        Answer::Reply { .. } => panic!("a revoked device was served"),
    }
    assert!(session.read().is_err(), "socket closed after revoke");
    // A new connection with the revoked key is refused at the TLS layer.
    let reconnect = PhoneSession::connect(phone.addr, &phone.identity, phone.mac_public, now());
    let refused = match reconnect {
        Err(_) => true,
        Ok(mut again) => again
            .exchange(&phone.message(&command("again", "events.subscribe", 0, Object::new())))
            .is_err(),
    };
    assert!(refused, "revoked device reconnected");
    let (_, listed, _) = kn(root, &["device", "list", "--project", PROJECT]);
    assert!(listed.to_json().contains("revoked"));
}

#[test]
fn two_devices_approving_one_revision_yield_one_dispatch() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let daemon = start(root, &["127.0.0.1:0"]);
    local(root, "project.create", 0, {
        let mut payload = Object::new();
        payload.insert("name".into(), "phone".to_string().encode());
        payload
    });
    local(root, "plan.propose", 0, plan_payload("plan-2"));
    let mut a = Phone::pair(root, &daemon, "iphone-a");
    let mut b = Phone::pair(root, &daemon, "ipad-b");
    let mut sa = a.session();
    let mut sb = b.session();
    let line_a = command("approve-a", "plan.approve", 1, plan_payload("plan-2"));
    let line_b = command("approve-b", "plan.approve", 1, plan_payload("plan-2"));
    let (ma, mb) = (a.message(&line_a), b.message(&line_b));
    let gate = Arc::new(Barrier::new(2));
    let (g1, g2) = (gate.clone(), gate);
    let ta = thread::spawn(move || {
        g1.wait();
        sa.exchange(&ma)
    });
    let tb = thread::spawn(move || {
        g2.wait();
        sb.exchange(&mb)
    });
    let results: Vec<_> = [ta.join().unwrap(), tb.join().unwrap()]
        .into_iter()
        .map(|answer| match answer.unwrap() {
            Answer::Reply { response, .. } => response,
            Answer::Refused { kind, .. } => panic!("refused {kind}"),
        })
        .collect();
    assert_eq!(results.iter().filter(|r| is_success(r)).count(), 1);
    assert_eq!(
        results.iter().filter_map(error_kind).collect::<Vec<_>>(),
        vec!["stale_revision".to_string()]
    );
    let approved = summary(&local_events(root))
        .into_iter()
        .filter(|e| e.0 == "plan.approved" && e.1 == "plan-2")
        .count();
    assert_eq!(approved, 1, "one dispatch");
}

#[test]
fn the_listener_never_binds_a_non_approved_address() {
    for address in [
        "0.0.0.0:0",
        "8.8.8.8:4000",
        "100.64.0.1:4000",
        "[2001:db8::1]:4000",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let output = Command::new(knoblerd())
            .arg("--root")
            .arg(&root)
            .args(["--port", "0", "--lan", address])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(77), "{address}");
        assert!(output.stdout.is_empty(), "no ready line for {address}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("רשת מקומית מאושרת"),
            "refused for the address, not for another reason: {address}"
        );
        assert!(
            !root.join("daemon.sock").exists(),
            "no endpoint is created for {address}"
        );
    }
}

#[test]
fn pairing_is_refused_without_a_listener_or_an_announced_key() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let _daemon = start(root, &[]);
    let identity = PhoneIdentity::generate("iphone-z").unwrap();
    let (code, _, _) = kn(
        root,
        &[
            "device",
            "pair",
            "--project",
            PROJECT,
            "--device-public",
            &hex(&identity.device_public()),
        ],
    );
    assert_ne!(code, 0, "no --lan, no pairing");
}

#[test]
fn an_unannounced_phone_cannot_complete_tls_pairing() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let daemon = start(root, &["127.0.0.1:0"]);
    let announced = PhoneIdentity::generate("iphone-ok").unwrap();
    let (_, result, _) = kn(
        root,
        &[
            "device",
            "pair",
            "--project",
            PROJECT,
            "--device-public",
            &hex(&announced.device_public()),
        ],
    );
    let result = result.clone();
    let offer = IssuedOffer {
        code: String::decode(field(&result, "code")).unwrap(),
        code_expires_at: u64::decode(field(&result, "code_expires_at")).unwrap(),
        mac_id: String::decode(field(&result, "mac_id")).unwrap(),
        mac_public: unhex(&String::decode(field(&result, "mac_public")).unwrap()).unwrap(),
    };
    // A different key holding the code is not admitted at the TLS layer.
    let thief = PhoneIdentity::generate("thief").unwrap();
    assert!(pair(daemon.lan[0], &thief, &offer, now()).is_err());
    // The announced key still pairs once, and the code is single-use.
    assert!(pair(daemon.lan[0], &announced, &offer, now()).is_ok());
    assert!(pair(daemon.lan[0], &announced, &offer, now()).is_err());
}

/// The event bodies of `events` (bare or wrapped in a notification envelope).
fn bodies(events: &[Value]) -> Vec<Object> {
    events
        .iter()
        .map(|event| {
            let object = event.as_object().unwrap();
            object
                .get("params")
                .and_then(|params| params.as_object().ok())
                .and_then(|params| params.get("event"))
                .unwrap_or(event)
                .as_object()
                .unwrap()
                .clone()
        })
        .collect()
}

/// `device_id` in the payload of the first event of `kind` for `entity`, and whether one exists.
fn device_of(events: &[Object], kind: &str, entity: &str) -> Option<Option<String>> {
    events
        .iter()
        .find(|body| {
            String::decode(body.get("kind").unwrap()).unwrap() == kind
                && String::decode(body.get("entity").unwrap()).unwrap() == entity
        })
        .map(|body| {
            body.get("payload")
                .and_then(|payload| payload.as_object().ok())
                .and_then(|payload| payload.get("device_id"))
                .map(|id| String::decode(id).unwrap())
        })
}

/// T122 (1): an event caused by a paired device names it; the same command over the local
/// socket names none, and a local client cannot forge one.
#[test]
fn events_caused_by_a_phone_carry_its_device_id_and_local_ones_none() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let daemon = start(root, &["127.0.0.1:0"]);
    local(root, "project.create", 0, {
        let mut payload = Object::new();
        payload.insert("name".into(), "phone".to_string().encode());
        payload
    });
    local(root, "plan.propose", 0, plan_payload("plan-phone"));
    local(root, "plan.propose", 0, plan_payload("plan-mac"));

    // Through the TLS listener, signed by the paired device.
    let mut phone = Phone::pair(root, &daemon, "iphone-prov");
    let mut session = phone.session();
    let (approved, _) = phone.call(
        &mut session,
        &command(
            "approve-phone",
            "plan.approve",
            1,
            plan_payload("plan-phone"),
        ),
    );
    assert!(is_success(&approved), "{}", approved.to_json());
    // The same approve over the Unix socket (before any STOP, which halts the project); the
    // client even tries to name a device.
    let mut payload = plan_payload("plan-mac");
    payload.insert("device_id".into(), "iphone-prov".to_string().encode());
    let approved = local(root, "plan.approve", 1, payload);
    assert!(is_success(&approved), "{}", approved.to_json());

    // STOP from the phone, then from the Mac.
    let mut stop = Object::new();
    stop.insert("run_id".into(), "run-phone".to_string().encode());
    let (stopped, _) = phone.call(&mut session, &command("stop-phone", "run.stop", 0, stop));
    assert!(is_success(&stopped), "{}", stopped.to_json());
    let mut stop = Object::new();
    stop.insert("run_id".into(), "run-mac".to_string().encode());
    stop.insert("device_id".into(), "iphone-prov".to_string().encode());
    let stopped = local(root, "run.stop", 0, stop);
    assert!(is_success(&stopped), "{}", stopped.to_json());

    let events = bodies(&local_events(root));
    let shown: Vec<String> = events
        .iter()
        .map(|body| Value::Object(body.clone()).to_json())
        .collect();
    println!("{}", shown.join("\n"));
    let device = Some(Some("iphone-prov".to_string()));
    assert_eq!(device_of(&events, "plan.approved", "plan-phone"), device);
    assert_eq!(device_of(&events, "run.stopped", "run-phone"), device);
    assert_eq!(device_of(&events, "plan.approved", "plan-mac"), Some(None));
    assert_eq!(device_of(&events, "run.stopped", "run-mac"), Some(None));
}

/// T122 (2): `--lan IFACE:PORT` resolves the interface's approved address at start.
#[test]
fn an_interface_form_listener_on_lo0_accepts_a_pairing() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let daemon = start(root, &["lo0:0"]);
    assert_eq!(daemon.lan.len(), 1, "lo0 resolved and bound");
    assert!(daemon.lan[0].ip().is_loopback(), "{:?}", daemon.lan);
    local(root, "project.create", 0, {
        let mut payload = Object::new();
        payload.insert("name".into(), "phone".to_string().encode());
        payload
    });
    let mut phone = Phone::pair(root, &daemon, "iphone-lo0");
    let mut session = phone.session();
    let (subscribed, _) = phone.call(
        &mut session,
        &command("sub-lo0", "events.subscribe", 0, Object::new()),
    );
    assert!(is_success(&subscribed), "{}", subscribed.to_json());
    let (code, doctor, _) = {
        let output = Command::new(KN)
            .arg("--root")
            .arg(root)
            .arg("doctor")
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            (),
        )
    };
    let line = doctor
        .lines()
        .find(|line| line.contains("האזנה לטלפון"))
        .unwrap_or_else(|| panic!("{code:?} {doctor}"));
    println!("{line}");
    assert!(line.starts_with('✓') && line.contains("lo0"), "{line}");
}

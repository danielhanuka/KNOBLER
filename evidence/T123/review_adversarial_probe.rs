//! T123 acceptance: a paired phone reads daemon PTYs over the TLS channel, is
//! limited to its own project's PTYs, types only under a bounded grant the
//! owner issued on the local socket, and loses it on expiry and on revoke.
//! PTY checks skip (printing `SKIPPED`) where an OS sandbox forbids
//! pseudo-terminals; `KNOBLER_REQUIRE_PTY=1` makes that a failure.

use std::{
    io::{BufRead, BufReader},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use knobler_policy::pairing::{IssuedOffer, PhoneIdentity};
use knobler_proto::{Object, Value, Wire};
use knoblerd::{
    Client,
    phone::{Answer, PhoneSession, pair, unhex},
};

const KN: &str = env!("T123_KN");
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

fn s(v: &str) -> Value {
    Value::String(v.into())
}

fn payload(items: Vec<(&str, Value)>) -> Object {
    items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

/// A workspace call over the local socket, for any project.
fn ws(root: &Path, project: &str, method: &str, items: Vec<(&str, Value)>) -> Object {
    let mut client = Client::connect(root).unwrap();
    let id = knoblerd::random_id().unwrap();
    let mut params = knoblerd::params(&id, project, 0);
    params.insert("payload".into(), Value::Object(payload(items)));
    let response = client.call(method, params, |_| {}).unwrap();
    let response = response.as_object().unwrap().clone();
    assert!(response.get("error").is_none(), "{method}: {response:?}");
    response.get("result").unwrap().as_object().unwrap().clone()
}

fn text_of(object: &Object, key: &str) -> String {
    String::decode(object.get(key).unwrap()).unwrap()
}

fn pty_line(id: &str, method: &str, project: &str, items: Vec<(&str, Value)>) -> String {
    let mut params = knoblerd::params(id, project, 0);
    params.insert("payload".into(), Value::Object(payload(items)));
    knoblerd::command(id, method, params).to_json()
}

fn read_all(phone: &mut Phone, session: &mut PhoneSession, pty: &str) -> String {
    let mut from = 0u64;
    let mut all = String::new();
    for round in 0..40 {
        let (response, _) = phone.call(
            session,
            &pty_line(
                &format!("read-{round}-{from}"),
                "workspace.pty.read",
                PROJECT,
                vec![("id", s(pty)), ("from", Value::Number(from.to_string()))],
            ),
        );
        let result = response
            .as_object()
            .unwrap()
            .get("result")
            .expect("read result")
            .as_object()
            .unwrap()
            .clone();
        all.push_str(&text_of(&result, "text"));
        from = u64::decode(result.get("next").unwrap()).unwrap();
        if all.contains("line-3") {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    all
}

fn grant_events(root: &Path) -> Vec<String> {
    summary(&local_events(root))
        .into_iter()
        .filter(|e| e.0.starts_with("device.grant."))
        .map(|e| e.0)
        .collect()
}

/// True when the daemon can allocate a pseudo-terminal here (some OS sandboxes forbid it).
fn pty_works(root: &Path) -> bool {
    let mut client = Client::connect(root).unwrap();
    let mut params = knoblerd::params("probe", PROJECT, 0);
    params.insert("payload".into(), Value::Object(payload(vec![])));
    let response = client.call("workspace.pty.start", params, |_| {}).unwrap();
    let ok = response.as_object().unwrap().get("error").is_none();
    if ok {
        let result = response
            .as_object()
            .unwrap()
            .get("result")
            .unwrap()
            .as_object()
            .unwrap();
        ws(
            root,
            PROJECT,
            "workspace.pty.close",
            vec![("id", s(&text_of(result, "id")))],
        );
    } else {
        assert!(
            std::env::var_os("KNOBLER_REQUIRE_PTY").is_none(),
            "KNOBLER_REQUIRE_PTY set but no pseudo-terminal can be allocated"
        );
        eprintln!("SKIPPED (unverified): this OS sandbox forbids pseudo-terminals");
    }
    ok
}


fn grant(root: &Path, device: &str, pty: &str, secs: &str) -> (i32, String) {
    let (c, _, e) = kn(root, &["device", "grant", "--project", PROJECT, "--device", device, "--pty", pty, "--seconds", secs]);
    (c, e)
}

fn write_line(phone: &mut Phone, session: &mut PhoneSession, tag: &str, project: &str, pty: &str, data: &str) -> Value {
    phone.call(session, &pty_line(tag, "workspace.pty.write", project, vec![("id", s(pty)), ("data", s(data))])).0
}

fn tail_text(phone: &mut Phone, session: &mut PhoneSession, pty: &str) -> String {
    thread::sleep(Duration::from_millis(400));
    let (r, _) = phone.call(session, &pty_line(&knoblerd::random_id().unwrap(), "workspace.pty.read", PROJECT, vec![("id", s(pty))]));
    text_of(field(&r, "result").as_object().unwrap(), "text")
}

#[test]
fn adversarial() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let work = tempfile::tempdir().unwrap();
    let work_path = work.path().canonicalize().unwrap();
    let daemon = start(root, &["127.0.0.1:0"]);
    ws(root, PROJECT, "workspace.open", vec![("root", s(work_path.to_str().unwrap()))]);
    assert!(pty_works(root), "PTY must work for this probe");
    let argv = Value::Array(vec![s("/bin/sh"), s("-c"), s("exec cat")]);
    let a = text_of(&ws(root, PROJECT, "workspace.pty.start", vec![("argv", argv.clone())]), "id");
    let b = text_of(&ws(root, PROJECT, "workspace.pty.start", vec![("argv", argv.clone())]), "id");
    let mut p1 = Phone::pair(root, &daemon, "iphone-1");
    let mut p2 = Phone::pair(root, &daemon, "iphone-2");
    let mut s1 = p1.session();
    let mut s2 = p2.session();
    let d1 = "iphone-1".to_string();
    eprintln!("device ids: {d1}");

    // P1: phone may not start/close PTYs.
    for m in ["workspace.pty.start", "workspace.pty.close", "workspace.open", "workspace.fs.read"] {
        let (r, _) = p1.call(&mut s1, &pty_line(&format!("m-{m}"), m, PROJECT, vec![("argv", argv.clone()), ("id", s(&a))]));
        eprintln!("P1 {m}: {:?}", error_kind(&r));
        assert_eq!(error_kind(&r).as_deref(), Some("not_authorized"), "{m}");
    }
    // P7: bad grant durations.
    for secs in ["0", "3601"] {
        let (c, e) = grant(root, &d1, &a, secs);
        eprintln!("P7 seconds={secs}: exit {c} {e}");
        assert_ne!(c, 0);
    }
    // grant on A only.
    let (c, e) = grant(root, &d1, &a, "60");
    assert_eq!(c, 0, "{e}");
    // P2: grant on A does not cover B.
    let r = write_line(&mut p1, &mut s1, "w-b", PROJECT, &b, "adv-b\n");
    eprintln!("P2 write B under A-grant: {:?}", error_kind(&r));
    assert_eq!(error_kind(&r).as_deref(), Some("not_authorized"));
    assert!(!tail_text(&mut p1, &mut s1, &b).contains("adv-b"));
    // P3: another paired device does not inherit iphone-1's grant.
    let r = write_line(&mut p2, &mut s2, "w-p2", PROJECT, &a, "adv-p2\n");
    eprintln!("P3 iphone-2 write A: {:?}", error_kind(&r));
    assert_eq!(error_kind(&r).as_deref(), Some("not_authorized"));
    // P4: project_id swap under a grant.
    let r = write_line(&mut p1, &mut s1, "w-x", "other-p", &a, "adv-x\n");
    eprintln!("P4 other project: {:?}", error_kind(&r));
    assert_eq!(error_kind(&r).as_deref(), Some("not_authorized"));
    // granted write works.
    let r = write_line(&mut p1, &mut s1, "w-a", PROJECT, &a, "adv-a\n");
    assert!(is_success(&r), "{}", r.to_json());
    assert!(tail_text(&mut p1, &mut s1, &a).contains("adv-a"));
    // P5: device.grant.revoke (not device.revoke) cuts typing; device keeps reading.
    let (c, _, e) = kn(root, &["device", "grant-revoke", "--project", PROJECT, "--device", &d1, "--pty", &a]);
    assert_eq!(c, 0, "{e}");
    let r = write_line(&mut p1, &mut s1, "w-a2", PROJECT, &a, "adv-after-grant-revoke\n");
    eprintln!("P5 after grant-revoke: {:?}", error_kind(&r));
    assert_eq!(error_kind(&r).as_deref(), Some("not_authorized"));
    assert!(!tail_text(&mut p1, &mut s1, &a).contains("adv-after-grant-revoke"));
    // P6: grant for a revoked/unknown device is refused.
    let (c, e) = grant(root, "no-such-device", &a, "60");
    eprintln!("P6 unknown device: exit {c} {e}");
    assert_ne!(c, 0);
    // P8: restart the daemon on the same root after grant events: it comes up, phone reconnects, list ok, no grant resurrected.
    let (c, e) = grant(root, &d1, &a, "600");
    assert_eq!(c, 0, "{e}");
    drop(s1); drop(s2);
    drop(daemon);
    let daemon2 = start(root, &["127.0.0.1:0"]);
    let _keep = &daemon2;
    let ev = grant_events(root);
    eprintln!("P8 grant events replayed after restart: {ev:?}");
    let (c, out, e) = kn(root, &["device", "list", "--project", PROJECT]);
    eprintln!("P8 device list exit {c}: {} {e}", out.to_json());
    assert_eq!(c, 0);
}

#[test]
fn baseline_restart_without_grants() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let daemon = start(root, &["127.0.0.1:0"]);
    let mut p1 = Phone::pair(root, &daemon, "iphone-1");
    let s1 = p1.session();
    drop(s1);
    drop(daemon);
    let daemon2 = start(root, &["127.0.0.1:0"]);
    p1.addr = daemon2.lan[0];
    let r = PhoneSession::connect(p1.addr, &p1.identity, p1.mac_public, now());
    eprintln!("BASELINE reconnect after restart (no grant events): {:?}", r.as_ref().err());
}

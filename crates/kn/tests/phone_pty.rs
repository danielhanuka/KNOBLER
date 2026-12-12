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
    assert!(!response.contains_key("error"), "{method}: {response:?}");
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

#[test]
fn phone_reads_ptys_and_types_only_under_a_bounded_grant() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("root");
    let work = tempfile::tempdir().unwrap();
    let work_path = work.path().canonicalize().unwrap();
    let other = tempfile::tempdir().unwrap();
    let other_path = other.path().canonicalize().unwrap();
    let daemon = start(root, &["127.0.0.1:0"]);

    // Project PROJECT: one PTY printing three lines then echoing stdin through cat.
    ws(
        root,
        PROJECT,
        "workspace.open",
        vec![("root", s(work_path.to_str().unwrap()))],
    );
    let argv = Value::Array(vec![
        s("/bin/sh"),
        s("-c"),
        s("echo line-1; echo line-2; echo line-3; exec cat"),
    ]);
    if !pty_works(root) {
        return;
    }
    let pty = text_of(
        &ws(
            root,
            PROJECT,
            "workspace.pty.start",
            vec![("argv", argv.clone())],
        ),
        "id",
    );
    // Another project with two PTYs, so the second id exists nowhere in PROJECT.
    ws(
        root,
        "other-p",
        "workspace.open",
        vec![("root", s(other_path.to_str().unwrap()))],
    );
    ws(
        root,
        "other-p",
        "workspace.pty.start",
        vec![("argv", argv.clone())],
    );
    for _ in 0..2 {
        ws(
            root,
            "other-p",
            "workspace.pty.start",
            vec![("argv", argv.clone())],
        );
    }
    let foreign = text_of(
        &ws(root, "other-p", "workspace.pty.start", vec![("argv", argv)]),
        "id",
    );
    assert_ne!(foreign, pty);

    let mut phone = Phone::pair(root, &daemon, "iphone-1");
    let mut session = phone.session();

    // List shows only this project's PTY; the output arrives in order.
    let (listed, _) = phone.call(
        &mut session,
        &pty_line("list-1", "workspace.pty.list", PROJECT, vec![]),
    );
    let terminals = field(field(&listed, "result"), "terminals").clone();
    match terminals {
        Value::Array(items) => {
            assert_eq!(items.len(), 1, "{items:?}");
            assert_eq!(text_of(items[0].as_object().unwrap(), "id"), pty);
        }
        other => panic!("{other:?}"),
    }
    let output = read_all(&mut phone, &mut session, &pty);
    let at: Vec<_> = ["line-1", "line-2", "line-3"]
        .iter()
        .map(|l| output.find(l).expect(l))
        .collect();
    assert!(at[0] < at[1] && at[1] < at[2], "{output:?}");

    // Another project's PTY: refused by project binding, and unknown inside our own project.
    let (response, _) = phone.call(
        &mut session,
        &pty_line(
            "x-1",
            "workspace.pty.read",
            "other-p",
            vec![("id", s(&foreign))],
        ),
    );
    assert_eq!(error_kind(&response).as_deref(), Some("not_authorized"));
    let (response, _) = phone.call(
        &mut session,
        &pty_line(
            "x-2",
            "workspace.pty.read",
            PROJECT,
            vec![("id", s(&foreign))],
        ),
    );
    assert!(error_kind(&response).is_some(), "{}", response.to_json());
    let (response, _) = phone.call(
        &mut session,
        &pty_line("x-3", "workspace.pty.list", "other-p", vec![]),
    );
    assert_eq!(error_kind(&response).as_deref(), Some("not_authorized"));

    // No grant: refused, and not one byte reaches the PTY.
    let (response, _) = phone.call(
        &mut session,
        &pty_line(
            "w-0",
            "workspace.pty.write",
            PROJECT,
            vec![("id", s(&pty)), ("data", s("typed-nogrant\n"))],
        ),
    );
    assert_eq!(error_kind(&response).as_deref(), Some("not_authorized"));
    thread::sleep(Duration::from_millis(300));
    let seen = read_all(&mut phone, &mut session, &pty);
    assert!(!seen.contains("typed-nogrant"), "{seen:?}");

    // The phone cannot grant itself; the owner can, only for a live device and an existing PTY.
    let (response, _) = phone.call(
        &mut session,
        &pty_line(
            "g-0",
            "device.grant",
            PROJECT,
            vec![("device_id", s("iphone-1")), ("pty_id", s(&pty))],
        ),
    );
    assert_eq!(error_kind(&response).as_deref(), Some("not_authorized"));
    let (code, _, _) = kn(
        root,
        &[
            "device",
            "grant",
            "--project",
            PROJECT,
            "--device",
            "iphone-1",
            "--pty",
            &foreign,
        ],
    );
    assert_ne!(code, 0, "grant for a PTY outside the project");
    let (code, _, _) = kn(
        root,
        &[
            "device",
            "grant",
            "--project",
            PROJECT,
            "--device",
            "iphone-1",
            "--pty",
            &pty,
            "--seconds",
            "99999",
        ],
    );
    assert_ne!(code, 0, "grant beyond the bound");
    let (code, _, error) = kn(
        root,
        &[
            "device",
            "grant",
            "--project",
            PROJECT,
            "--device",
            "iphone-1",
            "--pty",
            &pty,
            "--seconds",
            "2",
        ],
    );
    assert_eq!(code, 0, "{error}");

    // Under the grant the input lands and echoes back.
    let (response, _) = phone.call(
        &mut session,
        &pty_line(
            "w-1",
            "workspace.pty.write",
            PROJECT,
            vec![("id", s(&pty)), ("data", s("typed-granted\n"))],
        ),
    );
    assert!(is_success(&response), "{}", response.to_json());
    let mut echoed = String::new();
    for _ in 0..40 {
        echoed = read_all(&mut phone, &mut session, &pty);
        if echoed.contains("typed-granted") {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(echoed.contains("typed-granted"), "{echoed:?}");

    // After expiry it is refused again.
    thread::sleep(Duration::from_millis(3200));
    let (response, _) = phone.call(
        &mut session,
        &pty_line(
            "w-2",
            "workspace.pty.write",
            PROJECT,
            vec![("id", s(&pty)), ("data", s("typed-expired\n"))],
        ),
    );
    assert_eq!(error_kind(&response).as_deref(), Some("not_authorized"));
    thread::sleep(Duration::from_millis(300));
    assert!(!read_all(&mut phone, &mut session, &pty).contains("typed-expired"));

    // Grant again, then revoke the device: grants go with it and writes are cut off.
    let (code, _, error) = kn(
        root,
        &[
            "device",
            "grant",
            "--project",
            PROJECT,
            "--device",
            "iphone-1",
            "--pty",
            &pty,
        ],
    );
    assert_eq!(code, 0, "{error}");
    let (code, _, error) = kn(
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
    let next = phone.message(&pty_line(
        "w-3",
        "workspace.pty.write",
        PROJECT,
        vec![("id", s(&pty)), ("data", s("typed-revoked\n"))],
    ));
    match session.exchange(&next).expect("refusal frame") {
        Answer::Refused { kind, .. } => assert_eq!(kind, "device_revoked"),
        Answer::Reply { .. } => panic!("a revoked device was served"),
    }
    let tail = ws(
        root,
        PROJECT,
        "workspace.pty.read",
        vec![("id", s(&pty)), ("from", Value::Number("0".into()))],
    );
    assert!(!text_of(&tail, "text").contains("typed-revoked"));
    assert_eq!(
        grant_events(root),
        [
            "device.grant.issued",
            "device.grant.expired",
            "device.grant.issued",
            "device.grant.revoked"
        ]
    );

    // Local-socket clients are unchanged: they still type without any grant.
    ws(
        root,
        PROJECT,
        "workspace.pty.write",
        vec![("id", s(&pty)), ("data", s("typed-local\n"))],
    );
}

//! T21 real-daemon transport checks: a native Unix-socket client (the Mac app's
//! transport) and an authenticated loopback WebSocket client (the web client's
//! transport), one service per data root, restart, reconnect and matching data.
//!
//! Workflow scenarios drive the daemon's journaled `plan.*`/`run.*` state
//! machine. The daemon does not yet spawn workers, so these prove control-plane
//! behavior only, not process-group cancellation.

use std::{
    fs,
    io::{BufRead, BufReader, ErrorKind},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Barrier},
    time::{Duration, Instant},
};

use knobler_proto::{Object, Value, Wire};
use tungstenite::{Message, WebSocket, client::IntoClientRequest, http::HeaderValue};

type Ws = WebSocket<std::net::TcpStream>;

/// Path to the `knoblerd` binary. Cargo does not build a dependency's binary
/// for a lib-only package, so build it ourselves into a private, gitignored
/// target directory. The separate target directory is also a separate build
/// lock from the outer `cargo test`, so this does not deadlock on the build dir.
fn daemon_binary() -> PathBuf {
    static DAEMON: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DAEMON
        .get_or_init(|| {
            if let Ok(path) = std::env::var("CARGO_BIN_EXE_knoblerd") {
                let path = PathBuf::from(path);
                if path.exists() {
                    return path;
                }
            }
            let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/daemon-bin");
            let bin = target.join("debug/knoblerd");
            // Always ask Cargo to rebuild: reusing an existing binary merely
            // because the path exists could test a different daemon revision.
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
            let status = Command::new(cargo)
                .args(["build", "-p", "knoblerd", "--locked", "--manifest-path"])
                .arg(repo_root().join("Cargo.toml"))
                .arg("--target-dir")
                .arg(&target)
                .status()
                .expect("spawn cargo build -p knoblerd");
            assert!(status.success(), "cargo build -p knoblerd failed");
            assert!(
                bin.exists(),
                "knoblerd binary not found at {}",
                bin.display()
            );
            bin
        })
        .clone()
}

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("tests/e2e/../..")
}

// ---------------------------------------------------------------------------
// Daemon process and client plumbing.
// ---------------------------------------------------------------------------

struct Daemon {
    child: Child,
    port: u16,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Spawns `knoblerd` on `root` and returns it once the ready line is printed.
fn start(root: &Path, port: u16) -> Daemon {
    let mut child = Command::new(daemon_binary())
        .arg("--root")
        .arg(root)
        .arg("--port")
        .arg(port.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let origin = ready
        .split("\"origin\":\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect(&ready)
        .to_owned();
    let port = origin.rsplit(':').next().unwrap().parse().unwrap();
    Daemon { child, port }
}

fn obj(value: &Value) -> Object {
    value.as_object().expect("object").clone()
}

fn result(value: &Value) -> Object {
    obj(value)
        .get("result")
        .and_then(|v| v.as_object().ok())
        .cloned()
        .expect("result object")
}

fn error(value: &Value) -> Object {
    obj(value)
        .get("error")
        .and_then(|v| v.as_object().ok())
        .cloned()
        .expect("error object")
}

fn error_kind(value: &Value) -> String {
    error(value)
        .get("data")
        .and_then(|d| d.as_object().ok())
        .and_then(|d| d.get("kind"))
        .and_then(|k| String::decode(k).ok())
        .expect("error kind")
}

fn num(object: &Object, key: &str) -> u64 {
    object
        .get(key)
        .and_then(|v| u64::decode(v).ok())
        .expect(key)
}

fn str_field(object: &Object, key: &str) -> String {
    object
        .get(key)
        .and_then(|v| String::decode(v).ok())
        .expect(key)
}

/// One native-client command (the Mac app) over the private Unix socket.
fn native_call(root: &Path, method: &str, project: &str, rev: u64, payload: Option<&str>) -> Value {
    let op_id = knoblerd::random_id().unwrap();
    let mut params = knoblerd::params(&op_id, project, rev);
    if let Some(payload) = payload {
        params.insert("payload".into(), Value::parse(payload).unwrap());
    }
    let mut client = knoblerd::Client::connect(root).unwrap();
    client.call(method, params, |_| {}).unwrap()
}

/// Revision of a project as the native client sees it through `project.get`.
fn native_project_rev(root: &Path, project: &str) -> u64 {
    let response = result(&native_call(root, "project.get", project, 0, None));
    let project_event = response
        .get("project")
        .and_then(|v| v.as_object().ok())
        .expect("project event");
    num(project_event, "rev")
}

/// Replays events for `project` from `from` through the native client.
fn native_events(root: &Path, project: &str, from: u64) -> Vec<Value> {
    let mut client = knoblerd::Client::connect(root).unwrap();
    let op_id = knoblerd::random_id().unwrap();
    let mut params = knoblerd::params(&op_id, project, 0);
    params.insert("from_seq".into(), from.encode());
    let response = client.call("events.subscribe", params, |_| {}).unwrap();
    assert!(
        response.as_object().is_ok_and(|o| o.contains_key("result")),
        "{response:?}"
    );
    client
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut events = Vec::new();
    loop {
        match client.recv() {
            Ok(Some(event)) => events.push(event),
            Ok(None) => break,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
            Err(e) => panic!("recv: {e}"),
        }
    }
    events
}

/// Mints an authenticated web session for `project` (the web client).
fn web_token(root: &Path, project: &str) -> String {
    let response = native_call(root, "local.web_session", project, 0, None);
    str_field(&result(&response), "token")
}

/// Connects the web client over the authenticated loopback WebSocket.
fn connect_ws(port: u16, token: &str) -> Ws {
    let mut request = format!("ws://127.0.0.1:{port}/kcp")
        .into_client_request()
        .unwrap();
    let headers = request.headers_mut();
    headers.insert(
        "Origin",
        HeaderValue::from_str(&format!("http://127.0.0.1:{port}")).unwrap(),
    );
    headers.insert(
        "Authorization",
        HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );
    let stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let (socket, response) = tungstenite::client::client(request, stream).unwrap();
    assert_eq!(response.status(), 101);
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    socket
}

/// One JSON-RPC command frame for the web client.
fn ws_command(id: &str, method: &str, project: &str, rev: u64, extra: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":"{id}","method":"{method}","params":{{"op_id":"{id}","project_id":"{project}","expected_rev":{rev},"schema":"0.0"{extra}}}}}"#
    )
}

/// Sends one web command and returns the response whose `id` matches.
fn ws_call(socket: &mut Ws, command: &str, id: &str) -> Value {
    socket.send(Message::text(command)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                let value = Value::parse(&text).unwrap();
                let is_response = value
                    .as_object()
                    .ok()
                    .and_then(|o| o.get("id"))
                    .is_some_and(|idv| idv == &Value::String(id.to_owned()));
                if is_response {
                    return value;
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                if Instant::now() >= deadline {
                    panic!("timeout waiting for web response {id}");
                }
            }
            Err(e) => panic!("ws: {e}"),
        }
    }
}

/// Reads exactly `count` text messages from the web socket.
fn drain_ws(socket: &mut Ws, count: usize) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut out = Vec::new();
    while out.len() < count && Instant::now() < deadline {
        match socket.read() {
            Ok(Message::Text(text)) => out.push(Value::parse(&text).unwrap()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => panic!("ws: {e}"),
        }
    }
    assert_eq!(out.len(), count, "expected {count} messages, got {out:?}");
    out
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[test]
fn one_service_per_data_root_and_private_endpoints() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let daemon = start(&root, 0);

    let second = Command::new(daemon_binary())
        .arg("--root")
        .arg(&root)
        .output()
        .unwrap();
    assert_eq!(
        second.status.code(),
        Some(75),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );

    let socket = root.join("daemon.sock");
    assert_eq!(fs::metadata(&socket).unwrap().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(&root).unwrap().mode() & 0o777, 0o700);

    let doctor = result(&native_call(&root, "local.doctor", "local", 0, None));
    assert!(bool::decode(doctor.get("store_ok").unwrap()).unwrap());
    assert!(num(&doctor, "pid") > 0);
    assert!(str_field(&doctor, "origin").starts_with(&format!("http://127.0.0.1:{}", daemon.port)));
}

#[test]
fn concurrent_revision_bound_updates_have_one_winner_and_matching_revisions() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let daemon = start(&root, 0);
    let port = daemon.port;

    // The Mac-app client creates the project and mints the web session.
    let created = result(&native_call(
        &root,
        "project.create",
        "p1",
        0,
        Some(r#"{"name":"שלום"}"#),
    ));
    assert_eq!(num(&created, "rev"), 1);

    let token = web_token(&root, "p1");
    let web = connect_ws(port, &token);

    // Store-level revision fencing: two clients update the same revision
    // concurrently and exactly one lands. This is not an approval/dispatch test.
    let barrier = Arc::new(Barrier::new(2));
    let mac_root = root.clone();
    let mac = std::thread::spawn({
        let barrier = barrier.clone();
        move || {
            barrier.wait();
            native_call(
                &mac_root,
                "project.update",
                "p1",
                1,
                Some(r#"{"state":"approved","client":"mac"}"#),
            )
        }
    });
    let web = std::thread::spawn({
        let barrier = barrier.clone();
        move || {
            let mut web = web;
            barrier.wait();
            ws_call(
                &mut web,
                &ws_command(
                    "approve-web",
                    "project.update",
                    "p1",
                    1,
                    r#","payload":{"state":"approved","client":"web"}"#,
                ),
                "approve-web",
            )
        }
    });
    let mac_response = mac.join().unwrap();
    let web_response = web.join().unwrap();

    let winners = [&mac_response, &web_response]
        .iter()
        .filter(|r| r.as_object().is_ok_and(|o| o.contains_key("result")))
        .count();
    assert_eq!(winners, 1, "mac={mac_response:?} web={web_response:?}");
    for response in [&mac_response, &web_response] {
        if response.as_object().is_ok_and(|o| o.contains_key("result")) {
            assert_eq!(num(&result(response), "rev"), 2);
        } else {
            assert_eq!(error_kind(response), "stale_revision");
        }
    }

    // Exactly one committed mutation and matching event at the final revision.
    let events = native_events(&root, "p1", 0);
    let updated: Vec<u64> = events
        .iter()
        .filter(|e| {
            e.as_object()
                .ok()
                .and_then(|o| o.get("kind"))
                .and_then(|k| String::decode(k).ok())
                .as_deref()
                == Some("project.updated")
        })
        .map(|e| num(e.as_object().unwrap(), "rev"))
        .collect();
    assert_eq!(updated, vec![2], "one committed update event: {events:?}");

    // Matching final revisions on all clients.
    assert_eq!(native_project_rev(&root, "p1"), 2);
    let mut web = connect_ws(port, &token);
    let response = ws_call(
        &mut web,
        &ws_command("get", "project.get", "p1", 0, ""),
        "get",
    );
    let got = result(&response);
    let project_event = got
        .get("project")
        .and_then(|v| v.as_object().ok())
        .expect("project event");
    assert_eq!(num(project_event, "rev"), 2);
}

#[test]
fn restart_reconnect_and_fresh_web_login_keep_one_service_and_data() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let mut daemon = start(&root, 0);
    let port = daemon.port;

    let created = result(&native_call(
        &root,
        "project.create",
        "p1",
        0,
        Some(r#"{"name":"a"}"#),
    ));
    assert_eq!(num(&created, "rev"), 1);
    let updated = native_call(&root, "project.update", "p1", 1, Some(r#"{"name":"b"}"#));
    assert_eq!(num(&result(&updated), "rev"), 2);

    let token = web_token(&root, "p1");
    let web = connect_ws(port, &token);
    drop(web);

    // Restart the daemon abruptly. This does not claim to test physical Mac
    // sleep/wake; that device step is tracked separately in the T21 report.
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    let daemon = start(&root, port);
    assert_eq!(daemon.port, port);

    // Still exactly one service after restart.
    let second = Command::new(daemon_binary())
        .arg("--root")
        .arg(&root)
        .output()
        .unwrap();
    assert_eq!(second.status.code(), Some(75));

    // Same data on both clients after restart.
    assert_eq!(native_project_rev(&root, "p1"), 2);
    let mut web = connect_ws(port, &token); // the web session survives the restart
    let response = ws_call(
        &mut web,
        &ws_command("get", "project.get", "p1", 0, ""),
        "get",
    );
    let got = result(&response);
    let project_event = got
        .get("project")
        .and_then(|v| v.as_object().ok())
        .expect("project event");
    assert_eq!(num(project_event, "rev"), 2);

    // A fresh web login sees the same data.
    let token2 = web_token(&root, "p1");
    assert_ne!(token, token2);
    let mut web2 = connect_ws(port, &token2);
    let response = ws_call(
        &mut web2,
        &ws_command("get2", "project.get", "p1", 0, ""),
        "get2",
    );
    let got = result(&response);
    let project_event = got
        .get("project")
        .and_then(|v| v.as_object().ok())
        .expect("project event");
    assert_eq!(num(project_event, "rev"), 2);
}

#[test]
fn two_concurrent_projects_isolate_events_per_client() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let daemon = start(&root, 0);
    let port = daemon.port;

    native_call(&root, "project.create", "p1", 0, Some(r#"{"name":"one"}"#));
    native_call(&root, "project.create", "p2", 0, Some(r#"{"name":"two"}"#));

    let token1 = web_token(&root, "p1");
    let token2 = web_token(&root, "p2");
    let mut web1 = connect_ws(port, &token1);
    let mut web2 = connect_ws(port, &token2);

    web1.send(Message::text(ws_command(
        "s1",
        "events.subscribe",
        "p1",
        0,
        r#","from_seq":0"#,
    )))
    .unwrap();
    web2.send(Message::text(ws_command(
        "s2",
        "events.subscribe",
        "p2",
        0,
        r#","from_seq":0"#,
    )))
    .unwrap();
    drain_ws(&mut web1, 2); // subscribe response + project.created(p1)
    drain_ws(&mut web2, 2); // subscribe response + project.created(p2)

    // A web session may never reach another project.
    let denied = ws_call(
        &mut web1,
        &ws_command("x", "events.subscribe", "p2", 0, r#","from_seq":0"#),
        "x",
    );
    assert_eq!(error_kind(&denied), "not_authorized");

    // The unscoped native client updates both; each web client sees only its own.
    native_call(
        &root,
        "project.update",
        "p1",
        1,
        Some(r#"{"state":"running"}"#),
    );
    native_call(
        &root,
        "project.update",
        "p2",
        1,
        Some(r#"{"state":"running"}"#),
    );

    let projects = |events: &[Value]| -> Vec<String> {
        events
            .iter()
            .map(|e| str_field(e.as_object().unwrap(), "project_id"))
            .collect()
    };
    assert_eq!(projects(&drain_ws(&mut web1, 1)), vec!["p1".to_string()]);
    assert_eq!(projects(&drain_ws(&mut web2, 1)), vec!["p2".to_string()]);
}

/// Counts events of `kind` replayed through the native client.
fn count_kind(root: &Path, project: &str, kind: &str) -> usize {
    native_events(root, project, 0)
        .iter()
        .filter(|e| format!("{e:?}").contains(&format!("\"{kind}\"")))
        .count()
}

/// Revisions of every event of `kind` in `events`.
fn kind_revs(events: &[Value], kind: &str) -> Vec<u64> {
    events
        .iter()
        .filter_map(|e| e.as_object().ok())
        .filter(|o| {
            o.get("kind")
                .and_then(|k| String::decode(k).ok())
                .as_deref()
                == Some(kind)
        })
        .map(|o| num(o, "rev"))
        .collect()
}

/// Replays the whole project journal through an open web session.
fn web_events(web: &mut Ws, id: &str, project: &str) -> Vec<Value> {
    let response = ws_call(
        web,
        &ws_command(id, "events.subscribe", project, 0, r#","from_seq":0"#),
        id,
    );
    assert!(response.as_object().is_ok_and(|o| o.contains_key("result")));
    let deadline = Instant::now() + Duration::from_millis(600);
    let mut out = Vec::new();
    while Instant::now() < deadline {
        match web.read() {
            Ok(Message::Text(text)) => {
                let value = Value::parse(&text).unwrap();
                if value.as_object().is_ok_and(|o| o.contains_key("kind")) {
                    out.push(value);
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => panic!("ws: {e}"),
        }
    }
    out
}

#[test]
fn concurrent_plan_approval_from_mac_and_web_yields_one_dispatch() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let daemon = start(&root, 0);

    native_call(&root, "project.create", "p1", 0, Some(r#"{"name":"x"}"#));
    let proposed = result(&native_call(
        &root,
        "plan.propose",
        "p1",
        0,
        Some(r#"{"plan_id":"plan1"}"#),
    ));
    assert_eq!(num(&proposed, "rev"), 1);

    let token = web_token(&root, "p1");
    let mut web = connect_ws(daemon.port, &token);
    let barrier = Arc::new(Barrier::new(2));
    let mac = std::thread::spawn({
        let (root, barrier) = (root.clone(), barrier.clone());
        move || {
            barrier.wait();
            native_call(
                &root,
                "plan.approve",
                "p1",
                1,
                Some(r#"{"plan_id":"plan1"}"#),
            )
        }
    });
    barrier.wait();
    let web_response = ws_call(
        &mut web,
        &ws_command(
            "web-approve",
            "plan.approve",
            "p1",
            1,
            r#","payload":{"plan_id":"plan1"}"#,
        ),
        "web-approve",
    );
    let mac_response = mac.join().unwrap();

    let responses = [mac_response, web_response];
    let winners: Vec<_> = responses
        .iter()
        .filter(|r| r.as_object().is_ok_and(|o| o.contains_key("result")))
        .collect();
    assert_eq!(winners.len(), 1, "exactly one approval wins: {responses:?}");
    let losers: Vec<_> = responses
        .iter()
        .filter(|r| {
            r.as_object().is_ok_and(|o| o.contains_key("error"))
                && error_kind(r) == "stale_revision"
        })
        .collect();
    assert_eq!(losers.len(), 1, "the other is stale: {responses:?}");
    let win = result(winners[0]);
    assert_eq!(num(&win, "rev"), 2);
    let dispatch = str_field(&win, "dispatch_id");
    println!("one dispatch: {dispatch}");

    // Matching final state on every client: one approved event, same revision.
    assert_eq!(count_kind(&root, "p1", "plan.approved"), 1);
    let native = native_events(&root, "p1", 0);
    assert_eq!(kind_revs(&native, "plan.approved"), vec![2]);
    let on_web = web_events(&mut web, "web-replay", "p1");
    assert_eq!(kind_revs(&on_web, "plan.approved"), vec![2]);
    assert_eq!(
        kind_revs(&native, "plan.approved"),
        kind_revs(&on_web, "plan.approved"),
        "native and web agree on the final revision"
    );

    // A late duplicate approval at the old revision creates no second dispatch.
    let late = native_call(
        &root,
        "plan.approve",
        "p1",
        1,
        Some(r#"{"plan_id":"plan1"}"#),
    );
    assert_eq!(error_kind(&late), "stale_revision");
    assert_eq!(count_kind(&root, "p1", "plan.approved"), 1);
    drop(daemon);
}

#[test]
fn global_stop_from_web_across_two_projects_then_resume_completes_each_step_once() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let daemon = start(&root, 0);

    for project in ["p1", "p2"] {
        native_call(&root, "project.create", project, 0, Some(r#"{"name":"x"}"#));
        let started = result(&native_call(
            &root,
            "run.start",
            project,
            0,
            Some(r#"{"run_id":"r1"}"#),
        ));
        assert_eq!(str_field(&started, "state"), "running");
    }

    let token = web_token(&root, "p1");
    let mut web = connect_ws(daemon.port, &token);
    let stop = ws_call(
        &mut web,
        &ws_command(
            "stop",
            "run.stop",
            "p1",
            1,
            r#","payload":{"run_id":"r1","scope":"global"}"#,
        ),
        "stop",
    );
    let stop = result(&stop);
    let stopped = Vec::<String>::decode(stop.get("stopped_projects").unwrap()).unwrap();
    assert_eq!(stopped, vec!["p1".to_string(), "p2".to_string()]);
    let may = Vec::<String>::decode(stop.get("may_still_be_running").unwrap()).unwrap();
    assert_eq!(may.len(), 2, "recovery lists what may still be running");

    // No fresh lease on either project after STOP.
    for project in ["p1", "p2"] {
        let denied = native_call(&root, "run.start", project, 0, Some(r#"{"run_id":"r2"}"#));
        assert_eq!(error_kind(&denied), "policy_denied", "{project}");
        assert_eq!(count_kind(&root, project, "run.stopped"), 1, "{project}");
    }

    // Resume with the same op id twice: each step completes exactly once.
    let resume = |web: &mut Ws| {
        ws_call(
            web,
            &ws_command(
                "resume",
                "run.resume",
                "p1",
                2,
                r#","payload":{"run_id":"r1","clear_global":true,"steps":["s1","s2"]}"#,
            ),
            "resume",
        )
    };
    let first = result(&resume(&mut web));
    let again = result(&resume(&mut web));
    let done = Vec::<String>::decode(first.get("completed_steps").unwrap()).unwrap();
    assert_eq!(done, vec!["s1".to_string(), "s2".to_string()]);
    assert_eq!(first.get("completed_steps"), again.get("completed_steps"));
    assert_eq!(count_kind(&root, "p1", "step.completed"), 2);

    // A distinct op id replaying the same steps completes nothing new.
    let replay_raw = ws_call(
        &mut web,
        &ws_command(
            "resume-2",
            "run.resume",
            "p1",
            3,
            r#","payload":{"run_id":"r1","clear_global":true,"steps":["s1","s2"]}"#,
        ),
        "resume-2",
    );
    let replay = result(&replay_raw);
    let none = Vec::<String>::decode(replay.get("completed_steps").unwrap()).unwrap();
    assert!(none.is_empty(), "no step completes twice: {none:?}");
    assert_eq!(count_kind(&root, "p1", "step.completed"), 2);
}

#[test]
fn web_logout_revokes_the_session_and_login_works_again() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let daemon = start(&root, 0);
    native_call(&root, "project.create", "p1", 0, Some(r#"{"name":"x"}"#));
    let before = native_project_rev(&root, "p1");
    let old = web_token(&root, "p1");
    let mut open = connect_ws(daemon.port, &old);

    let revoked = result(&native_call(&root, "device.revoke", "p1", 0, None));
    assert_eq!(num(&revoked, "revoked"), 1);

    let mut request = format!("ws://127.0.0.1:{}/kcp", daemon.port)
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "Origin",
        HeaderValue::from_str(&format!("http://127.0.0.1:{}", daemon.port)).unwrap(),
    );
    request.headers_mut().insert(
        "Authorization",
        HeaderValue::from_str(&format!("Bearer {old}")).unwrap(),
    );
    let stream = std::net::TcpStream::connect(("127.0.0.1", daemon.port)).unwrap();
    assert!(
        tungstenite::client::client(request, stream).is_err(),
        "revoked token refused"
    );

    // The already-open socket must not be able to read after revocation.
    open.send(Message::text(ws_command(
        "late",
        "project.get",
        "p1",
        0,
        "",
    )))
    .ok();
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut closed = false;
    while Instant::now() < deadline {
        match open.read() {
            Ok(Message::Text(text)) => {
                let v = Value::parse(&text).unwrap();
                assert!(
                    !v.as_object().is_ok_and(|o| o.contains_key("result")),
                    "revoked session served a result: {v:?}"
                );
            }
            Ok(Message::Close(_)) | Err(tungstenite::Error::ConnectionClosed) => {
                closed = true;
                break;
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => {
                closed = true;
                break;
            }
        }
    }
    assert!(closed, "open socket closed after revoke");

    // Revocation survives a daemon restart and the data is unchanged.
    let port = daemon.port;
    drop(daemon);
    let daemon = start(&root, port);
    let stream = std::net::TcpStream::connect(("127.0.0.1", daemon.port)).unwrap();
    let mut request = format!("ws://127.0.0.1:{}/kcp", daemon.port)
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "Origin",
        HeaderValue::from_str(&format!("http://127.0.0.1:{}", daemon.port)).unwrap(),
    );
    request.headers_mut().insert(
        "Authorization",
        HeaderValue::from_str(&format!("Bearer {old}")).unwrap(),
    );
    assert!(tungstenite::client::client(request, stream).is_err());

    let fresh = web_token(&root, "p1");
    let mut web = connect_ws(daemon.port, &fresh);
    let got = result(&ws_call(
        &mut web,
        &ws_command("get", "project.get", "p1", 0, ""),
        "get",
    ));
    let project_event = got
        .get("project")
        .and_then(|v| v.as_object().ok())
        .expect("project event");
    assert_eq!(num(project_event, "rev"), before);
    assert_eq!(native_project_rev(&root, "p1"), before);
}

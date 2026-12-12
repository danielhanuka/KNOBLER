//! T11 acceptance: `kn` and a scripted WebSocket client disconnect and
//! reconnect to a daemon on a temporary data root (one service, persistent
//! data); cross-origin and DNS-rebinding probes are refused; `kn doctor`
//! names seeded faults. Needs `knoblerd` built beside `kn`
//! (`cargo build -p knoblerd` before `cargo test -p kn`).

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpStream},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use tungstenite::{Message, WebSocket, client::IntoClientRequest, http::HeaderValue};

const KN: &str = env!("CARGO_BIN_EXE_kn");

fn knoblerd() -> PathBuf {
    let path = Path::new(KN).with_file_name("knoblerd");
    assert!(
        path.exists(),
        "build the daemon first: cargo build -p knoblerd ({})",
        path.display()
    );
    path
}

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

/// A PATH whose first `ollama` always answers. The daemon probes the runtime it finds, so without
/// this the doctor result depends on whether the host has Ollama installed and serving.
fn path_with_fake_ollama(root: &Path) -> std::ffi::OsString {
    let bin = root.with_file_name("fake-bin");
    fs::create_dir_all(&bin).unwrap();
    let ollama = bin.join("ollama");
    fs::write(&ollama, "#!/bin/sh\necho 'ollama version is 0.0.0'\n").unwrap();
    fs::set_permissions(&ollama, fs::Permissions::from_mode(0o700)).unwrap();
    let host = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&host))).unwrap()
}

fn start(root: &Path, port: u16, extra: &[&str]) -> Daemon {
    let mut child = Command::new(knoblerd())
        .env("PATH", path_with_fake_ollama(root))
        .arg("--root")
        .arg(root)
        .arg("--port")
        .arg(port.to_string())
        .args(extra)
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
    println!("daemon ready: {}", ready.trim());
    Daemon { child, port }
}

fn kn(root: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(KN)
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn number(json: &str, key: &str) -> u64 {
    json.split(&format!("\"{key}\":"))
        .nth(1)
        .expect(json)
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

fn connect(port: u16, token: &str) -> WebSocket<TcpStream> {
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
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let (socket, response) = tungstenite::client::client(request, stream).unwrap();
    assert_eq!(response.status(), 101);
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    socket
}

fn command(id: &str, method: &str, project: &str, extra: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":"{id}","method":"{method}","params":{{"op_id":"{id}","project_id":"{project}","expected_rev":0,"schema":"0.0"{extra}}}}}"#
    )
}

/// Collects text messages until `count` arrive or two seconds pass.
fn receive(socket: &mut WebSocket<TcpStream>, count: usize) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut messages = Vec::new();
    while messages.len() < count && Instant::now() < deadline {
        match socket.read() {
            Ok(Message::Text(text)) => messages.push(text.to_string()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(error) => panic!("websocket: {error}"),
        }
    }
    messages
}

/// Sends a raw HTTP request and returns the status code.
fn probe(port: u16, name: &str, request: &str) -> u16 {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = Vec::new();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut buffer = [0u8; 4096];
    while let Ok(count) = stream.read(&mut buffer) {
        if count == 0 {
            break;
        }
        response.extend_from_slice(&buffer[..count]);
        if response.windows(4).any(|window| window == b"\r\n\r\n")
            && response.starts_with(b"HTTP/1.1 101")
        {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    let text = String::from_utf8_lossy(&response);
    let status = text
        .get(9..12)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").trim();
    println!("probe {name}: {status} {body}");
    status
}

fn upgrade(host: &str, origin: Option<&str>, auth: Option<&str>) -> String {
    let mut request = format!(
        "GET /kcp HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
    );
    if let Some(origin) = origin {
        request.push_str(&format!("Origin: {origin}\r\n"));
    }
    if let Some(token) = auth {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    request + "\r\n"
}

#[test]
fn clients_reconnect_probes_fail_closed_and_doctor_names_faults() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    let root = root.as_path();

    // One service per data root.
    let mut daemon = start(root, 0, &[]);
    let port = daemon.port;
    let second = Command::new(knoblerd())
        .arg("--root")
        .arg(root)
        .output()
        .unwrap();
    println!(
        "second instance: exit {:?} {}",
        second.status.code(),
        String::from_utf8_lossy(&second.stderr).trim()
    );
    assert_eq!(second.status.code(), Some(75));
    let (_, out, _) = kn(root, &["service", "start"]);
    assert!(out.contains("כבר פועל"), "{out}");
    let socket = root.join("daemon.sock");
    assert_eq!(fs::metadata(&socket).unwrap().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(root).unwrap().mode() & 0o777, 0o700);
    println!("socket mode 0600, root mode 0700");

    let (code, out, err) = kn(
        root,
        &[
            "project",
            "create",
            "--project",
            "p1",
            "--payload",
            r#"{"name":"שלום"}"#,
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(number(&out, "seq"), 1);
    let (code, url, _) = kn(root, &["web", "--project", "p1"]);
    assert_eq!(code, 0);
    let token = url.trim().rsplit("token=").next().unwrap().to_owned();

    // Scripted WebSocket client: replay, live delivery, forced disconnect, exact resume.
    let mut ws = connect(port, &token);
    ws.send(Message::text(command(
        "s1",
        "events.subscribe",
        "p1",
        r#","from_seq":0"#,
    )))
    .unwrap();
    let messages = receive(&mut ws, 2);
    assert!(
        messages[0].contains(r#""id":"s1""#) && messages[0].contains("result"),
        "{messages:?}"
    );
    assert_eq!(number(&messages[1], "seq"), 1);
    let (code, _, err) = kn(
        root,
        &[
            "project",
            "update",
            "--project",
            "p1",
            "--rev",
            "1",
            "--payload",
            r#"{"name":"b"}"#,
        ],
    );
    assert_eq!(code, 0, "{err}");
    let live = receive(&mut ws, 1);
    assert_eq!(number(&live[0], "seq"), 2);
    println!("ws live event seq 2 delivered");
    ws.get_ref().shutdown(Shutdown::Both).unwrap(); // forced disconnect, no close frame
    drop(ws);
    for rev in [2, 3] {
        let (code, _, err) = kn(
            root,
            &[
                "project",
                "update",
                "--project",
                "p1",
                "--rev",
                &rev.to_string(),
                "--payload",
                "{}",
            ],
        );
        assert_eq!(code, 0, "{err}");
    }
    let mut ws = connect(port, &token);
    ws.send(Message::text(command(
        "s2",
        "events.subscribe",
        "p1",
        r#","from_seq":2"#,
    )))
    .unwrap();
    let resumed = receive(&mut ws, 4);
    let seqs: Vec<u64> = resumed[1..]
        .iter()
        .map(|event| number(event, "seq"))
        .collect();
    println!("ws resumed after forced disconnect from_seq 2: {seqs:?}");
    assert_eq!(seqs, [3, 4], "{resumed:?}");

    // Session is bound to its project and may not mint new sessions.
    ws.send(Message::text(command(
        "x1",
        "events.subscribe",
        "p2",
        r#","from_seq":0"#,
    )))
    .unwrap();
    ws.send(Message::text(command("x2", "local.web_session", "p1", "")))
        .unwrap();
    let refused = receive(&mut ws, 2);
    println!("ws cross-project / local method: {refused:?}");
    assert!(
        refused
            .iter()
            .all(|message| message.contains("not_authorized")),
        "{refused:?}"
    );
    drop(ws);

    // Probes against the loopback gateway.
    let host = format!("127.0.0.1:{port}");
    let origin = format!("http://127.0.0.1:{port}");
    let get = |host: &str, extra: &str| format!("GET / HTTP/1.1\r\nHost: {host}\r\n{extra}\r\n");
    let bearer = format!("Authorization: Bearer {token}\r\n");
    assert_eq!(
        probe(port, "control GET / with session", &get(&host, &bearer)),
        200
    );
    assert_eq!(
        probe(
            port,
            "control upgrade with session",
            &upgrade(&host, Some(&origin), Some(&token))
        ),
        101
    );
    assert_eq!(
        probe(
            port,
            "DNS rebinding GET (Host evil.example)",
            &get(&format!("evil.example:{port}"), &bearer)
        ),
        421
    );
    assert_eq!(
        probe(
            port,
            "DNS rebinding upgrade (Host evil.example)",
            &upgrade(&format!("evil.example:{port}"), Some(&origin), Some(&token))
        ),
        421
    );
    assert_eq!(
        probe(port, "forged Host without port", &get("127.0.0.1", &bearer)),
        421
    );
    assert_eq!(
        probe(
            port,
            "missing Host",
            &format!("GET / HTTP/1.1\r\n{bearer}\r\n")
        ),
        421
    );
    assert_eq!(
        probe(
            port,
            "duplicate Host",
            &get(&host, &format!("Host: evil.example\r\n{bearer}"))
        ),
        400
    );
    assert_eq!(
        probe(
            port,
            "foreign Origin GET",
            &get(&host, &format!("Origin: http://evil.example\r\n{bearer}"))
        ),
        403
    );
    assert_eq!(
        probe(
            port,
            "foreign Origin upgrade",
            &upgrade(&host, Some("http://evil.example"), Some(&token))
        ),
        403
    );
    assert_eq!(
        probe(
            port,
            "null Origin upgrade",
            &upgrade(&host, Some("null"), Some(&token))
        ),
        403
    );
    assert_eq!(
        probe(
            port,
            "upgrade without Origin",
            &upgrade(&host, None, Some(&token))
        ),
        403
    );
    assert_eq!(
        probe(
            port,
            "unauthenticated upgrade",
            &upgrade(&host, Some(&origin), None)
        ),
        401
    );
    assert_eq!(
        probe(
            port,
            "forged token upgrade",
            &upgrade(&host, Some(&origin), Some(&"0".repeat(64)))
        ),
        401
    );
    assert_eq!(probe(port, "unauthenticated GET", &get(&host, "")), 401);

    // Close every client, stop the service abruptly, start it again: same data,
    // the same web session reconnects and the CLI needs no state of its own.
    daemon.child.kill().unwrap();
    daemon.child.wait().unwrap();
    let (code, out, _) = kn(root, &["doctor"]);
    println!("doctor with the service down (exit {code}):\n{out}");
    assert_eq!(code, 1);
    assert!(out.contains("✗ שירות (knoblerd)"), "{out}");
    let mut daemon = start(root, port, &[]);
    assert_eq!(daemon.port, port);
    let (code, out, _) = kn(root, &["project", "get", "--project", "p1"]);
    assert_eq!(code, 0);
    assert_eq!(number(&out, "rev"), 4);
    println!("after restart project.get rev 4: {}", out.trim());
    let mut ws = connect(port, &token);
    ws.send(Message::text(command(
        "s3",
        "events.subscribe",
        "p1",
        r#","from_seq":4"#,
    )))
    .unwrap();
    assert_eq!(receive(&mut ws, 2).len(), 1, "no replay past the cursor");
    let (code, _, _) = kn(
        root,
        &[
            "project",
            "update",
            "--project",
            "p1",
            "--rev",
            "4",
            "--payload",
            "{}",
        ],
    );
    assert_eq!(code, 0);
    let live = receive(&mut ws, 1);
    assert_eq!(number(&live[0], "seq"), 5);
    println!("ws reconnected after daemon restart, live seq 5");
    drop(ws);
    let again = Command::new(knoblerd())
        .arg("--root")
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        again.status.code(),
        Some(75),
        "still one service after restart"
    );

    // kn doctor: healthy, then each seeded fault is named with a next step.
    let (code, out, _) = kn(root, &["doctor"]);
    println!("doctor healthy (exit {code}):\n{out}");
    assert_eq!(code, 0);
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o666)).unwrap();
    let (code, out, _) = kn(root, &["doctor"]);
    println!("doctor with socket mode 0666 (exit {code}):\n{out}");
    assert_eq!(code, 1);
    assert!(
        out.contains("✗ שקע (socket)") && out.contains("אינו פרטי"),
        "{out}"
    );
    let (code, _, err) = kn(root, &["project", "get", "--project", "p1"]);
    println!("kn refuses an unsafe socket (exit {code}): {}", err.trim());
    assert_eq!(code, 77);
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();

    let journal = rusqlite::Connection::open(root.join("store/journal.sqlite3")).unwrap();
    journal
        .execute_batch(
            "DROP TRIGGER journal_no_update; UPDATE journal SET kind='forged' WHERE seq=1;",
        )
        .unwrap();
    drop(journal);
    let (code, out, _) = kn(root, &["doctor"]);
    println!("doctor with a tampered journal row (exit {code}):\n{out}");
    assert_eq!(code, 1);
    assert!(
        out.contains("✗ שלמות המאגר") && out.contains("event hash chain"),
        "{out}"
    );
    daemon.child.kill().unwrap();

    let other = temporary.path().join("adapter-root");
    let _faulty = start(&other, 0, &["--adapter", "sim:crash_after_side_effect"]);
    let (code, out, _) = kn(&other, &["doctor"]);
    println!("doctor with a crashing adapter (exit {code}):\n{out}");
    assert_eq!(code, 1);
    assert!(
        out.contains("✗ מתאם (adapter)") && out.contains("outcome_unknown"),
        "{out}"
    );
}

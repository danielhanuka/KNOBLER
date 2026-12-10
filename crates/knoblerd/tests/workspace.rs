//! T52 acceptance through KCP on the real daemon binary and a real Git repo:
//! find-in-project, stage-hunk and go-to-definition; a PTY and its scrollback
//! survive the client connection closing. PTY checks skip (printing
//! `SKIPPED`) where an OS sandbox forbids pseudo-terminals; set
//! `KNOBLER_REQUIRE_PTY=1` to make that a failure.

use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use knobler_proto::{Object, Value};

const DAEMON: &str = env!("CARGO_BIN_EXE_knoblerd");

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(root: &Path) -> Daemon {
    let mut child = Command::new(DAEMON)
        .arg("--root")
        .arg(root)
        .arg("--port")
        .arg("0")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert!(ready.contains("socket"), "{ready}");
    Daemon(child)
}

fn s(v: &str) -> Value {
    Value::String(v.into())
}
fn n(v: u64) -> Value {
    Value::Number(v.to_string())
}

fn call(client: &mut knoblerd::Client, method: &str, payload: Vec<(&str, Value)>) -> Object {
    let mut params = knoblerd::params("op-1", "proj", 0);
    params.insert(
        "payload".into(),
        Value::Object(
            payload
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        ),
    );
    let response = client.call(method, params, |_| {}).unwrap();
    let response = response.as_object().unwrap();
    assert!(response.get("error").is_none(), "{method}: {response:?}");
    match response.get("result") {
        Some(Value::Object(result)) => result.clone(),
        other => panic!("{other:?}"),
    }
}

fn error_of(client: &mut knoblerd::Client, method: &str, payload: Vec<(&str, Value)>) -> bool {
    let mut params = knoblerd::params("op-1", "proj", 0);
    params.insert(
        "payload".into(),
        Value::Object(
            payload
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        ),
    );
    let response = client.call(method, params, |_| {}).unwrap();
    response.as_object().unwrap().contains_key("error")
}

fn list<'a>(result: &'a Object, key: &str) -> &'a Vec<Value> {
    match result.get(key) {
        Some(Value::Array(items)) => items,
        other => panic!("{key}: {other:?}"),
    }
}

fn field(item: &Value, key: &str) -> String {
    match item.as_object().unwrap().get(key) {
        Some(Value::String(v) | Value::Number(v)) => v.clone(),
        other => panic!("{key}: {other:?}"),
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "{args:?}");
}

fn repo(dir: &Path) {
    fs::create_dir_all(dir.join("src")).unwrap();
    let body: String = (1..=40).map(|i| format!("// filler {i}\n")).collect();
    fs::write(
        dir.join("src/lib.rs"),
        format!("pub fn compute() -> u8 {{ 1 }}\n{body}"),
    )
    .unwrap();
    fs::write(dir.join("src/main.rs"), "fn main() {\n    compute();\n}\n").unwrap();
    git(dir, &["init", "-q"]);
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "init"]);
}

fn connect(root: &Path) -> knoblerd::Client {
    knoblerd::Client::connect(root).unwrap()
}

fn data_root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    dir
}

#[test]
fn search_stage_hunk_and_definition_through_kcp() {
    let root = data_root();
    let work = tempfile::tempdir().unwrap();
    let work_path = work.path().canonicalize().unwrap();
    repo(&work_path);
    let _daemon = start(root.path());
    let mut client = connect(root.path());

    assert!(
        error_of(&mut client, "workspace.search", vec![("query", s("x"))]),
        "not opened yet"
    );
    call(
        &mut client,
        "workspace.open",
        vec![("root", s(work_path.to_str().unwrap()))],
    );

    // Find in project.
    let found = call(
        &mut client,
        "workspace.search",
        vec![("query", s("COMPUTE"))],
    );
    let hits = list(&found, "hits");
    assert_eq!(hits.len(), 2);
    assert_eq!(
        (field(&hits[0], "path"), field(&hits[0], "line")),
        ("src/lib.rs".into(), "1".into())
    );
    assert_eq!(
        (field(&hits[1], "path"), field(&hits[1], "line")),
        ("src/main.rs".into(), "2".into())
    );

    // File tree and watch.
    let tree = call(
        &mut client,
        "workspace.files.tree",
        vec![("path", s("src"))],
    );
    assert_eq!(list(&tree, "entries").len(), 2);
    assert!(matches!(
        call(&mut client, "workspace.files.watch", vec![]).get("baseline"),
        Some(Value::Bool(true))
    ));

    // Two edits far apart give two hunks; stage only the second.
    let lib = fs::read_to_string(work_path.join("src/lib.rs")).unwrap();
    let edited = lib
        .replace("{ 1 }", "{ 2 }")
        .replace("// filler 40\n", "// filler 40 CHANGED\n");
    fs::write(work_path.join("src/lib.rs"), edited).unwrap();
    let changes = call(&mut client, "workspace.files.watch", vec![]);
    assert_eq!(list(&changes, "modified").len(), 1);
    assert!(matches!(&list(&changes, "modified")[0], Value::String(p) if p == "src/lib.rs"));

    let status = call(&mut client, "workspace.git.status", vec![]);
    assert_eq!(field(&list(&status, "files")[0], "unstaged"), "M");
    let hunks = call(
        &mut client,
        "workspace.git.hunks",
        vec![("path", s("src/lib.rs"))],
    );
    assert_eq!(list(&hunks, "hunks").len(), 2);
    call(
        &mut client,
        "workspace.git.stage_hunk",
        vec![("path", s("src/lib.rs")), ("index", n(1))],
    );
    let staged = call(
        &mut client,
        "workspace.git.hunks",
        vec![("path", s("src/lib.rs")), ("staged", Value::Bool(true))],
    );
    assert_eq!(list(&staged, "hunks").len(), 1);
    assert!(field(&list(&staged, "hunks")[0], "text").contains("+// filler 40 CHANGED"));
    let rest = call(
        &mut client,
        "workspace.git.hunks",
        vec![("path", s("src/lib.rs"))],
    );
    assert_eq!(list(&rest, "hunks").len(), 1);
    assert!(field(&list(&rest, "hunks")[0], "text").contains("+pub fn compute() -> u8 { 2 }"));
    // Cross-check against git itself.
    let cached = Command::new("git")
        .arg("-C")
        .arg(&work_path)
        .args(["diff", "--cached", "--stat"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&cached.stdout).contains("src/lib.rs"));

    // Go to definition (no language server installed for this test: lexical fallback).
    call(
        &mut client,
        "workspace.lsp.configure",
        vec![
            ("ext", s("rs")),
            ("command", Value::Array(vec![s("/nonexistent-lsp")])),
        ],
    );
    let def = call(
        &mut client,
        "workspace.lsp.definition",
        vec![
            ("path", s("src/main.rs")),
            ("line", n(1)),
            ("character", n(6)),
        ],
    );
    let at = &list(&def, "locations")[0];
    assert_eq!(
        (field(at, "path"), field(at, "line"), field(at, "source")),
        ("src/lib.rs".into(), "0".into(), "lexical".into())
    );

    // Paths cannot leave the project.
    assert!(error_of(
        &mut client,
        "workspace.files.tree",
        vec![("path", s("../.."))]
    ));
    assert!(error_of(
        &mut client,
        "workspace.git.stage",
        vec![("path", s("/etc/passwd"))]
    ));
}

const FAKE_LSP: &str = r#"
import sys, json
def read():
    n = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line: sys.exit(0)
        if line.strip() == b"": break
        if line.lower().startswith(b"content-length:"): n = int(line.split(b":")[1])
    return json.loads(sys.stdin.buffer.read(n))
def send(m):
    b = json.dumps(m).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(b) + b); sys.stdout.buffer.flush()
while True:
    m = read()
    if m.get("method") == "initialize":
        send({"jsonrpc": "2.0", "id": m["id"], "result": {"capabilities": {"definitionProvider": True}}})
    elif m.get("method") == "textDocument/didOpen":
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": m["params"]["textDocument"]["uri"], "diagnostics": [{"message": "fake problem", "severity": 1, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}}]}})
    elif m.get("method") == "textDocument/definition":
        send({"jsonrpc": "2.0", "id": m["id"], "result": [{"uri": m["params"]["textDocument"]["uri"].rsplit("/", 1)[0] + "/target.py", "range": {"start": {"line": 6, "character": 4}, "end": {"line": 6, "character": 9}}}]})
"#;

#[test]
fn language_server_broker_speaks_lsp() {
    let root = data_root();
    let work = tempfile::tempdir().unwrap();
    let work_path = work.path().canonicalize().unwrap();
    fs::write(work_path.join("a.py"), "x = thing()\n").unwrap();
    fs::write(
        work_path.join("target.py"),
        "\n\n\n\n\n\n    def thing(): pass\n",
    )
    .unwrap();
    fs::write(work_path.join("fake_lsp.py"), FAKE_LSP).unwrap();
    let _daemon = start(root.path());
    let mut client = connect(root.path());
    call(
        &mut client,
        "workspace.open",
        vec![("root", s(work_path.to_str().unwrap()))],
    );
    call(
        &mut client,
        "workspace.lsp.configure",
        vec![
            ("ext", s("py")),
            (
                "command",
                Value::Array(vec![s("python3"), s("fake_lsp.py")]),
            ),
        ],
    );
    let def = call(
        &mut client,
        "workspace.lsp.definition",
        vec![("path", s("a.py")), ("line", n(0)), ("character", n(6))],
    );
    let at = &list(&def, "locations")[0];
    assert_eq!(
        (
            field(at, "path"),
            field(at, "line"),
            field(at, "character"),
            field(at, "source")
        ),
        ("target.py".into(), "6".into(), "4".into(), "lsp".into())
    );
    let diagnostics = call(
        &mut client,
        "workspace.lsp.diagnostics",
        vec![("path", s("a.py"))],
    );
    assert!(field(&list(&diagnostics, "diagnostics")[0], "message").contains("fake problem"));
}

fn pty_available() -> bool {
    !knobler_workspace::pty::skip_tests()
}

fn read_until(client: &mut knoblerd::Client, id: &str, needle: &str) -> String {
    for _ in 0..200 {
        let chunk = call(
            client,
            "workspace.pty.read",
            vec![("id", s(id)), ("from", n(0))],
        );
        let text = field(&Value::Object(chunk), "text");
        if text.contains(needle) {
            return text;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("never saw {needle:?}");
}

#[test]
fn terminal_and_scrollback_survive_client_close() {
    if !pty_available() {
        return;
    }
    let root = data_root();
    let work = tempfile::tempdir().unwrap();
    let work_path = work.path().canonicalize().unwrap();
    let _daemon = start(root.path());
    let mut first = connect(root.path());
    call(
        &mut first,
        "workspace.open",
        vec![("root", s(work_path.to_str().unwrap()))],
    );
    let id = field(
        &Value::Object(call(
            &mut first,
            "workspace.pty.start",
            vec![("argv", Value::Array(vec![s("/bin/sh")]))],
        )),
        "id",
    );
    call(
        &mut first,
        "workspace.pty.write",
        vec![("id", s(&id)), ("data", s("echo scroll-$((20+22))\n"))],
    );
    read_until(&mut first, &id, "scroll-42");
    drop(first); // the app closes

    let mut second = connect(root.path());
    call(
        &mut second,
        "workspace.open",
        vec![("root", s(work_path.to_str().unwrap()))],
    );
    let listed = call(&mut second, "workspace.pty.list", vec![]);
    assert_eq!(list(&listed, "terminals").len(), 1);
    assert!(read_until(&mut second, &id, "scroll-42").contains("scroll-42"));
    call(
        &mut second,
        "workspace.pty.write",
        vec![("id", s(&id)), ("data", s("echo still-alive\n"))],
    );
    read_until(&mut second, &id, "still-alive");
    call(&mut second, "workspace.pty.close", vec![("id", s(&id))]);
}

#[test]
#[ignore = "needs rust-analyzer on PATH; run with --ignored"]
fn real_rust_analyzer_definition() {
    let root = data_root();
    let work = tempfile::tempdir().unwrap();
    let work_path = work.path().canonicalize().unwrap();
    fs::create_dir_all(work_path.join("src")).unwrap();
    fs::write(
        work_path.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(
        work_path.join("src/lib.rs"),
        "pub fn compute() -> u8 { 1 }\npub fn user() -> u8 { compute() }\n",
    )
    .unwrap();
    let _daemon = start(root.path());
    let mut client = connect(root.path());
    call(
        &mut client,
        "workspace.open",
        vec![("root", s(work_path.to_str().unwrap()))],
    );
    let mut source = String::new();
    for _ in 0..20 {
        let def = call(
            &mut client,
            "workspace.lsp.definition",
            vec![
                ("path", s("src/lib.rs")),
                ("line", n(1)),
                ("character", n(26)),
            ],
        );
        source = field(&list(&def, "locations")[0], "source");
        if source == "lsp" {
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(source, "lsp");
}

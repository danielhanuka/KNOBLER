//! T114: the installed daemon runs approved work for any registered project.
//!
//! The built `knoblerd` is started with only `--root` and `--port` under the environment launchd
//! gives a LaunchAgent (no `KNOBLER_*` variable, the minimal `PATH`). Two temporary Git projects
//! are registered over the socket; each one's goal is approved and started, and the change lands on
//! that project's own integration branch while the other project is untouched.

use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

use knobler_proto::{Object, Value, Wire};
use knoblerd::Client;

const DAEMON: &str = env!("CARGO_BIN_EXE_knoblerd");

/// What launchd hands a LaunchAgent: a private `HOME` and the system `PATH`, nothing else.
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

fn launchd_env(command: &mut Command, home: &Path, path: &str) {
    command
        .env_clear()
        .env("HOME", home)
        .env("USER", "knobler")
        .env("PATH", path)
        .env("SHELL", "/bin/zsh")
        .env("TMPDIR", std::env::temp_dir());
}

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(root: &Path, home: &Path) -> Daemon {
    start_with_path(root, home, SYSTEM_PATH)
}

/// The daemon as a LaunchAgent starts it, with the `PATH` its plist carries.
fn start_with_path(root: &Path, home: &Path, path: &str) -> Daemon {
    let mut command = Command::new(DAEMON);
    launchd_env(&mut command, home, path);
    let mut child = command
        .arg("--root")
        .arg(root)
        .args(["--port", "0"])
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

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn repo(base: &Path, name: &str) -> PathBuf {
    let repo = base.join(name);
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("README.md"), format!("{name}\n")).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "seed"]);
    repo
}

/// Every file name and byte under `dir`, `.git` excluded: the checked-out tree.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|name| name == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.push((
                    path.strip_prefix(root).unwrap().display().to_string(),
                    fs::read(&path).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

struct Session {
    client: Client,
    counter: u32,
}

impl Session {
    fn connect(root: &Path) -> Self {
        Self {
            client: Client::connect(root).unwrap(),
            counter: 0,
        }
    }

    /// Sends one command; returns the response and the events that arrived before it.
    fn call(
        &mut self,
        method: &str,
        project: &str,
        rev: u64,
        payload: Option<Object>,
    ) -> (Value, Vec<Value>) {
        self.counter += 1;
        let op = format!("{method}-{project}-{}", self.counter);
        let mut params = knoblerd::params(&op, project, rev);
        if let Some(payload) = payload {
            params.insert("payload".into(), Value::Object(payload));
        }
        let mut events = Vec::new();
        let response = self
            .client
            .call(method, params, |event| events.push(event))
            .unwrap();
        (response, events)
    }

    fn ok(&mut self, method: &str, project: &str, rev: u64, payload: Option<Object>) -> Object {
        let (response, _) = self.call(method, project, rev, payload);
        match response.as_object().unwrap().get("result") {
            Some(Value::Object(result)) => result.clone(),
            _ => panic!("{method} failed: {}", response.to_json()),
        }
    }
}

fn text(object: &Object, key: &str) -> String {
    String::decode(&object[key]).unwrap_or_else(|_| panic!("{key} in {object:?}"))
}

fn number(object: &Object, key: &str) -> u64 {
    u64::decode(&object[key]).unwrap_or_else(|_| panic!("{key} in {object:?}"))
}

fn payload(pairs: &[(&str, &str)]) -> Object {
    let mut object = Object::new();
    for (key, value) in pairs {
        object.insert((*key).into(), (*value).to_owned().encode());
    }
    object
}

fn error_kind(response: &Value) -> String {
    let error = response.as_object().unwrap()["error"].as_object().unwrap();
    String::decode(&error["data"].as_object().unwrap()["kind"]).unwrap()
}

/// Kinds of the project's events, read the way a client does: subscribe from the start and
/// collect until the stream is quiet.
fn event_kinds(root: &Path, project: &str) -> Vec<String> {
    let mut client = Client::connect(root).unwrap();
    client
        .set_read_timeout(Some(std::time::Duration::from_millis(400)))
        .unwrap();
    let mut params = knoblerd::params("subscribe", project, 0);
    params.insert("from_seq".into(), 0u64.encode());
    client
        .send(&knoblerd::command("sub", "events.subscribe", params))
        .unwrap();
    let mut kinds = Vec::new();
    while let Ok(Some(value)) = client.recv() {
        if let Some(Value::String(kind)) = value.as_object().ok().and_then(|o| o.get("kind")) {
            kinds.push(kind.clone());
        }
    }
    kinds
}

/// These tests run real steps, which the daemon only does under host confinement; macOS will not
/// nest it, so inside another sandbox they fail loudly instead of passing without asserting.
/// They are `#[ignore]`d for that reason: run them outside a sandbox with `-- --ignored`.
fn require_confinement(base: &Path) {
    let support = knobler_sandbox::host::support_status(base);
    assert!(
        support.supported(),
        "host confinement cannot be applied here ({}); run this test outside a sandbox",
        support.detail
    );
}

#[test]
#[ignore = "needs host confinement: run outside a sandbox with --ignored"]
fn two_registered_projects_run_approved_work_in_their_own_roots() {
    let temporary = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(temporary.path()).unwrap();
    require_confinement(&base);
    let alpha = repo(&base, "alpha");
    let beta = repo(&base, "beta");
    let data = base.join("data");
    let _daemon = start(&data, &base);
    let mut session = Session::connect(&data);

    // Both projects are registered; neither goal has run yet.
    for (id, root) in [("alpha", &alpha), ("beta", &beta)] {
        session.ok(
            "project.create",
            id,
            0,
            Some(payload(&[("root", root.to_str().unwrap()), ("name", id)])),
        );
    }

    // Beta stays idle while alpha runs: its tree, branches and worktrees must not change.
    let beta_tree = tree(&beta);
    let beta_branches = git(&beta, &["branch", "--list"]);

    let mut landed: Vec<(&str, String)> = Vec::new();
    for (id, root) in [("alpha", &alpha), ("beta", &beta)] {
        let proposed = session.ok(
            "conversation.send",
            id,
            0,
            Some(payload(&[("text", "להוסיף בדיקות ולעדכן את התיעוד")])),
        );
        assert_eq!(text(&proposed, "state"), "proposed");
        let (response, _) = session.call(
            "plan.approve",
            id,
            number(&proposed, "rev"),
            Some(payload(&[
                ("plan_id", &text(&proposed, "plan_id")),
                ("digest", &text(&proposed, "digest")),
            ])),
        );
        let approved = match response.as_object().unwrap().get("result") {
            Some(Value::Object(result)) => result.clone(),
            _ => panic!("plan.approve failed: {}", response.to_json()),
        };
        assert!(number(&approved, "steps_done") >= 1, "{approved:?}");
        assert_eq!(number(&approved, "steps_failed"), 0, "{approved:?}");
        let started = session.ok("run.start", id, 0, None);
        assert_eq!(text(&started, "state"), "running");

        // The change is on this project's integration branch; its own branch is untouched.
        let tip = git(root, &["rev-parse", "refs/heads/knobler/integration"]);
        assert_ne!(tip, git(root, &["rev-parse", "refs/heads/main"]));
        let files = git(root, &["ls-tree", "-r", "--name-only", &tip]);
        assert!(
            files.lines().any(|file| file.starts_with("work/")),
            "{files}"
        );
        assert_eq!(git(root, &["status", "--porcelain"]), "", "{id}");

        // The persisted receipt: the landed commit is stored under this project's own state.
        let receipts: Vec<PathBuf> = fs::read_dir(
            fs::read_dir(data.join("exec"))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|dir| {
                    dir.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with(&format!("{id}-"))
                })
                .unwrap_or_else(|| panic!("no exec state for {id}"))
                .join("steps"),
        )
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "landed"))
        .collect();
        let commits: Vec<String> = receipts
            .iter()
            .map(|path| fs::read_to_string(path).unwrap().trim().to_owned())
            .collect();
        assert_eq!(
            commits.len() as u64,
            number(&approved, "steps_done"),
            "{id}"
        );
        assert!(commits.contains(&tip), "{id}: tip {tip} not in {commits:?}");

        // Progress and outcome reach a client that subscribes, in the project's own log.
        let kinds = event_kinds(&data, id);
        for kind in ["plan.approved", "step.started", "step.completed"] {
            assert!(kinds.iter().any(|k| k == kind), "{id}: {kinds:?}");
        }
        assert!(!kinds.iter().any(|k| k == "step.failed"), "{id}: {kinds:?}");

        // The other project is untouched by this run.
        if id == "alpha" {
            assert_eq!(tree(&beta), beta_tree);
            assert_eq!(git(&beta, &["branch", "--list"]), beta_branches);
            assert!(!beta.join(".knobler").exists());
            assert_eq!(git(&beta, &["worktree", "list"]).lines().count(), 1);
        } else {
            assert_eq!(
                git(&alpha, &["rev-parse", "refs/heads/knobler/integration"]),
                landed[0].1,
                "beta's run did not move alpha's branch"
            );
        }
        landed.push((id, tip));
    }
    assert_ne!(landed[0].1, landed[1].1);
    assert!(!git(&alpha, &["ls-tree", "-r", "--name-only", &landed[0].1]).contains("beta"));
}

/// The calls the Mac app sends that used to be refused as `policy_denied`; they need no
/// confinement, so this runs wherever the daemon does.
#[test]
fn client_calls_are_served_and_unknown_methods_are_unsupported() {
    let temporary = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(temporary.path()).unwrap();
    let alpha = repo(&base, "alpha");
    let beta = repo(&base, "beta");
    let data = base.join("data");
    let _daemon = start(&data, &base);
    let mut session = Session::connect(&data);
    for (id, root) in [("alpha", &alpha), ("beta", &beta)] {
        session.ok(
            "project.create",
            id,
            0,
            Some(payload(&[("root", root.to_str().unwrap()), ("name", id)])),
        );
    }
    // The calls the Mac app sends that used to be refused.
    let listed = session.ok("project.list", "local", 0, None);
    let Value::Array(projects) = &listed["projects"] else {
        panic!("{listed:?}")
    };
    let ids: Vec<String> = projects
        .iter()
        .map(|entry| text(entry.as_object().unwrap(), "project_id"))
        .collect();
    assert_eq!(ids, ["alpha", "beta"]);
    let opened = session.ok("project.open", "alpha", 0, None);
    assert!(number(&opened, "rev") >= 2);
    let conversation = session.ok(
        "conversation.create",
        "alpha",
        0,
        Some(payload(&[("locale", "he"), ("model", "sim")])),
    );
    assert_eq!(
        text(&conversation, "conversation_id"),
        "conversation:plan-1"
    );
    let models = session.ok("conversation.models", "alpha", 0, None);
    assert!(models.contains_key("adapters") && models.contains_key("models"));

    // An unknown or unimplemented method is typed `unsupported`, not `policy_denied`.
    for method in ["export.bundle", "project.teleport", "nothing.here"] {
        let (response, _) = session.call(method, "alpha", 0, None);
        assert_eq!(error_kind(&response), "unsupported", "{method}");
    }
}

/// The owner's run on a real local model (the lead runs it outside the sandbox):
/// `KNOBLER_LIVE_MODEL=<installed model> cargo test -p knoblerd --test projects -- --ignored`.
#[test]
#[ignore = "needs a running local Ollama"]
fn live_ollama_project_runs_through_the_installed_daemon() {
    let model = std::env::var("KNOBLER_LIVE_MODEL").expect("KNOBLER_LIVE_MODEL");
    let temporary = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(temporary.path()).unwrap();
    let project = base.join("live");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(project.join("test")).unwrap();
    fs::write(
        project.join("src/greet.js"),
        "function greeting() { return \"Hello\"; }\nmodule.exports = { greeting };\n",
    )
    .unwrap();
    fs::write(
        project.join("test/greet.test.js"),
        "const test = require(\"node:test\");\nconst assert = require(\"node:assert\");\n\
         const { greeting } = require(\"../src/greet\");\n\
         test(\"greeting\", () => assert.strictEqual(greeting(), \"Hello\"));\n",
    )
    .unwrap();
    fs::write(
        project.join("package.json"),
        "{\"name\":\"demo\",\"scripts\":{\"test\":\"node --test\"}}\n",
    )
    .unwrap();
    git(&project, &["init", "-q", "-b", "main"]);
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "-q", "-m", "seed"]);
    let data = base.join("data");
    let login = knoblerd::login_shell_path().expect("the owner's login-shell PATH");
    let _daemon = start_with_path(&data, &base, &format!("{login}:{SYSTEM_PATH}"));
    let mut session = Session::connect(&data);
    session.ok(
        "project.create",
        "live",
        0,
        Some(payload(&[("root", project.to_str().unwrap())])),
    );
    // Offered over KCP, then chosen through a conversation.
    let models = session.ok("conversation.models", "live", 0, None);
    assert!(
        matches!(&models["models"], Value::Array(items) if items.iter().any(|m| String::decode(m).as_deref() == Ok("ollama"))),
        "ollama is not offered: {models:?}"
    );
    session.ok(
        "conversation.create",
        "live",
        0,
        Some(payload(&[("model", &format!("ollama:{model}"))])),
    );
    let proposed = session.ok(
        "conversation.send",
        "live",
        0,
        Some(payload(&[(
            "text",
            "Change the greeting returned by src/greet.js from \"Hello\" to \"Shalom\" and add a \
             test in test/ that asserts the new text.",
        )])),
    );
    let mut approve = payload(&[
        ("plan_id", &text(&proposed, "plan_id")),
        ("digest", &text(&proposed, "digest")),
    ]);
    let mut result = session.ok(
        "plan.approve",
        "live",
        number(&proposed, "rev"),
        Some(approve.clone()),
    );
    // The model's output is untrusted input for a shell sink: the owner answers each Ask.
    for _ in 0..8 {
        let Some(ask) = result
            .get("approval_id")
            .map(|v| String::decode(v).unwrap())
        else {
            break;
        };
        approve.clear();
        result = session.ok(
            "approval.answer",
            "live",
            0,
            Some(payload(&[("approval_id", &ask), ("decision", "approve")])),
        );
    }
    assert!(number(&result, "steps_done") >= 1, "{result:?}");
    let tip = git(&project, &["rev-parse", "refs/heads/knobler/integration"]);
    assert!(git(&project, &["show", &format!("{tip}:src/greet.js")]).contains("Shalom"));
}

/// A package.json project whose gate is `npm test`, plus a plain `npm` stand-in in `bin`.
fn npm_project(base: &Path) -> PathBuf {
    let project = repo(base, "node-app");
    fs::write(
        project.join("package.json"),
        "{\"name\":\"demo\",\"scripts\":{\"test\":\"true\"}}\n",
    )
    .unwrap();
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "-q", "-m", "package"]);
    project
}

fn approve_goal(session: &mut Session, id: &str) -> Value {
    let proposed = session.ok(
        "conversation.send",
        id,
        0,
        Some(payload(&[("text", "להוסיף בדיקות ולעדכן את התיעוד")])),
    );
    session
        .call(
            "plan.approve",
            id,
            number(&proposed, "rev"),
            Some(payload(&[
                ("plan_id", &text(&proposed, "plan_id")),
                ("digest", &text(&proposed, "digest")),
            ])),
        )
        .0
}

#[test]
#[ignore = "needs host confinement: run outside a sandbox with --ignored"]
fn a_path_passed_the_way_the_launch_agent_passes_it_makes_the_gate_run() {
    let temporary = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(temporary.path()).unwrap();
    require_confinement(&base);
    let toolchain = base.join("toolchain");
    fs::create_dir(&toolchain).unwrap();
    let npm = toolchain.join("npm");
    fs::write(&npm, "#!/bin/sh\nexit 0\n").unwrap();
    std::os::unix::fs::PermissionsExt::set_mode(
        &mut fs::metadata(&npm).unwrap().permissions(),
        0o755,
    );
    fs::set_permissions(&npm, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let project = npm_project(&base);
    let data = base.join("data");
    let _daemon = start_with_path(
        &data,
        &base,
        &format!("{}:{SYSTEM_PATH}", toolchain.display()),
    );
    let mut session = Session::connect(&data);
    session.ok(
        "project.create",
        "app",
        0,
        Some(payload(&[("root", project.to_str().unwrap())])),
    );
    let response = approve_goal(&mut session, "app");
    let result = response.as_object().unwrap()["result"].as_object().unwrap();
    assert!(number(result, "steps_done") >= 1, "{result:?}");
    assert_ne!(
        git(&project, &["rev-parse", "refs/heads/knobler/integration"]),
        git(&project, &["rev-parse", "refs/heads/main"])
    );
}

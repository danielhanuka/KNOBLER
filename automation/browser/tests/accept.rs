//! AUT-01: a headless fixture workflow runs, STOP halts its process tree,
//! and a revoked grant is still denied after the broker is opened again.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use knobler_browser::{
    Action, Broker, EMPTY_COOKIES, Error, Grant, RunStatus, Source, Step, Workflow, demo, hold,
    launch_live_browser, run_acceptance, two_pages_with_gate,
};

fn bin() -> PathBuf {
    let exe = std::env::current_exe().expect("test executable");
    let profile = if exe.components().any(|c| c.as_os_str() == "release") {
        "release"
    } else {
        "debug"
    };
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(profile)
        .join("knobler-browser");
    assert!(path.is_file(), "missing {}", path.display());
    path
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn scratch(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(1);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("t60-scratch")
        .join(format!("{name}-{n}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn site(id: &str, actions: &[Action]) -> Grant {
    Grant::parse(id, "fixture://site/", actions).unwrap()
}

fn browse() -> Vec<Action> {
    vec![Action::Navigate, Action::Read, Action::Click]
}

#[test]
fn headless_fixture_workflow_runs() {
    let dir = scratch("workflow");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let report = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Completed, "{}", report.render());
    assert_eq!(report.steps_completed, 5);
    assert!(
        report
            .reads
            .iter()
            .any(|(id, v)| id == "result" && v == "workflow-ok")
    );
    assert!(
        report
            .reads
            .iter()
            .any(|(id, v)| id == "body" && v == "second-page")
    );
    assert_eq!(broker.cookies().unwrap(), EMPTY_COOKIES);
    let worker = report.worker_pid.expect("worker pid");
    assert!(!knobler_browser_pid_alive(worker));
    assert!(dir.join("user-data").is_dir());
    assert!(dir.join("marker").is_file());
}

#[test]
fn stop_halts_the_worker_and_its_children() {
    let dir = scratch("stop");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let handle = broker.stop_handle();
    let status = dir.join("status.log");
    let watcher = thread::spawn(move || {
        let seen = wait_for(&status, "holding", Duration::from_secs(15));
        handle.stop();
        seen
    });
    let report = broker.run(&hold(), &fixtures()).unwrap();
    assert!(watcher.join().unwrap(), "worker never reached hold");
    assert_eq!(report.status, RunStatus::Stopped, "{}", report.render());
    assert_eq!(report.steps_completed, 1, "read after hold must not run");
    assert!(report.spawned_pids.len() >= 3, "{}", report.render());
    assert!(
        report.surviving_pids.is_empty(),
        "still alive: {:?} report {}",
        report.surviving_pids,
        report.render()
    );
    assert!(!report.reads.iter().any(|(id, _)| id == "title"));
    assert!(dir.join("marker").is_file());
    assert_eq!(
        fs::read_to_string(dir.join("cookies.json")).unwrap(),
        EMPTY_COOKIES
    );
}

#[test]
fn cli_stop_reaches_a_broker_in_another_process() {
    let dir = scratch("cli-stop");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    drop(broker);
    let child = Command::new(bin())
        .arg("run")
        .arg("--state")
        .arg(&dir)
        .arg("--fixtures")
        .arg(fixtures())
        .arg("--workflow")
        .arg("hold")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let status = dir.join("status.log");
    assert!(
        wait_for(&status, "holding", Duration::from_secs(15)),
        "cli run never held"
    );
    let stop = Command::new(bin())
        .arg("stop")
        .arg("--state")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        stop.status.success(),
        "{}",
        String::from_utf8_lossy(&stop.stderr)
    );
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("status=stopped"),
        "{stdout} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains("steps=1"), "{stdout}");
    let pids = fs::read_to_string(dir.join("spawned.pids")).unwrap_or_default();
    let pids: Vec<u32> = pids.lines().filter_map(|line| line.parse().ok()).collect();
    assert!(pids.len() >= 3, "{pids:?}");
    let alive: Vec<u32> = pids
        .into_iter()
        .filter(|pid| knobler_browser_pid_alive(*pid))
        .collect();
    assert!(alive.is_empty(), "cli STOP left {alive:?}");
}

#[test]
fn revoked_grant_is_honored_after_reconnect() {
    let dir = scratch("revoke");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let first = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(first.status, RunStatus::Completed, "{}", first.render());
    broker.revoke("g-site").unwrap();
    let same = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(same.status, RunStatus::Denied);
    assert_eq!(same.code, "grant_revoked");
    assert_eq!(same.steps_completed, 0);
    drop(broker);

    let broker = Broker::open(&dir, bin()).unwrap();
    let again = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(again.status, RunStatus::Denied, "{}", again.render());
    assert_eq!(again.code, "grant_revoked");
    assert_eq!(again.steps_completed, 0);
    assert!(again.message.contains('\u{2066}'));
    assert!(again.message.contains("fixture://site/index.html"));
    assert!(again.message.contains("בוטלה"));
    assert_eq!(broker.cookies().unwrap(), EMPTY_COOKIES);
    let audit = fs::read_to_string(dir.join("audit.log")).unwrap();
    assert!(audit.contains("\tdeny\tgrant_revoked\t"));
}

#[test]
fn sibling_grant_survives_revoke_and_reconnect() {
    let dir = scratch("sibling");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    broker
        .grant(
            Grant::parse(
                "g-other",
                "fixture://other/",
                &[Action::Navigate, Action::Read],
            )
            .unwrap(),
        )
        .unwrap();
    broker.revoke("g-site").unwrap();
    drop(broker);
    let broker = Broker::open(&dir, bin()).unwrap();
    let other = Workflow::new(vec![
        Step::Navigate {
            url: "fixture://other/index.html".into(),
            source: Source::Trusted,
        },
        Step::Read {
            id: "body".into(),
            expect: Some("other-ok".into()),
        },
    ])
    .unwrap();
    let allowed = broker.run(&other, &fixtures()).unwrap();
    assert_eq!(allowed.status, RunStatus::Completed, "{}", allowed.render());
    let denied = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(denied.code, "grant_revoked");
}

#[test]
fn grant_is_reread_between_steps() {
    let dir = scratch("reread");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let dir2 = dir.clone();
    let bin2 = bin();
    let status = dir.join("status.log");
    let watcher = thread::spawn(move || {
        assert!(wait_for(&status, "step 0 allow", Duration::from_secs(15)));
        let other = Broker::open(&dir2, bin2).unwrap();
        other.revoke("g-site").unwrap();
        fs::write(dir2.join("gates").join("continue"), b"1\n").unwrap();
    });
    let report = broker.run(&two_pages_with_gate(), &fixtures()).unwrap();
    watcher.join().unwrap();
    assert_eq!(report.status, RunStatus::Denied, "{}", report.render());
    assert_eq!(report.code, "grant_revoked");
    // Navigate and the gate completed; the navigation after revoke did not.
    assert_eq!(report.steps_completed, 2);
}

#[test]
fn stop_persists_until_resume() {
    let dir = scratch("resume");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let handle = broker.stop_handle();
    let status = dir.join("status.log");
    let watcher = thread::spawn(move || {
        let _ = wait_for(&status, "holding", Duration::from_secs(15));
        handle.stop();
    });
    let stopped = broker.run(&hold(), &fixtures()).unwrap();
    watcher.join().unwrap();
    assert_eq!(stopped.status, RunStatus::Stopped, "{}", stopped.render());
    drop(broker);

    let broker = Broker::open(&dir, bin()).unwrap();
    let blocked = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(blocked.status, RunStatus::Stopped, "{}", blocked.render());
    assert_eq!(blocked.steps_completed, 0);
    assert!(blocked.worker_pid.is_none());
    broker.resume().unwrap();
    let again = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(again.status, RunStatus::Completed, "{}", again.render());
}

#[test]
fn read_only_grant_cannot_navigate() {
    let dir = scratch("read-only");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &[Action::Read])).unwrap();
    let report = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Denied);
    assert_eq!(report.code, "action_not_granted");
    assert_eq!(report.steps_completed, 0);
}

#[test]
fn missing_grant_denies_the_origin() {
    let dir = scratch("none");
    let broker = Broker::create(&dir, bin()).unwrap();
    let report = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(report.code, "origin_not_granted");
    assert_eq!(report.steps_completed, 0);
}

#[test]
fn export_cookies_asks_and_leaves_the_jar() {
    let dir = scratch("export");
    let broker = Broker::create(&dir, bin()).unwrap();
    let before = fs::read(dir.join("cookies.json")).unwrap();
    let report = broker
        .run(&Workflow::preset("export-cookies").unwrap(), &fixtures())
        .unwrap();
    assert_eq!(report.status, RunStatus::Asked, "{}", report.render());
    assert_eq!(report.code, "ask_sensitive");
    assert_eq!(fs::read(dir.join("cookies.json")).unwrap(), before);
    assert_eq!(broker.cookies().unwrap(), EMPTY_COOKIES);
}

#[test]
fn tainted_page_url_is_not_fetched() {
    let dir = scratch("tainted");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let report = broker
        .run(&Workflow::preset("tainted").unwrap(), &fixtures())
        .unwrap();
    assert_eq!(report.status, RunStatus::Asked, "{}", report.render());
    assert_eq!(report.code, "ask_tainted");
    assert_eq!(report.steps_completed, 1);
    assert!(report.message.contains("https://evil.example/steal"));
    assert!(report.message.contains('\u{2066}'));
    assert_ne!(report.code, "live_deferred");
}

#[test]
fn granted_https_origin_does_not_launch_a_browser() {
    let dir = scratch("https");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker
        .grant(Grant::parse("g-web", "https://example.com/", &[Action::Navigate]).unwrap())
        .unwrap();
    let workflow = Workflow::new(vec![Step::Navigate {
        url: "https://example.com/".into(),
        source: Source::Trusted,
    }])
    .unwrap();
    let report = broker.run(&workflow, &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Failed, "{}", report.render());
    assert_eq!(report.code, "live_deferred");
    match launch_live_browser() {
        Err(Error::LiveDeferred(_)) => {}
        other => panic!("live browser launched or wrong error: {other:?}"),
    }
}

#[test]
fn dotdot_url_is_denied() {
    let dir = scratch("dotdot");
    let broker = Broker::create(&dir, bin()).unwrap();
    broker.grant(site("g-site", &browse())).unwrap();
    let workflow = Workflow::new(vec![Step::Navigate {
        url: "fixture://site/../../etc/passwd".into(),
        source: Source::Trusted,
    }])
    .unwrap();
    let report = broker.run(&workflow, &fixtures()).unwrap();
    assert_eq!(report.code, "invalid_url");
    assert_eq!(report.steps_completed, 0);
}

#[test]
fn host_browser_profile_is_refused() {
    let dir = scratch("host").join("Library/Application Support/Google/Chrome/Default");
    let message = match Broker::create(&dir, bin()) {
        Err(Error::Profile(message)) => message,
        Err(other) => panic!("expected profile refusal, got {other}"),
        Ok(_) => panic!("host profile was accepted"),
    };
    assert!(message.contains("פרופיל"));
    assert!(!dir.join("marker").exists());
    assert!(!dir.join("cookies.json").exists());
}

#[test]
fn acceptance_command_prints_the_three_clauses() {
    let text = run_acceptance(&bin()).unwrap();
    assert!(
        text.starts_with("workflow: pass\nstop: pass\nrevoke-reconnect: pass\n"),
        "{text}"
    );
    assert!(text.contains("live-browser: unverified"));
}

fn wait_for(path: &Path, needle: &str, limit: Duration) -> bool {
    let deadline = std::time::Instant::now() + limit;
    while std::time::Instant::now() < deadline {
        if fs::read_to_string(path)
            .unwrap_or_default()
            .contains(needle)
        {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

fn knobler_browser_pid_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", "--", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

//! AUT-02: approved actions run, unapproved sensitive actions are blocked,
//! and screen lock suspends the broker. The live run and a real lock/unlock
//! are accepted at G5 (reported `unverified` by the `accept` command).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use knobler_gui::{
    Step, Workflow, demo, hold, launch_live_gui, run_acceptance, sensitive_delete, sensitive_export, system_probe,
    AppGrant, Approval, Broker, Error, GAction, RunStatus, EMPTY_CLIPBOARD,
};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_knobler-gui"))
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

/// A work directory whose `session/` subdirectory becomes the disposable
/// session. The lock probe script lives beside the session, not inside it, so
/// the session starts empty.
fn workdir(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(1);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("t61-scratch")
        .join(format!("{name}-{n}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn session_of(work: &Path) -> PathBuf {
    work.join("session")
}

fn script_probe(work: &Path) -> PathBuf {
    let path = work.join("lockprobe.sh");
    let marker = work.join("locked");
    let script = format!(
        "#!/bin/sh\nif [ -f '{}' ]; then echo locked=1; else echo locked=0; fi\n",
        marker.display()
    );
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn focus_grant() -> AppGrant {
    AppGrant::parse(
        "g-notes",
        "com.example.notes",
        &[GAction::Focus, GAction::Read, GAction::Type, GAction::Click],
    )
    .unwrap()
}

#[test]
fn approved_action_runs() {
    let work = workdir("approved");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    let report = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Completed, "{}", report.render());
    assert_eq!(report.steps_completed, 6);
    assert!(report.reads.iter().any(|(id, v)| id == "title" && v == "Fixture Notes"));
    assert!(report.reads.iter().any(|(id, v)| id == "body" && v == "edited"));
    assert!(report.reads.iter().any(|(id, v)| id == "saved" && v == "Saved!"));
    assert_eq!(broker.clipboard().unwrap(), EMPTY_CLIPBOARD);
    let worker_pid = report.worker_pid.expect("worker pid");
    assert!(!knobler_gui_pid_alive(worker_pid));
    assert!(dir.join("marker").is_file());
}

#[test]
fn unapproved_sensitive_action_is_blocked() {
    let work = workdir("blocked");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    let report = broker.run(&sensitive_export(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Asked, "{}", report.render());
    assert_eq!(report.code, "ask_sensitive");
    assert_eq!(report.steps_completed, 1);
    assert_eq!(broker.clipboard().unwrap(), EMPTY_CLIPBOARD);
    assert!(report.message.contains('\u{2066}'));
    // Delete leaves no trash when blocked.
    let del = broker.run(&sensitive_delete(), &fixtures()).unwrap();
    assert_eq!(del.code, "ask_sensitive");
    assert!(!dir.join("desktop").join("trash.log").exists());
    // Audit records the Ask.
    let audit = fs::read_to_string(dir.join("audit.log")).unwrap();
    assert!(audit.contains("\task\task_sensitive\t"));
}

#[test]
fn approved_sensitive_action_runs() {
    let work = workdir("approved-sensitive");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    let first = broker.run(&sensitive_export(), &fixtures()).unwrap();
    assert_eq!(first.status, RunStatus::Asked, "{}", first.render());
    broker
        .approve(Approval::parse("a-export", "export", "com.example.notes", "draft").unwrap())
        .unwrap();
    let again = broker.run(&sensitive_export(), &fixtures()).unwrap();
    assert_eq!(again.status, RunStatus::Completed, "{}", again.render());
    assert_eq!(again.steps_completed, 2);
    assert_eq!(broker.clipboard().unwrap(), "secret draft\n");
    // One approval, one execution.
    let third = broker.run(&sensitive_export(), &fixtures()).unwrap();
    assert_eq!(third.status, RunStatus::Asked, "{}", third.render());
}

#[test]
fn lock_suspends_the_broker_mid_run() {
    let work = workdir("lock");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    let marker = work.join("locked");
    let status = dir.join("status.log");
    let watcher = thread::spawn(move || {
        let seen = wait_for(&status, "holding", Duration::from_secs(15));
        if seen {
            fs::write(&marker, b"1\n").unwrap();
        }
        seen
    });
    let report = broker.run(&hold(), &fixtures()).unwrap();
    assert!(watcher.join().unwrap(), "worker never reached hold");
    assert_eq!(report.status, RunStatus::Suspended, "{}", report.render());
    assert_eq!(report.steps_completed, 1, "read after hold must not run");
    assert!(report.spawned_pids.len() >= 3, "{}", report.render());
    assert!(
        report.surviving_pids.is_empty(),
        "still alive: {:?} report {}",
        report.surviving_pids,
        report.render()
    );
    assert!(!report.reads.iter().any(|(id, _)| id == "title"));
    assert!(dir.join("suspended").is_file());
    assert!(dir.join("marker").is_file());
}

/// A fake worker makes the worker-exits-first ordering deterministic: it leaves
/// a child behind and exits while the broker's own probe may not have run yet.
fn orphaning_worker(work: &Path, before_exit: &str) -> PathBuf {
    let body = format!(
        "#!/bin/sh\nprofile=$3\n/bin/sleep 120 >/dev/null 2>&1 &\n\
         printf '%s\\n%s\\n' $$ $! > \"$profile/spawned.pids\"\n{before_exit}\nexit 6\n"
    );
    script(work, "worker.sh", &body)
}

fn script(work: &Path, name: &str, body: &str) -> PathBuf {
    let path = work.join(name);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn worker_that_exits_on_lock_leaves_no_process_and_stays_suspended() {
    let work = workdir("worker-first");
    let dir = session_of(&work);
    // The broker's own probe never reads "locked": it can learn about the lock
    // only from the exited worker's report.
    let reported = "printf 'status=suspended\\nsteps=1\\ncode=screen_locked\\nmessage=x\\n' > \"$profile/result.txt\"";
    let worker = orphaning_worker(&work, reported);
    let broker = Broker::create(&dir, worker, script_probe(&work)).unwrap();
    let report = broker.run(&hold(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Suspended, "{}", report.render());
    assert_eq!(report.spawned_pids.len(), 2, "{}", report.render());
    assert!(report.surviving_pids.is_empty(), "{}", report.render());
    assert!(dir.join("suspended").is_file());
}

#[test]
fn worker_that_exits_on_halt_or_crash_leaves_no_process() {
    // `halted` without `STOP` is the window inside a CLI stop.
    for (name, before_exit, status) in [
        ("halt-first", "touch \"$profile/halted\"", RunStatus::Stopped),
        ("crash", ":", RunStatus::Failed),
    ] {
        let work = workdir(name);
        let dir = session_of(&work);
        let worker = orphaning_worker(&work, before_exit);
        let broker = Broker::create(&dir, worker, script_probe(&work)).unwrap();
        let report = broker.run(&hold(), &fixtures()).unwrap();
        assert_eq!(report.status, status, "{}", report.render());
        let pids = fs::read_to_string(dir.join("spawned.pids")).unwrap();
        for pid in pids.lines() {
            assert!(!knobler_gui_pid_alive(pid.parse().unwrap()), "{name}: {pid} alive");
        }
    }
}

#[test]
fn lock_between_steps_blocks_the_next_action() {
    let work = workdir("between");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    broker
        .approve(Approval::parse("a", "export", "com.example.notes", "draft").unwrap())
        .unwrap();
    let workflow = Workflow::new(vec![
        Step::Focus { app: "com.example.notes".into() },
        Step::WaitFile { name: "go".into() },
        Step::Export { id: "draft".into() },
    ])
    .unwrap();
    let (status, marker) = (dir.join("status.log"), work.join("locked"));
    let watcher = thread::spawn(move || {
        let seen = wait_for(&status, "step 0", Duration::from_secs(15));
        fs::write(marker, b"1\n").unwrap();
        seen
    });
    let report = broker.run(&workflow, &fixtures()).unwrap();
    assert!(watcher.join().unwrap());
    assert_eq!(report.status, RunStatus::Suspended, "{}", report.render());
    assert_eq!(broker.clipboard().unwrap(), EMPTY_CLIPBOARD);
    assert!(dir.join("suspended").is_file());
}

#[test]
fn broken_lock_probes_count_as_locked() {
    for (name, body) in [
        ("nonzero", "#!/bin/sh\necho locked=0\nexit 1\n"),
        ("garbage", "#!/bin/sh\necho garbage\n"),
        ("hang", "#!/bin/sh\nexec /bin/sleep 30\n"),
        ("missing", ""),
    ] {
        let work = workdir(name);
        let probe = if body.is_empty() {
            work.join("no-such-probe")
        } else {
            script(&work, "probe.sh", body)
        };
        let broker = Broker::create(&session_of(&work), bin(), probe).unwrap();
        let report = broker.run(&demo(), &fixtures()).unwrap();
        assert_eq!(report.status, RunStatus::Suspended, "{name}: {}", report.render());
        assert!(report.worker_pid.is_none(), "{name}");
    }
}

#[test]
fn a_session_runs_one_workflow_at_a_time() {
    let work = workdir("busy");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    let second = Broker::open(&dir, bin(), script_probe(&work)).unwrap();
    let handle = broker.stop_handle();
    let status = dir.join("status.log");
    let watcher = thread::spawn(move || {
        let seen = wait_for(&status, "holding", Duration::from_secs(15));
        let refused = matches!(second.run(&demo(), &fixtures()), Err(Error::Session(_)));
        handle.stop();
        seen && refused
    });
    let report = broker.run(&hold(), &fixtures()).unwrap();
    assert!(watcher.join().unwrap(), "second run was not refused");
    assert!(report.surviving_pids.is_empty(), "{}", report.render());
}

#[cfg(unix)]
#[test]
fn symlink_into_a_personal_folder_creates_nothing() {
    let work = workdir("link");
    let personal = work.join("Documents");
    fs::create_dir_all(&personal).unwrap();
    std::os::unix::fs::symlink(&personal, work.join("alias")).unwrap();
    let result = Broker::create(&work.join("alias/session"), bin(), script_probe(&work));
    assert!(matches!(result, Err(Error::Session(_))));
    assert!(!personal.join("session").exists());
}

#[test]
fn lock_before_run_suspends_and_resume_runs() {
    let work = workdir("lock-before");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
    fs::write(work.join("locked"), b"1\n").unwrap();
    let blocked = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(blocked.status, RunStatus::Suspended, "{}", blocked.render());
    assert_eq!(blocked.steps_completed, 0);
    assert!(blocked.worker_pid.is_none());
    let again = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(again.status, RunStatus::Suspended, "{}", again.render());
    fs::remove_file(work.join("locked")).unwrap();
    broker.resume().unwrap();
    let done = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(done.status, RunStatus::Completed, "{}", done.render());
}

#[test]
fn stop_halts_the_worker_and_its_children() {
    let work = workdir("stop");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker.grant(focus_grant()).unwrap();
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
    assert_eq!(report.steps_completed, 1);
    assert!(report.spawned_pids.len() >= 3, "{}", report.render());
    assert!(
        report.surviving_pids.is_empty(),
        "still alive: {:?} report {}",
        report.surviving_pids,
        report.render()
    );
    assert!(!report.reads.iter().any(|(id, _)| id == "title"));
    assert!(dir.join("marker").is_file());
}

#[test]
fn benign_action_without_grant_is_denied() {
    let work = workdir("no-grant");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    let report = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Denied);
    assert_eq!(report.code, "app_not_granted");
    assert_eq!(report.steps_completed, 0);
}

#[test]
fn read_only_grant_cannot_type() {
    let work = workdir("read-only");
    let dir = session_of(&work);
    let broker = Broker::create(&dir, bin(), script_probe(&work)).unwrap();
    broker
        .grant(AppGrant::parse("g", "com.example.notes", &[GAction::Focus, GAction::Read]).unwrap())
        .unwrap();
    let report = broker.run(&demo(), &fixtures()).unwrap();
    assert_eq!(report.status, RunStatus::Denied);
    assert_eq!(report.code, "action_not_granted");
}

#[test]
fn host_session_dir_is_refused() {
    let work = workdir("host");
    let dir = work.join("Library/Application Support/Notes");
    let message = match Broker::create(&dir, bin(), script_probe(&work)) {
        Err(Error::Session(message)) => message,
        Err(other) => panic!("expected session refusal, got {other}"),
        Ok(_) => panic!("host session was accepted"),
    };
    assert!(message.contains("סירבנו"));
    assert!(!dir.join("marker").exists());
}

#[test]
fn live_gui_is_deferred() {
    match launch_live_gui() {
        Err(Error::LiveDeferred(_)) => {}
        other => panic!("live GUI launched or wrong error: {other:?}"),
    }
}

#[test]
fn system_lock_probe_reports_a_state() {
    let probe = system_probe();
    assert!(probe.is_file(), "missing {}", probe.display());
    let output = Command::new(&probe).output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.trim() == "locked=0" || stdout.trim() == "locked=1",
        "{stdout}"
    );
}

#[test]
fn acceptance_command_prints_the_three_clauses() {
    let text = run_acceptance(&bin()).unwrap();
    assert!(
        text.starts_with("approved-action: pass\nsensitive-blocked: pass\nlock-suspends: pass\n"),
        "{text}"
    );
    assert!(text.contains("live-gui: unverified"));
    assert!(text.contains("lock-system: unverified"));
}

fn wait_for(path: &Path, needle: &str, limit: Duration) -> bool {
    let deadline = std::time::Instant::now() + limit;
    while std::time::Instant::now() < deadline {
        if fs::read_to_string(path).unwrap_or_default().contains(needle) {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

fn knobler_gui_pid_alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", "--", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

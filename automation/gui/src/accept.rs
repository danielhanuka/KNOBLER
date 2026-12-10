//! The three AUT-02 clauses, plus explicit unverified live-GUI and
//! system-lock lines. G5 accepts the live run and a real lock/unlock; this
//! command never drives the real desktop and never locks the screen.

use crate::action::{Approval, GAction};
use crate::broker::Broker;
use crate::report::RunStatus;
use crate::session::EMPTY_CLIPBOARD;
use crate::workflow;
use crate::{AppGrant, Error, Result};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

pub fn run_acceptance(worker: &Path) -> Result<String> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("t61-accept");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    let approved = approved_clause(&root.join("approved"), worker, &fixtures)?;
    let sensitive = sensitive_clause(&root.join("sensitive"), worker, &fixtures)?;
    let lock_clause = lock_clause(&root.join("lock"), worker, &fixtures)?;
    Ok(format!(
        "{approved}\n{sensitive}\n{lock_clause}\nlive-gui: unverified\nlock-system: unverified\n"
    ))
}

fn focus_grant() -> AppGrant {
    AppGrant::parse(
        "g-notes",
        "com.example.notes",
        &[GAction::Focus, GAction::Read, GAction::Type, GAction::Click],
    )
    .expect("focus grant")
}

fn approved_clause(work: &Path, worker: &Path, fixtures: &Path) -> Result<String> {
    let dir = work.join("session");
    let broker = Broker::create(&dir, worker.to_path_buf(), script_probe(work))?;
    broker.grant(focus_grant())?;
    let report = broker.run(&workflow::demo(), fixtures)?;
    if report.status != RunStatus::Completed || report.steps_completed != 6 {
        return Ok(format!("approved-action: fail\n{}", report.render()));
    }
    if !has_read(&report.reads, "title", "Fixture Notes")
        || !has_read(&report.reads, "body", "edited")
        || !has_read(&report.reads, "saved", "Saved!")
    {
        return Ok(format!("approved-action: fail reads\n{}", report.render()));
    }
    if report.worker_pid.is_some_and(crate::proc::pid_alive) {
        return Ok("approved-action: fail worker still running".into());
    }
    if broker.clipboard()? != EMPTY_CLIPBOARD {
        return Ok("approved-action: fail clipboard touched".into());
    }
    Ok("approved-action: pass".into())
}

fn sensitive_clause(work: &Path, worker: &Path, fixtures: &Path) -> Result<String> {
    let dir = work.join("session");
    let broker = Broker::create(&dir, worker.to_path_buf(), script_probe(work))?;
    broker.grant(focus_grant())?;
    let report = broker.run(&workflow::sensitive_export(), fixtures)?;
    if report.status != RunStatus::Asked
        || report.code != "ask_sensitive"
        || report.steps_completed != 1
    {
        return Ok(format!("sensitive-blocked: fail\n{}", report.render()));
    }
    if broker.clipboard()? != EMPTY_CLIPBOARD {
        return Ok("sensitive-blocked: fail clipboard touched".into());
    }
    let del = broker.run(&workflow::sensitive_delete(), fixtures)?;
    if del.status != RunStatus::Asked || del.code != "ask_sensitive" {
        return Ok(format!("sensitive-blocked: fail delete\n{}", del.render()));
    }
    if dir.join("desktop").join("trash.log").exists() {
        return Ok("sensitive-blocked: fail trash written".into());
    }
    // An approved sensitive action runs and its effect is observable.
    broker.approve(Approval::parse("a-export", "export", "com.example.notes", "draft")?)?;
    let approved = broker.run(&workflow::sensitive_export(), fixtures)?;
    if approved.status != RunStatus::Completed || approved.steps_completed != 2 {
        return Ok(format!("sensitive-blocked: fail approved\n{}", approved.render()));
    }
    if broker.clipboard()? != "secret draft\n" {
        return Ok(format!(
            "sensitive-blocked: fail clipboard value\n{}",
            broker.clipboard()?
        ));
    }
    // The approval is spent: the same action Asks again.
    let repeat = broker.run(&workflow::sensitive_export(), fixtures)?;
    if repeat.status != RunStatus::Asked {
        return Ok(format!("sensitive-blocked: fail reuse\n{}", repeat.render()));
    }
    Ok("sensitive-blocked: pass".into())
}

fn lock_clause(work: &Path, worker: &Path, fixtures: &Path) -> Result<String> {
    let dir = work.join("session");
    let probe = script_probe(work);
    let broker = Broker::create(&dir, worker.to_path_buf(), probe)?;
    broker.grant(focus_grant())?;
    let marker = work.join("locked");
    let status = dir.join("status.log");
    let marker_for_watcher = marker.clone();
    let watcher = thread::spawn(move || {
        let seen = wait_for(&status, "holding", Duration::from_secs(15));
        if seen {
            let _ = fs::write(&marker_for_watcher, b"1\n");
        }
        seen
    });
    let report = broker.run(&workflow::hold(), fixtures)?;
    let seen = watcher
        .join()
        .map_err(|_| Error::Protocol("lock watcher panicked".into()))?;
    if !seen {
        return Ok(format!("lock-suspends: fail never held\n{}", report.render()));
    }
    if report.status != RunStatus::Suspended || report.steps_completed != 1 {
        return Ok(format!("lock-suspends: fail\n{}", report.render()));
    }
    if report.spawned_pids.len() < 3 || !report.surviving_pids.is_empty() {
        return Ok(format!("lock-suspends: fail tree\n{}", report.render()));
    }
    if report.reads.iter().any(|(id, _)| id == "title") {
        return Ok("lock-suspends: fail continued after lock".into());
    }
    if !dir.join("marker").is_file() {
        return Ok("lock-suspends: fail session deleted".into());
    }
    // Still locked: a fresh run suspends before spawning anything.
    let broker = Broker::open(&dir, worker.to_path_buf(), script_probe(work))?;
    let again = broker.run(&workflow::demo(), fixtures)?;
    if again.status != RunStatus::Suspended || again.steps_completed != 0 {
        return Ok(format!("lock-suspends: fail at start\n{}", again.render()));
    }
    // Unlock + resume lets the same session run again.
    let _ = fs::remove_file(&marker);
    broker.resume()?;
    let done = broker.run(&workflow::demo(), fixtures)?;
    if done.status != RunStatus::Completed {
        return Ok(format!("lock-suspends: fail resume\n{}", done.render()));
    }
    Ok("lock-suspends: pass".into())
}

fn has_read(reads: &[(String, String)], id: &str, value: &str) -> bool {
    reads
        .iter()
        .any(|(got_id, got)| got_id == id && got == value)
}

fn script_probe(work: &Path) -> PathBuf {
    fs::create_dir_all(work).expect("create work dir");
    let path = work.join("lockprobe.sh");
    let marker = work.join("locked");
    let script = format!(
        "#!/bin/sh\nif [ -f '{}' ]; then echo locked=1; else echo locked=0; fi\n",
        marker.display()
    );
    fs::write(&path, script).expect("write lock probe script");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod lock probe");
    path
}

pub fn wait_for(path: &Path, needle: &str, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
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

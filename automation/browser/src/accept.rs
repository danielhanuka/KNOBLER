//! The three AUT-01 clauses, plus an explicit unverified live-browser line.
//! G5 accepts the live browser run; this command never starts one.

use crate::broker::Broker;
use crate::grant::{Action, Grant};
use crate::profile::EMPTY_COOKIES;
use crate::report::RunStatus;
use crate::workflow;
use crate::{Error, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

pub fn run_acceptance(worker: &Path) -> Result<String> {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("t60-accept");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    let workflow = workflow_clause(&root.join("workflow"), worker, &fixtures)?;
    let stop = stop_clause(&root.join("stop"), worker, &fixtures)?;
    let revoke = revoke_clause(&root.join("revoke"), worker, &fixtures)?;
    Ok(format!(
        "{workflow}\n{stop}\n{revoke}\nlive-browser: unverified\n"
    ))
}

fn site(id: &str) -> Result<Grant> {
    Grant::parse(
        id,
        "fixture://site/",
        &[Action::Navigate, Action::Read, Action::Click],
    )
}

fn workflow_clause(dir: &Path, worker: &Path, fixtures: &Path) -> Result<String> {
    let broker = Broker::create(dir, worker.to_path_buf())?;
    broker.grant(site("g-site")?)?;
    let report = broker.run(&workflow::demo(), fixtures)?;
    if report.status != RunStatus::Completed || report.steps_completed != 5 {
        return Ok(format!("workflow: fail\n{}", report.render()));
    }
    if !has_read(&report.reads, "result", "workflow-ok")
        || !has_read(&report.reads, "body", "second-page")
    {
        return Ok(format!("workflow: fail reads\n{}", report.render()));
    }
    if broker.cookies()? != EMPTY_COOKIES {
        return Ok("workflow: fail cookies".into());
    }
    if report.worker_pid.is_some_and(crate::proc::pid_alive) {
        return Ok("workflow: fail worker still running".into());
    }
    Ok("workflow: pass".into())
}

fn stop_clause(dir: &Path, worker: &Path, fixtures: &Path) -> Result<String> {
    let broker = Broker::create(dir, worker.to_path_buf())?;
    broker.grant(site("g-site")?)?;
    let handle = broker.stop_handle();
    let status = dir.join("status.log");
    let watcher = thread::spawn(move || {
        let seen = wait_for(&status, "holding", Duration::from_secs(15));
        handle.stop();
        seen
    });
    let report = broker.run(&workflow::hold(), fixtures)?;
    let seen = watcher
        .join()
        .map_err(|_| Error::Protocol("stop watcher panicked".into()))?;
    if !seen {
        return Ok(format!("stop: fail never held\n{}", report.render()));
    }
    if report.status != RunStatus::Stopped || report.steps_completed != 1 {
        return Ok(format!("stop: fail\n{}", report.render()));
    }
    if report.spawned_pids.len() < 3 || !report.surviving_pids.is_empty() {
        return Ok(format!("stop: fail tree\n{}", report.render()));
    }
    if report.reads.iter().any(|(id, _)| id == "title") {
        return Ok("stop: fail continued after STOP".into());
    }
    if !dir.join("marker").is_file() {
        return Ok("stop: fail profile deleted".into());
    }
    Ok("stop: pass".into())
}

fn revoke_clause(dir: &Path, worker: &Path, fixtures: &Path) -> Result<String> {
    let broker = Broker::create(dir, worker.to_path_buf())?;
    broker.grant(site("g-site")?)?;
    let first = broker.run(&workflow::demo(), fixtures)?;
    if first.status != RunStatus::Completed {
        return Ok(format!("revoke-reconnect: fail setup\n{}", first.render()));
    }
    broker.revoke("g-site")?;
    let same = broker.run(&workflow::demo(), fixtures)?;
    if same.status != RunStatus::Denied || same.code != "grant_revoked" || same.steps_completed != 0
    {
        return Ok(format!(
            "revoke-reconnect: fail same session\n{}",
            same.render()
        ));
    }
    drop(broker);
    let broker = Broker::open(dir, worker.to_path_buf())?;
    let again = broker.run(&workflow::demo(), fixtures)?;
    if again.status != RunStatus::Denied
        || again.code != "grant_revoked"
        || again.steps_completed != 0
    {
        return Ok(format!(
            "revoke-reconnect: fail after reconnect\n{}",
            again.render()
        ));
    }
    if broker.cookies()? != EMPTY_COOKIES {
        return Ok("revoke-reconnect: fail cookies".into());
    }
    let audit = fs::read_to_string(dir.join("audit.log"))?;
    if !audit
        .lines()
        .any(|line| line.contains("\tdeny\tgrant_revoked\t"))
    {
        return Ok("revoke-reconnect: fail audit".into());
    }
    if !again.message.contains('\u{2066}') || !again.message.contains("בוטלה") {
        return Ok(format!(
            "revoke-reconnect: fail message\n{}",
            again.render()
        ));
    }
    Ok("revoke-reconnect: pass".into())
}

fn has_read(reads: &[(String, String)], id: &str, value: &str) -> bool {
    reads
        .iter()
        .any(|(got_id, got)| got_id == id && got == value)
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

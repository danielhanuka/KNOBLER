//! Workflow worker. Grants are loaded from the profile before every step.
//! On STOP the worker exits without killing its children: those children
//! inherit this process group, and the broker signals the group.

use crate::disk;
use crate::fixture::{Fault, Session};
use crate::grant::{self, Decision, Ledger};
use crate::proc;
use crate::report::{RunReport, RunStatus};
use crate::text;
use crate::workflow::{Step, Workflow};
use crate::{Error, Result};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub fn cli(args: &[String]) -> Result<i32> {
    let profile = req(args, "--profile")?;
    let job = req(args, "--job")?;
    let fixtures = req(args, "--fixtures")?;
    run_job(Path::new(&profile), Path::new(&job), Path::new(&fixtures))
}

pub fn run_job(profile: &Path, job: &Path, fixtures: &Path) -> Result<i32> {
    let workflow = Workflow::decode(&fs::read_to_string(job)?)?;
    let mut session = Session::default();
    let mut reads = Vec::new();
    let mut completed = 0usize;
    for (index, step) in workflow.steps().iter().enumerate() {
        if stop_requested(profile) {
            return finish(
                profile,
                RunStatus::Stopped,
                completed,
                "stopped",
                text::stopped_inflight(),
                &reads,
            );
        }
        match step {
            Step::Hold => {
                audit(profile, "allow", "ok", "hold")?;
                match hold(profile)? {
                    HoldEnd::Stopped => {
                        return finish(
                            profile,
                            RunStatus::Stopped,
                            completed,
                            "stopped",
                            text::stopped_inflight(),
                            &reads,
                        );
                    }
                    HoldEnd::TimedOut => {
                        return finish(
                            profile,
                            RunStatus::Failed,
                            completed,
                            "hold_timeout",
                            text::stopped_inflight(),
                            &reads,
                        );
                    }
                    HoldEnd::Done => {}
                }
            }
            Step::WaitFile { name } => {
                audit(profile, "allow", "ok", "wait-file")?;
                if !wait_gate(profile, name)? {
                    return finish(
                        profile,
                        RunStatus::Stopped,
                        completed,
                        "stopped",
                        text::stopped_inflight(),
                        &reads,
                    );
                }
            }
            Step::NavigateFrom { element } => {
                let outcome = navigate_from(profile, &mut session, element)?;
                if let Some(report) = outcome {
                    return finish(profile, report.0, completed, &report.1, report.2, &reads);
                }
            }
            other => {
                let outcome = apply(profile, fixtures, &mut session, other, &mut reads)?;
                if let Some((status, code, message)) = outcome {
                    return finish(profile, status, completed, &code, message, &reads);
                }
            }
        }
        status_line(profile, &format!("step {index} allow"))?;
        completed = index + 1;
    }
    finish(
        profile,
        RunStatus::Completed,
        completed,
        "ok",
        text::completed(),
        &reads,
    )
}

/// `Some` means the step ended the workflow. `None` means it succeeded.
fn apply(
    profile: &Path,
    fixtures: &Path,
    session: &mut Session,
    step: &Step,
    reads: &mut Vec<(String, String)>,
) -> Result<Option<(RunStatus, String, String)>> {
    let current = session.url().map(|url| url.to_string());
    let ledger = Ledger::load(&profile.join("grants.ledger"))?;
    let decision = grant::decide(ledger.grants(), false, step, current.as_deref());
    audit(
        profile,
        kind(&decision),
        decision.code(),
        &audit_detail(step),
    )?;
    if !decision.is_allow() {
        let status = match decision {
            Decision::Ask { .. } => RunStatus::Asked,
            Decision::Deny { .. } => RunStatus::Denied,
            Decision::Allow => unreachable!("allow returned above"),
        };
        return Ok(Some((
            status,
            decision.code().to_string(),
            decision.message(),
        )));
    }
    let fault = match step {
        Step::Navigate { url, .. } => session.navigate(fixtures, url).err(),
        Step::Click { id } => session.click(id).err(),
        Step::Read { id, expect } => match session.read_text(id) {
            Ok(value) => {
                if expect.as_ref().is_some_and(|want| want != &value) {
                    return Ok(Some((
                        RunStatus::Failed,
                        "assert_mismatch".into(),
                        text::assert_mismatch(id),
                    )));
                }
                reads.push((id.clone(), value));
                None
            }
            Err(fault) => Some(fault),
        },
        Step::Type { id, text } => session.set_text(id, text).err(),
        Step::Hold
        | Step::WaitFile { .. }
        | Step::NavigateFrom { .. }
        | Step::ExportCookies
        | Step::Submit => None,
    };
    Ok(fault.map(fault_outcome))
}

fn navigate_from(
    profile: &Path,
    session: &mut Session,
    element: &str,
) -> Result<Option<(RunStatus, String, String)>> {
    let current = session.url().map(|url| url.to_string());
    let ledger = Ledger::load(&profile.join("grants.ledger"))?;
    let read = Step::Read {
        id: element.to_string(),
        expect: None,
    };
    let decision = grant::decide(ledger.grants(), false, &read, current.as_deref());
    if !decision.is_allow() {
        audit(profile, kind(&decision), decision.code(), element)?;
        let status = match decision {
            Decision::Ask { .. } => RunStatus::Asked,
            _ => RunStatus::Denied,
        };
        return Ok(Some((
            status,
            decision.code().to_string(),
            decision.message(),
        )));
    }
    let raw = match session.read_text(element) {
        Ok(raw) => raw,
        Err(fault) => return Ok(Some(fault_outcome(fault))),
    };
    // The bytes came from the page. They must not be fetched, even when the
    // destination origin is already granted.
    let message = text::ask_tainted(&raw);
    audit(profile, "ask", "ask_tainted", &raw)?;
    Ok(Some((RunStatus::Asked, "ask_tainted".into(), message)))
}

fn fault_outcome(fault: Fault) -> (RunStatus, String, String) {
    match fault {
        Fault::NoSuchElement(id) => (
            RunStatus::Failed,
            "no_such_element".into(),
            text::no_such_element(&id),
        ),
        Fault::Hidden(id) => (
            RunStatus::Failed,
            "element_hidden".into(),
            text::element_hidden(&id),
        ),
        Fault::LiveDeferred => (
            RunStatus::Failed,
            "live_deferred".into(),
            text::live_deferred(),
        ),
        Fault::MissingPage(path) => (
            RunStatus::Failed,
            "missing_page".into(),
            text::missing_page(&path),
        ),
        Fault::InvalidUrl(url) => (
            RunStatus::Denied,
            "invalid_url".into(),
            text::invalid_url(&url),
        ),
    }
}

enum HoldEnd {
    Done,
    Stopped,
    TimedOut,
}

fn hold(profile: &Path) -> Result<HoldEnd> {
    // Children stay in this process group. Do not give them a new group, and
    // do not kill them when STOP is observed: the broker's group signal is
    // the mechanism under test.
    let mut first = Command::new("/bin/sleep")
        .arg("120")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut second = Command::new("/bin/sleep")
        .arg("120")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let pids = format!("{}\n{}\n{}\n", std::process::id(), first.id(), second.id());
    disk::write_atomic(&profile.join("spawned.pids"), pids.as_bytes())?;
    status_line(profile, "holding")?;
    let deadline = Instant::now() + Duration::from_secs(90);
    let end = loop {
        if stop_requested(profile) {
            break HoldEnd::Stopped;
        }
        if Instant::now() >= deadline {
            let _ = first.kill();
            let _ = second.kill();
            let _ = first.wait();
            let _ = second.wait();
            break HoldEnd::TimedOut;
        }
        let first_done = first.try_wait()?.is_some();
        let second_done = second.try_wait()?.is_some();
        if first_done && second_done {
            break HoldEnd::Done;
        }
        thread::sleep(Duration::from_millis(20));
    };
    Ok(end)
}

fn wait_gate(profile: &Path, name: &str) -> Result<bool> {
    let gate = profile.join("gates").join(name);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if stop_requested(profile) {
            return Ok(false);
        }
        if gate.is_file() {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Err(Error::Protocol(format!("gate {name} was not created")));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn stop_requested(profile: &Path) -> bool {
    profile.join("STOP").is_file() || profile.join("halted").is_file()
}

fn finish(
    profile: &Path,
    status: RunStatus,
    steps: usize,
    code: &str,
    message: String,
    reads: &[(String, String)],
) -> Result<i32> {
    let report = RunReport {
        status,
        steps_completed: steps,
        code: code.to_string(),
        message,
        reads: reads.to_vec(),
        spawned_pids: proc::read_pids(&profile.join("spawned.pids")),
        surviving_pids: Vec::new(),
        worker_pid: Some(std::process::id()),
    };
    report.write(&profile.join("result.txt"))?;
    Ok(exit_code(status))
}

fn exit_code(status: RunStatus) -> i32 {
    match status {
        RunStatus::Completed => 0,
        RunStatus::Denied => 2,
        RunStatus::Asked => 3,
        RunStatus::Failed => 4,
        RunStatus::Stopped => 5,
    }
}

fn kind(decision: &Decision) -> &'static str {
    match decision {
        Decision::Allow => "allow",
        Decision::Ask { .. } => "ask",
        Decision::Deny { .. } => "deny",
    }
}

fn audit_detail(step: &Step) -> String {
    match step {
        Step::Navigate { url, .. } => url.clone(),
        Step::NavigateFrom { element } => element.clone(),
        Step::Click { id } | Step::Read { id, .. } | Step::Type { id, .. } => id.clone(),
        Step::Submit => "submit".into(),
        Step::Hold => "hold".into(),
        Step::WaitFile { name } => name.clone(),
        Step::ExportCookies => "export-cookies".into(),
    }
}

fn audit(profile: &Path, kind: &str, code: &str, detail: &str) -> Result<()> {
    let path = profile.join("audit.log");
    let prev = fs::read_to_string(&path).unwrap_or_default();
    let seq = prev.lines().filter(|line| !line.is_empty()).count() + 1;
    let detail = detail.replace(['\t', '\n', '\r'], " ");
    disk::append_line(&path, &format!("{seq}\t{kind}\t{code}\t{detail}"))?;
    Ok(())
}

fn status_line(profile: &Path, line: &str) -> Result<()> {
    let path = profile.join("status.log");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    writeln!(file, "{line}")?;
    file.sync_all()?;
    Ok(())
}

fn req(args: &[String], name: &str) -> Result<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Error::Protocol(format!("missing {name}")))
}

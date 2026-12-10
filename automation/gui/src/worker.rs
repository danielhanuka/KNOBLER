//! Workflow worker. Grants, approvals and the screen-lock state are loaded from
//! the session before every step. On STOP or lock the worker exits without
//! killing its children: those children inherit this process group, and the
//! broker signals the group after any worker exit.

use crate::action::{self, ApprovalLedger, AppLedger, Decision};
use crate::desktop::{Desktop, Fault};
use crate::disk;
use crate::lock;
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
    let lock_probe = req(args, "--lock-probe")?;
    run_job(
        Path::new(&profile),
        Path::new(&job),
        Path::new(&fixtures),
        Path::new(&lock_probe),
    )
}

pub fn run_job(profile: &Path, job: &Path, fixtures: &Path, lock_probe: &Path) -> Result<i32> {
    let workflow = Workflow::decode(&fs::read_to_string(job)?)?;
    let mut desktop = Desktop::new(profile.to_path_buf());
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
        if suspended(profile, lock_probe) {
            return finish(
                profile,
                RunStatus::Suspended,
                completed,
                "screen_locked",
                text::suspended_inflight(),
                &reads,
            );
        }
        match step {
            Step::Hold => {
                audit(profile, "allow", "ok", "hold")?;
                match hold(profile, lock_probe)? {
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
                    HoldEnd::Suspended => {
                        return finish(
                            profile,
                            RunStatus::Suspended,
                            completed,
                            "screen_locked",
                            text::suspended_inflight(),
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
                // Report what the wait saw. Probing again could miss a lock
                // that has already lifted and mislabel it as STOP.
                let end = match wait_gate(profile, lock_probe, name)? {
                    GateEnd::Open => None,
                    GateEnd::Stopped => {
                        Some((RunStatus::Stopped, "stopped", text::stopped_inflight()))
                    }
                    GateEnd::Suspended => Some((
                        RunStatus::Suspended,
                        "screen_locked",
                        text::suspended_inflight(),
                    )),
                };
                if let Some((status, code, message)) = end {
                    return finish(profile, status, completed, code, message, &reads);
                }
            }
            other => {
                let outcome = apply(profile, fixtures, lock_probe, &mut desktop, other, &mut reads)?;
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
    lock_probe: &Path,
    desktop: &mut Desktop,
    step: &Step,
    reads: &mut Vec<(String, String)>,
) -> Result<Option<(RunStatus, String, String)>> {
    let current = desktop.current().map(|bundle| bundle.to_string());
    let grants = AppLedger::load(&profile.join("grants.ledger"))?;
    let suspended = suspended(profile, lock_probe);
    // Deciding and consuming a one-shot approval happen under the ledger lock,
    // before the effect, so one approval never runs an action twice.
    let decision = ApprovalLedger::update(&profile.join("approvals.ledger"), |ledger| {
        let decision = action::decide(
            grants.grants(),
            ledger.approvals(),
            suspended,
            step,
            current.as_deref(),
        );
        if decision.is_allow()
            && let (Some(action), Some(app)) = (step.sensitive(), current.as_deref())
        {
            ledger.consume(action, app, &audit_detail(step))?;
        }
        Ok(decision)
    })?;
    audit(
        profile,
        kind(&decision),
        decision.code(),
        &audit_detail(step),
    )?;
    if matches!(decision, Decision::Deny { code: "suspended", .. }) {
        // The lock arrived between the pre-step check and this decision: it is
        // a suspension, not a denial.
        return Ok(Some((
            RunStatus::Suspended,
            "screen_locked".to_string(),
            text::suspended_inflight(),
        )));
    }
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
        Step::Focus { app } => desktop.focus(fixtures, app).err(),
        Step::Click { id } => desktop.click(id).err(),
        Step::Read { id, expect } => match desktop.read_text(id) {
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
        Step::Type { id, text } => desktop.set_text(id, text).err(),
        Step::Delete { id } => desktop.delete(id).err(),
        Step::Export { id } => desktop.export(id).err(),
        Step::RevealSecret { id } => desktop.reveal_secret(id).err(),
        Step::Install { id } => desktop.install(id).err(),
        Step::Send { id } => desktop.send(id).err(),
        Step::Hold | Step::WaitFile { .. } => None,
    };
    Ok(fault.map(fault_outcome))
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
        Fault::NotAButton(id) => (
            RunStatus::Failed,
            "not_a_button".into(),
            text::no_such_element(&id),
        ),
        Fault::NotASecret(id) => (
            RunStatus::Failed,
            "not_a_secret".into(),
            text::no_such_element(&id),
        ),
        Fault::MissingApp(bundle) => (
            RunStatus::Failed,
            "missing_app".into(),
            text::missing_app(&bundle),
        ),
    }
}

enum HoldEnd {
    Done,
    Stopped,
    Suspended,
    TimedOut,
}

fn hold(profile: &Path, lock_probe: &Path) -> Result<HoldEnd> {
    // Children stay in this process group. Do not give them a new group, and
    // do not kill them when STOP or lock is observed: the broker's group
    // signal is the mechanism under test.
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
        if suspended(profile, lock_probe) {
            break HoldEnd::Suspended;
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

enum GateEnd {
    Open,
    Stopped,
    Suspended,
}

fn wait_gate(profile: &Path, lock_probe: &Path, name: &str) -> Result<GateEnd> {
    let gate = profile.join("gates").join(name);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if stop_requested(profile) {
            return Ok(GateEnd::Stopped);
        }
        if suspended(profile, lock_probe) {
            return Ok(GateEnd::Suspended);
        }
        if gate.is_file() {
            return Ok(GateEnd::Open);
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

fn suspended(profile: &Path, lock_probe: &Path) -> bool {
    profile.join("suspended").is_file() || lock::read_locked(lock_probe).unwrap_or(true)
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
    if status == RunStatus::Suspended {
        // Durable even when the worker is the first to see the lock.
        disk::write_atomic(&profile.join("suspended"), b"1\n")?;
    }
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
        RunStatus::Suspended => 6,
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
        Step::Focus { app } => app.clone(),
        Step::Click { id }
        | Step::Read { id, .. }
        | Step::Type { id, .. }
        | Step::Delete { id }
        | Step::Export { id }
        | Step::RevealSecret { id }
        | Step::Install { id }
        | Step::Send { id } => id.clone(),
        Step::Hold => "hold".into(),
        Step::WaitFile { name } => name.clone(),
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

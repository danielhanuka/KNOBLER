//! Broker process. It spawns the worker in a new process group and, on STOP or
//! screen lock, signals that group so every descendant stops. Lock suspends
//! (a durable `suspended` marker); `resume` clears it.

use crate::action::{AppLedger, Approval, ApprovalLedger};
use crate::disk;
use crate::lock;
use crate::proc;
pub use crate::report::{RunReport, RunStatus};
use crate::session::Session;
use crate::text;
use crate::workflow::Workflow;
use crate::{AppGrant, Error, Result};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct StopHandle {
    dir: PathBuf,
    flag: Arc<std::sync::atomic::AtomicBool>,
    pgids: Arc<Mutex<Vec<u32>>>,
}

impl StopHandle {
    pub fn stop(&self) {
        self.flag.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Err(error) = proc::stop_session(&self.dir) {
            eprintln!("knobler-gui stop: {error}");
        }
        let pgids = self.pgids.lock().expect("pgids").clone();
        for pgid in pgids {
            proc::kill_group(pgid);
        }
    }

    pub fn requested(&self) -> bool {
        self.flag.load(std::sync::atomic::Ordering::SeqCst) || self.dir.join("STOP").is_file()
    }
}

pub struct Broker {
    session: Session,
    worker: PathBuf,
    lock_probe: PathBuf,
    stop: StopHandle,
}

impl Broker {
    pub fn create(dir: &Path, worker: PathBuf, lock_probe: PathBuf) -> Result<Broker> {
        let session = Session::create(dir)?;
        Ok(Self::from_session(session, worker, lock_probe))
    }

    pub fn open(dir: &Path, worker: PathBuf, lock_probe: PathBuf) -> Result<Broker> {
        let session = Session::open(dir)?;
        Ok(Self::from_session(session, worker, lock_probe))
    }

    fn from_session(session: Session, worker: PathBuf, lock_probe: PathBuf) -> Broker {
        let stop = StopHandle {
            dir: session.dir().to_path_buf(),
            flag: Arc::new(std::sync::atomic::AtomicBool::new(session.halted())),
            pgids: Arc::new(Mutex::new(Vec::new())),
        };
        Broker {
            session,
            worker,
            lock_probe,
            stop,
        }
    }

    pub fn dir(&self) -> &Path {
        self.session.dir()
    }

    pub fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }

    pub fn clipboard(&self) -> Result<String> {
        self.session.clipboard()
    }

    pub fn grant(&self, grant: AppGrant) -> Result<()> {
        let mut ledger = AppLedger::load(&self.dir().join("grants.ledger"))?;
        ledger.insert(grant)
    }

    pub fn revoke(&self, id: &str) -> Result<()> {
        let mut ledger = AppLedger::load(&self.dir().join("grants.ledger"))?;
        ledger.revoke(id)
    }

    pub fn approve(&self, approval: Approval) -> Result<()> {
        ApprovalLedger::update(&self.dir().join("approvals.ledger"), |ledger| {
            ledger.insert(approval)
        })
    }

    pub fn revoke_approval(&self, id: &str) -> Result<()> {
        ApprovalLedger::update(&self.dir().join("approvals.ledger"), |ledger| {
            ledger.revoke(id)
        })
    }

    pub fn resume(&self) -> Result<()> {
        proc::clear_halt(self.dir())?;
        self.stop
            .flag
            .store(false, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    /// Whether the screen is locked right now.
    pub fn locked(&self) -> Result<bool> {
        lock::read_locked(&self.lock_probe)
    }

    pub fn run(&self, workflow: &Workflow, fixtures: &Path) -> Result<RunReport> {
        // A second run would overwrite the first one's job and `pgids`, and
        // STOP would no longer reach the first process group.
        let Some(_run_lock) = disk::FileLock::try_acquire(&self.dir().join("run.lock"))? else {
            return Err(Error::Session("this session already has a run in progress".into()));
        };
        if self.halted() {
            return Ok(RunReport::stopped_idle());
        }
        if self.suspended() {
            return Ok(RunReport::suspended_idle());
        }
        if self.locked().unwrap_or(true) {
            disk::write_atomic(&self.dir().join("suspended"), b"1\n")?;
            return Ok(RunReport::suspended_idle());
        }
        let fixtures = fixtures.canonicalize()?;
        let dir = self.dir();
        let job = dir.join("job.txt");
        disk::write_atomic(&job, workflow.encode().as_bytes())?;
        disk::write_atomic(&dir.join("status.log"), b"")?;
        let _ = fs::remove_file(dir.join("result.txt"));
        let _ = fs::remove_file(dir.join("spawned.pids"));
        let _ = fs::remove_file(dir.join("pgids"));

        let mut cmd = proc::command(&self.worker);
        cmd.arg("worker")
            .arg("--profile")
            .arg(dir)
            .arg("--job")
            .arg(&job)
            .arg("--fixtures")
            .arg(&fixtures)
            .arg("--lock-probe")
            .arg(&self.lock_probe)
            .current_dir(dir)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", dir.join("home"))
            .env("TMPDIR", dir.join("tmp"))
            .env("LANG", "en_US.UTF-8")
            .stderr(Stdio::piped());
        let mut child = cmd.spawn()?;
        let pgid = child.id();
        self.stop.pgids.lock().expect("pgids").push(pgid);
        if let Err(error) = disk::write_atomic(&dir.join("pgids"), format!("{pgid}\n").as_bytes()) {
            proc::kill_group(pgid);
            let _ = child.wait();
            return Err(error.into());
        }
        let stderr = child.stderr.take().map(spawn_reader);

        let deadline = Instant::now() + Duration::from_secs(40);
        let mut last_lock_check = Instant::now() - Duration::from_secs(60);
        let outcome = loop {
            if self.stop.requested() {
                for id in self.stop.pgids.lock().expect("pgids").clone() {
                    proc::kill_group(id);
                }
                let _ = child.wait();
                break self.stopped_report(pgid);
            }
            if last_lock_check.elapsed() >= Duration::from_millis(50) {
                last_lock_check = Instant::now();
                if lock::read_locked(&self.lock_probe).unwrap_or(true) {
                    for id in self.stop.pgids.lock().expect("pgids").clone() {
                        proc::kill_group(id);
                    }
                    let _ = child.wait();
                    disk::write_atomic(&dir.join("suspended"), b"1\n")?;
                    break self.suspended_report(pgid);
                }
            }
            match child.try_wait()? {
                Some(status) => {
                    // However the worker ended (STOP, lock, Ask, crash), its
                    // descendants must not outlive it. Signal the group first,
                    // then classify; this does not depend on which process saw
                    // the lock or STOP first.
                    proc::kill_group(pgid);
                    if self.stop.requested() || self.halted() {
                        break self.stopped_report(pgid);
                    }
                    if self.worker_reported_suspension() {
                        disk::write_atomic(&dir.join("suspended"), b"1\n")?;
                        break self.suspended_report(pgid);
                    }
                    break self.finished_report(pgid, status.success(), &stderr);
                }
                None if Instant::now() >= deadline => {
                    proc::kill_group(pgid);
                    let _ = child.wait();
                    let mut report = self.stopped_report(pgid);
                    if !self.stop.requested() {
                        report.status = RunStatus::Failed;
                        report.code = "timeout".into();
                        report.message = text::stopped_inflight();
                    }
                    break report;
                }
                None => thread::sleep(Duration::from_millis(10)),
            }
        };
        self.stop
            .pgids
            .lock()
            .expect("pgids")
            .retain(|id| *id != pgid);
        let _ = fs::remove_file(dir.join("pgids"));
        Ok(outcome)
    }

    /// Whether the exited worker stopped because of the screen lock. A missing
    /// or unreadable report while the screen is locked counts as well.
    fn worker_reported_suspension(&self) -> bool {
        match RunReport::read(&self.dir().join("result.txt")) {
            Ok(report) => report.status == RunStatus::Suspended,
            Err(_) => lock::read_locked(&self.lock_probe).unwrap_or(true),
        }
    }

    fn halted(&self) -> bool {
        self.dir().join("halted").is_file() || self.dir().join("STOP").is_file()
    }

    fn suspended(&self) -> bool {
        self.dir().join("suspended").is_file()
    }

    fn stopped_report(&self, pgid: u32) -> RunReport {
        let pids = self.spawned_pids(pgid);
        let surviving = proc::surviving(&pids);
        RunReport {
            status: RunStatus::Stopped,
            steps_completed: count_steps(&self.dir().join("status.log")),
            code: "stopped".into(),
            message: text::stopped_inflight(),
            reads: Vec::new(),
            spawned_pids: pids,
            surviving_pids: surviving,
            worker_pid: Some(pgid),
        }
    }

    fn suspended_report(&self, pgid: u32) -> RunReport {
        let pids = self.spawned_pids(pgid);
        let surviving = proc::surviving(&pids);
        RunReport {
            status: RunStatus::Suspended,
            steps_completed: count_steps(&self.dir().join("status.log")),
            code: "screen_locked".into(),
            message: text::suspended_inflight(),
            reads: Vec::new(),
            spawned_pids: pids,
            surviving_pids: surviving,
            worker_pid: Some(pgid),
        }
    }

    fn finished_report(
        &self,
        pgid: u32,
        success: bool,
        stderr: &Option<Arc<Mutex<Vec<u8>>>>,
    ) -> RunReport {
        let path = self.dir().join("result.txt");
        match RunReport::read(&path) {
            Ok(mut report) => {
                report.worker_pid = Some(pgid);
                let pids = self.spawned_pids(pgid);
                report.spawned_pids = pids.clone();
                report.surviving_pids = proc::surviving(&pids);
                report
            }
            Err(_) => {
                let tail = stderr_tail(stderr);
                RunReport {
                    status: RunStatus::Failed,
                    steps_completed: count_steps(&self.dir().join("status.log")),
                    code: if success { "bad_result" } else { "worker_lost" }.into(),
                    message: format!(
                        "העובד נעצר בלי דוח. הסשן הזמני נשמר. {}",
                        text::lri(clip(&tail))
                    ),
                    reads: Vec::new(),
                    spawned_pids: self.spawned_pids(pgid),
                    surviving_pids: Vec::new(),
                    worker_pid: Some(pgid),
                }
            }
        }
    }

    fn spawned_pids(&self, pgid: u32) -> Vec<u32> {
        let mut pids = proc::read_pids(&self.dir().join("spawned.pids"));
        if !pids.contains(&pgid) {
            pids.insert(0, pgid);
        }
        pids
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        let pgids = self
            .stop
            .pgids
            .lock()
            .expect("pgids")
            .drain(..)
            .collect::<Vec<_>>();
        for pgid in pgids {
            proc::kill_group(pgid);
        }
    }
}

fn count_steps(path: &Path) -> usize {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("step "))
        .count()
}

fn spawn_reader<R: Read + Send + 'static>(mut reader: R) -> Arc<Mutex<Vec<u8>>> {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let out = buf.clone();
    thread::spawn(move || {
        let mut chunk = [0u8; 1024];
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if let Ok(mut guard) = out.lock() {
                guard.extend_from_slice(&chunk[..n]);
            }
        }
    });
    buf
}

fn stderr_tail(stderr: &Option<Arc<Mutex<Vec<u8>>>>) -> String {
    thread::sleep(Duration::from_millis(20));
    let Some(buf) = stderr else {
        return String::new();
    };
    let bytes = buf.lock().expect("stderr").clone();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

fn clip(text: &str) -> String {
    let mut clipped: String = text.chars().take(240).collect();
    if text.chars().count() > 240 {
        clipped.push('…');
    }
    clipped
}

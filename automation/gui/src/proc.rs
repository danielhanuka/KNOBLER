//! Process-group STOP. The worker is spawned with `process_group(0)`, so its
//! pid is the group id. Children inherit that group. Signalling the group
//! reaches every process the worker spawned, which is what the lock/STOP
//! acceptance observes.

use crate::disk;
use crate::{Error, Result};
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub fn kill_group(pgid: u32) {
    if pgid <= 1 {
        return;
    }
    let _ = signal(pgid, "-TERM");
    thread::sleep(Duration::from_millis(100));
    let _ = signal(pgid, "-KILL");
}

fn signal(pgid: u32, sig: &str) -> io::Result<()> {
    let status = Command::new("/bin/kill")
        .args([sig, "--", &format!("-{pgid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("kill {sig} -{pgid} -> {status}")))
    }
}

pub fn pid_alive(pid: u32) -> bool {
    if pid <= 1 {
        return false;
    }
    Command::new("/bin/kill")
        .args(["-0", "--", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn read_pids(path: &Path) -> Vec<u32> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines().filter_map(|line| line.parse().ok()).collect()
}

pub fn surviving(pids: &[u32]) -> Vec<u32> {
    let mut left = pids.to_vec();
    for _ in 0..20 {
        left.retain(|pid| pid_alive(*pid));
        if left.is_empty() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    left
}

/// Durable STOP for a session, including one opened by another process.
pub fn stop_session(dir: &Path) -> Result<()> {
    if !dir.join("marker").is_file() {
        return Err(Error::Session(format!(
            "{} is not a disposable GUI session",
            dir.display()
        )));
    }
    disk::write_atomic(&dir.join("halted"), b"1\n")?;
    disk::write_atomic(&dir.join("STOP"), b"1\n")?;
    for pgid in read_pids(&dir.join("pgids")) {
        kill_group(pgid);
    }
    Ok(())
}

pub fn clear_halt(dir: &Path) -> Result<()> {
    let _ = fs::remove_file(dir.join("halted"));
    let _ = fs::remove_file(dir.join("STOP"));
    let _ = fs::remove_file(dir.join("suspended"));
    Ok(())
}

/// Spawn helper used by the broker. The child is a new process-group leader.
pub fn command(bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null());
    cmd
}

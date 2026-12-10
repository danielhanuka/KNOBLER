//! Screen-lock probe. The broker treats anything other than `locked=0` on the
//! probe's stdout as locked (fail-closed): if the console session cannot be
//! read, GUI automation must not proceed.

use crate::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const PROBE_LIMIT: Duration = Duration::from_secs(2);

/// Path to the CoreGraphics probe compiled by build.rs.
pub fn system_probe() -> PathBuf {
    PathBuf::from(env!("KNOBLER_GUI_LOCKPROBE"))
}

/// Run the probe and report whether the screen is locked.
pub fn read_locked(probe: &Path) -> Result<bool> {
    let fail = |e: std::io::Error| Error::Lock(format!("lock probe {}: {e}", probe.display()));
    let mut child = Command::new(probe)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(fail)?;
    // A probe that hangs must not stall the broker while automation runs.
    let deadline = Instant::now() + PROBE_LIMIT;
    while child.try_wait().map_err(fail)?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(2));
    }
    let output = child.wait_with_output().map_err(fail)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().next().unwrap_or("").trim();
    if output.status.success() && line == "locked=0" {
        return Ok(false);
    }
    // Fail closed: any other output (including "locked=1" or an error) suspends.
    Ok(true)
}

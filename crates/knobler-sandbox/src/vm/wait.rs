//! Run a child with a timeout and captured output. A full pipe must not stall the child, so stdout
//! and stderr are drained on background threads the way the host backend does.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::{Error, Result};

pub struct Finished {
    pub status: std::process::ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

pub fn finish(cmd: &mut Command, timeout: Duration) -> Result<Finished> {
    let mut child = cmd
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let pgid = child.id();
    let out = reader(child.stdout.take().expect("piped stdout"));
    let err = reader(child.stderr.take().expect("piped stderr"));
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() >= timeout {
            kill_group(pgid);
            let _ = child.wait();
            std::thread::sleep(Duration::from_millis(30));
            return Err(Error::Unavailable(format!(
                "command timed out after {}s: {}",
                timeout.as_secs(),
                clip(&take(&err))
            )));
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    std::thread::sleep(Duration::from_millis(30));
    Ok(Finished {
        status,
        stdout: take(&out),
        stderr: take(&err),
    })
}

fn reader<R: Read + Send + 'static>(mut r: R) -> Arc<Mutex<Vec<u8>>> {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let b = buf.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n) = r.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if let Ok(mut g) = b.lock() {
                g.extend_from_slice(&chunk[..n]);
            }
        }
    });
    buf
}

fn take(b: &Arc<Mutex<Vec<u8>>>) -> String {
    b.lock()
        .map(|g| String::from_utf8_lossy(&g).into_owned())
        .unwrap_or_default()
}

fn kill_group(pgid: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{pgid}")])
        .stderr(Stdio::null())
        .status();
}

fn clip(s: &str) -> String {
    let t: String = s.chars().take(400).collect();
    t
}

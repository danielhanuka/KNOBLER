//! Bounded execution of repository code.
//!
//! Every program from the repository runs with a cleared environment, no
//! stdin and a wall-clock limit that kills its whole process group. This is
//! not an OS sandbox: a caller that has one passes it as `wrapper`.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use knobler_gates::Check;

use super::types::{RoutineError, validate_program};

const OUTPUT_LIMIT: u64 = 64 * 1024;

/// Exits non-zero when the child fails or outlives `$1` seconds.
const WATCHDOG: &str = r#"limit=$1; shift
set -m
"$@" & child=$!
( sleep "$limit"; kill -KILL -- -"$child" ) >/dev/null 2>&1 & dog=$!
wait "$child"; status=$?
kill -KILL -- -"$dog" 2>/dev/null
kill -KILL -- -"$child" 2>/dev/null
exit "$status""#;

/// How repository code is allowed to run.
#[derive(Clone, Debug)]
pub struct RunLimits {
    pub timeout: Duration,
    /// The whole environment of the child. Nothing is inherited.
    pub env: Vec<(OsString, OsString)>,
    /// Program and arguments placed before every command, for example a
    /// sandbox launcher. Empty means no OS sandbox.
    pub wrapper: Vec<OsString>,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            wrapper: Vec::new(),
        }
    }
}

impl RunLimits {
    fn argv(&self, command: &[OsString]) -> Vec<OsString> {
        let mut argv = self.wrapper.clone();
        argv.extend_from_slice(command);
        argv
    }

    /// A `knobler-gates` check that obeys the same limits.
    pub(crate) fn gate_check(&self, command: &[OsString]) -> Check {
        let seconds = self.timeout.as_secs().max(1).to_string();
        let mut args: Vec<OsString> = vec![
            "-c".into(),
            WATCHDOG.into(),
            "knobler-watchdog".into(),
            seconds.into(),
            "/usr/bin/env".into(),
            "-i".into(),
        ];
        for (key, value) in &self.env {
            let mut pair = key.clone();
            pair.push("=");
            pair.push(value);
            args.push(pair);
        }
        args.extend(self.argv(command));
        Check {
            program: "/bin/sh".into(),
            args,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecResult {
    /// 128 plus the signal number when the process was killed by a signal.
    pub exit_code: i32,
    pub stderr: String,
    pub timed_out: bool,
}

impl ExecResult {
    /// A Rust panic (101), an unrunnable program or signal-style exit (126+).
    /// An ordinary rejection such as exit 1 or 2 is not a crash.
    pub fn crashed(&self) -> bool {
        !self.timed_out && (self.exit_code == 101 || self.exit_code >= 126)
    }
}

struct Capture(PathBuf);

impl Capture {
    fn create() -> io::Result<(Self, File)> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "knobler-routine-{}-{}.err",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match File::options().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((Self(path), file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Run `sh <program> <args>` inside `checkout`.
pub fn run_program(
    limits: &RunLimits,
    checkout: &Path,
    program: &str,
    args: &[String],
) -> Result<ExecResult, RoutineError> {
    validate_program(program)?;
    let mut command: Vec<OsString> = vec!["/bin/sh".into(), checkout.join(program).into()];
    command.extend(args.iter().map(OsString::from));
    let argv = limits.argv(&command);
    // Output goes to a file so a stray grandchild cannot hold a pipe open.
    let (capture, sink) = Capture::create()?;
    let mut child = Command::new(&argv[0])
        .args(&argv[1..])
        .current_dir(checkout)
        .env_clear()
        .envs(limits.env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(sink))
        .process_group(0)
        .spawn()?;
    let group = format!("-{}", child.id());
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= limits.timeout {
            timed_out = true;
            kill_group(&group);
            child.kill()?;
            break child.wait()?;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    kill_group(&group);
    let mut bytes = Vec::new();
    File::open(&capture.0)?
        .take(OUTPUT_LIMIT)
        .read_to_end(&mut bytes)?;
    let exit_code = {
        use std::os::unix::process::ExitStatusExt;
        status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
    };
    Ok(ExecResult {
        exit_code,
        stderr: String::from_utf8_lossy(&bytes).into_owned(),
        timed_out,
    })
}

/// Best effort: an already empty group is not an error.
fn kill_group(group: &str) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", group])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

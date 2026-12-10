//! Isolated Mac GUI broker (AUT-02).
//!
//! The daemon owns policy; this crate is the broker the daemon can launch as a
//! separate process. A GUI action runs only inside a disposable session: benign
//! actions (`focus`, `click`, `read`, `type`) need a per-app grant, and
//! sensitive actions (`delete`, `export`, `reveal-secret`, `install`, `send`)
//! always Ask — each execution needs its own approval for that exact action,
//! app and target. When the Mac screen locks, the broker suspends: the worker
//! process group is signalled and the session is marked suspended until
//! `resume`.
//!
//! The driver exercises a fixture desktop. It does not post real macOS
//! Accessibility events and it does not read the owner's pasteboard, keyboard,
//! or applications. The live run is accepted at G5.

mod accept;
mod action;
mod broker;
mod desktop;
mod disk;
mod lock;
mod proc;
mod report;
mod session;
mod text;
mod worker;
mod workflow;

pub use accept::run_acceptance;
pub use action::{AppGrant, Approval, Decision, GAction};
pub use broker::{Broker, RunReport, RunStatus, StopHandle};
pub use lock::system_probe;
pub use session::EMPTY_CLIPBOARD;
pub use text::lri;
pub use workflow::{
    Step, Workflow, demo, hold, sensitive_delete, sensitive_export, sensitive_install,
    sensitive_reveal, sensitive_send,
};

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Failure before a workflow decision (bad session, I/O, refused host dir,
/// unreadable lock probe).
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Session(String),
    Protocol(String),
    Lock(String),
    /// The live GUI is not started here. G5 accepts that run.
    LiveDeferred(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Session(s) | Error::Protocol(s) | Error::Lock(s) | Error::LiveDeferred(s) => {
                f.write_str(s)
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Refuse to drive the real GUI. The live run is accepted at G5.
pub fn launch_live_gui() -> Result<PathBuf> {
    Err(Error::LiveDeferred(text::live_deferred()))
}

/// CLI entry used by the `knobler-gui` binary.
pub fn cli(args: &[String]) -> i32 {
    match cli_inner(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("knobler-gui: {e}");
            1
        }
    }
}

fn cli_inner(args: &[String]) -> Result<i32> {
    if args.is_empty() {
        eprintln!("{USAGE}");
        return Ok(2);
    }
    match args[0].as_str() {
        "worker" => worker::cli(&args[1..]),
        "accept" => {
            let text = run_acceptance(&std::env::current_exe()?)?;
            print!("{text}");
            Ok(if text.lines().take(3).all(|l| l.ends_with("pass")) {
                0
            } else {
                1
            })
        }
        "run" => {
            let state = flag(args, "--state")?;
            let fixtures = flag(args, "--fixtures")?;
            let name = flag(args, "--workflow")?;
            let lock_probe = flag(args, "--lock-probe")
                .map(PathBuf::from)
                .unwrap_or_else(|_| lock::system_probe());
            let workflow = Workflow::preset(&name)
                .ok_or_else(|| Error::Protocol(format!("unknown workflow {name}")))?;
            let broker = Broker::open(
                PathBuf::from(state).as_path(),
                std::env::current_exe()?,
                lock_probe,
            )?;
            let report = broker.run(&workflow, PathBuf::from(fixtures).as_path())?;
            print!("{}", report.render());
            Ok(0)
        }
        "stop" => {
            let state = flag(args, "--state")?;
            proc::stop_session(PathBuf::from(state).as_path())?;
            println!("status=stopped");
            Ok(0)
        }
        "resume" => {
            let state = flag(args, "--state")?;
            let broker = Broker::open(
                PathBuf::from(state).as_path(),
                std::env::current_exe()?,
                lock::system_probe(),
            )?;
            broker.resume()?;
            println!("status=resumed");
            Ok(0)
        }
        "approve" => {
            let state = flag(args, "--state")?;
            let id = flag(args, "--id")?;
            let action = flag(args, "--action")?;
            let app = flag(args, "--app")?;
            let target = flag(args, "--target")?;
            let broker = Broker::open(
                PathBuf::from(state).as_path(),
                std::env::current_exe()?,
                lock::system_probe(),
            )?;
            broker.approve(Approval::parse(&id, &action, &app, &target)?)?;
            println!("status=approved");
            Ok(0)
        }
        "revoke-approval" => {
            let state = flag(args, "--state")?;
            let id = flag(args, "--id")?;
            let broker = Broker::open(
                PathBuf::from(state).as_path(),
                std::env::current_exe()?,
                lock::system_probe(),
            )?;
            broker.revoke_approval(&id)?;
            println!("status=revoked");
            Ok(0)
        }
        "lock-probe" => {
            let probe = flag(args, "--path")
                .map(PathBuf::from)
                .unwrap_or_else(|_| lock::system_probe());
            let locked = lock::read_locked(&probe)?;
            println!("locked={}", if locked { 1 } else { 0 });
            Ok(0)
        }
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(0)
        }
        other => {
            eprintln!("unknown command {other}\n{USAGE}");
            Ok(2)
        }
    }
}

fn flag(args: &[String], name: &str) -> Result<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
        .filter(|v| !v.is_empty() && !v.starts_with("--"))
        .ok_or_else(|| Error::Protocol(format!("missing {name}")))
}

const USAGE: &str = "\
knobler-gui — isolated Mac GUI broker

  knobler-gui accept
  knobler-gui run --state DIR --fixtures DIR --workflow demo|hold|sensitive-export [--lock-probe PATH]
  knobler-gui stop --state DIR
  knobler-gui resume --state DIR
  knobler-gui approve --state DIR --id ID --action ACTION --app BUNDLE --target TARGET
  knobler-gui revoke-approval --state DIR --id ID
  knobler-gui lock-probe [--path PATH]
  knobler-gui worker --profile DIR --job FILE --fixtures DIR --lock-probe PATH
";

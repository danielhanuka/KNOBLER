//! Browser automation broker on a disposable profile (AUT-01).
//!
//! The daemon owns policy; this crate is the broker the daemon can launch.
//! A workflow runs only against grants stored in the profile. Those grants are
//! read from disk before every step, so a revoke survives reconnect. STOP
//! marks the profile halted and signals every process in the worker's group.
//!
//! The headless driver reads fixture pages. It does not launch a browser and
//! it does not read the owner's Chrome, Safari, Firefox or Edge profile.

mod accept;
mod broker;
mod disk;
mod fixture;
mod grant;
mod proc;
mod profile;
mod report;
mod text;
mod worker;
mod workflow;

pub use accept::run_acceptance;
pub use broker::{Broker, RunReport, RunStatus, StopHandle};
pub use grant::{Action, Decision, Grant};
pub use profile::EMPTY_COOKIES;
pub use text::lri;
pub use workflow::{Source, Step, Workflow, demo, hold, two_pages_with_gate};

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Failure before a workflow decision (bad profile, I/O, refused host profile).
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Profile(String),
    Protocol(String),
    /// The live browser is not started here. G5 accepts that run.
    LiveDeferred(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Profile(s) | Error::Protocol(s) | Error::LiveDeferred(s) => f.write_str(s),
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

/// Refuse to start a real browser. The live run is accepted at G5.
pub fn launch_live_browser() -> Result<PathBuf> {
    Err(Error::LiveDeferred(
        "דפדפן חי לא הופעל. הריצה החיה מתקבלת בשער G5. הפרופיל הזמני נשמר ואין גישה לפרופיל הדפדפן של המשתמש.".into(),
    ))
}

/// CLI entry used by the `knobler-browser` binary.
pub fn cli(args: &[String]) -> i32 {
    match cli_inner(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("knobler-browser: {e}");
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
            let workflow = Workflow::preset(&name)
                .ok_or_else(|| Error::Protocol(format!("unknown workflow {name}")))?;
            let state = PathBuf::from(state);
            let broker = Broker::open(&state, std::env::current_exe()?)?;
            let fixtures = PathBuf::from(fixtures);
            let report = broker.run(&workflow, &fixtures)?;
            print!("{}", report.render());
            Ok(0)
        }
        "stop" => {
            let state = flag(args, "--state")?;
            proc::stop_profile(PathBuf::from(state).as_path())?;
            println!("status=stopped");
            Ok(0)
        }
        "resume" => {
            let state = flag(args, "--state")?;
            let state = PathBuf::from(state);
            let broker = Broker::open(&state, std::env::current_exe()?)?;
            broker.resume()?;
            println!("status=resumed");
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
knobler-browser — disposable-profile browser broker

  knobler-browser accept
  knobler-browser run --state DIR --fixtures DIR --workflow demo|hold|export-cookies|tainted
  knobler-browser stop --state DIR
  knobler-browser resume --state DIR
  knobler-browser worker --profile DIR --job FILE --fixtures DIR
";

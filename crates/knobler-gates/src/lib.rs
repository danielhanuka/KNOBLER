//! Completion gates for a supervisor-owned, isolated candidate checkout.
//!
//! The caller must supply frozen acceptance commands, a trusted base revision and
//! scope, and authenticated probe and auditor adapters. Candidate code must run
//! under the caller's execution sandbox and must have no write access to gate
//! evidence, gate configuration or Git metadata. Keep the candidate snapshot
//! stable throughout verification.

mod perf;
mod scope;

pub use perf::{Metric, PerformanceProbe, Phase};

use std::{
    ffi::OsString,
    fs::File,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Workspace crate name.
pub const NAME: &str = "knobler-gates";

/// A completion record cannot be manufactured outside this module.
///
/// ```compile_fail
/// use knobler_gates::Run;
/// let _ = Run { done: true };
/// ```
#[derive(Default)]
pub struct Run {
    done: bool,
}

impl Run {
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Run all gates in order and persist evidence before publishing completion.
    /// Each attempt uses a new evidence path supplied by the supervisor.
    pub fn verify(
        &mut self,
        config: &Config<'_>,
        performance: &mut impl PerformanceProbe,
        auditor: &mut impl Auditor,
    ) -> io::Result<()> {
        if self.done {
            return Err(io::Error::other("run already completed"));
        }
        let mut evidence = File::options()
            .write(true)
            .create_new(true)
            .open(config.evidence)?;
        for (name, check) in [
            ("test", &config.test),
            ("build", &config.build),
            ("lint", &config.lint),
        ] {
            record(&mut evidence, name, check.run(config.checkout))?;
        }
        record(
            &mut evidence,
            "diff-scope",
            scope::check(config.checkout, config.base, config.allowed_paths),
        )?;
        perf::verify(performance, &mut evidence)?;

        let audit = auditor.identity();
        let independent = !audit.executor.trim().is_empty()
            && !audit.provider.trim().is_empty()
            && !config.implementer.executor.trim().is_empty()
            && !config.implementer.provider.trim().is_empty()
            && audit.executor != config.implementer.executor
            && (!config.require_distinct_provider || audit.provider != config.implementer.provider);
        record(
            &mut evidence,
            "auditor-independence",
            if independent {
                Ok(format!("provider {:?}", audit.provider))
            } else {
                Err(io::Error::other("independent auditor required"))
            },
        )?;
        record(
            &mut evidence,
            "audit",
            match auditor.review(config) {
                Ok(Verdict::Pass) => Ok("accepted".into()),
                Ok(Verdict::Reject) => Err(io::Error::other("auditor rejected candidate")),
                Err(_) => Err(io::Error::other("auditor unavailable")),
            },
        )?;
        writeln!(evidence, "completion gates passed")?;
        evidence.sync_all()?;
        self.done = true;
        Ok(())
    }
}

pub struct Config<'a> {
    pub checkout: &'a Path,
    /// Full Git object ID of the supervisor-approved base commit.
    pub base: &'a str,
    /// Repository-relative file or directory prefixes.
    pub allowed_paths: &'a [PathBuf],
    pub evidence: &'a Path,
    pub test: Check,
    pub build: Check,
    pub lint: Check,
    pub implementer: Identity<'a>,
    /// Set when a second eligible provider is available.
    pub require_distinct_provider: bool,
}

pub struct Identity<'a> {
    /// Canonical, authenticated executor identity supplied by the supervisor.
    pub executor: &'a str,
    pub provider: &'a str,
}

pub enum Verdict {
    Pass,
    Reject,
}

pub trait Auditor {
    fn identity(&self) -> Identity<'_>;
    /// Review the candidate diff against the frozen acceptance commands.
    fn review(&mut self, config: &Config<'_>) -> io::Result<Verdict>;
}

/// A trusted command. Its output is discarded to keep secrets out of evidence.
pub struct Check {
    pub program: OsString,
    pub args: Vec<OsString>,
}

impl Check {
    fn run(&self, checkout: &Path) -> io::Result<String> {
        let status = Command::new(&self.program)
            .args(&self.args)
            .current_dir(checkout)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| {
                io::Error::other(format!("command launch failed ({:?})", error.kind()))
            })?;
        if status.success() {
            Ok(status.to_string())
        } else {
            Err(io::Error::other(status.to_string()))
        }
    }
}

fn record(file: &mut File, gate: &str, result: io::Result<String>) -> io::Result<()> {
    match result {
        Ok(detail) => {
            writeln!(file, "{gate} PASS {detail}")?;
            file.sync_all()
        }
        Err(error) => {
            writeln!(file, "{gate} FAIL {error}")?;
            file.sync_all()?;
            Err(error)
        }
    }
}

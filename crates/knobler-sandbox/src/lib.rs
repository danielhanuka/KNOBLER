//! knobler-sandbox: the `SandboxProvider` contract (docs/CONTRACTS.md).
//!
//! Backends: [`host`] (macOS Seatbelt, T27) and [`vm`] (Linux guest, T65). [`vm::open_default`] is always
//! the host. [`vm::open_portable`] uses the Linux guest only when the installed OS, RAM and a runtime qualify.
//!
//! A sandbox is created from a [`Profile`] (filesystem roots, network destinations, allowed commands and Git
//! operations, expiry). Every process a worker starts inherits the OS confinement of the sandbox, so the
//! guarantee holds for the whole process tree, not only for the first command (SEC-02).
//!
//! Layers, from the outside in:
//! 1. pre-exec check in [`SandboxProvider::exec`]: expiry, command allowlist, Git operation grants;
//! 2. OS confinement of the process tree (macOS Seatbelt via `/usr/bin/sandbox-exec`, see [`host`]);
//! 3. egress allowlist: the tree may open network connections only to a loopback proxy owned by the
//!    provider ([`egress`]), which forwards to listed hosts and refuses everything else;
//! 4. a hash-chained audit log ([`audit`]) of every decision, outside every root the worker can write.
//!
//! The diff-scope gate (T09) is a separate, later layer.

pub mod audit;
pub mod egress;
pub mod host;
pub mod probe;
pub mod profile;
pub mod vm;

use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-sandbox";

/// A Git operation a worker may be granted. `Push` excludes forced updates; `ForcePush` must be granted
/// on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GitOp {
    Read,
    Commit,
    Fetch,
    Push,
    ForcePush,
}

impl GitOp {
    pub fn as_str(self) -> &'static str {
        match self {
            GitOp::Read => "read",
            GitOp::Commit => "commit",
            GitOp::Fetch => "fetch",
            GitOp::Push => "push",
            GitOp::ForcePush => "force-push",
        }
    }

    pub fn parse(s: &str) -> Option<GitOp> {
        Some(match s {
            "read" => GitOp::Read,
            "commit" => GitOp::Commit,
            "fetch" => GitOp::Fetch,
            "push" => GitOp::Push,
            "force-push" => GitOp::ForcePush,
            _ => return None,
        })
    }
}

/// A network destination on the egress allowlist. `host` is an exact name, an IP literal, or `*.suffix`
/// for any subdomain of `suffix`. `port: None` means any port.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Destination {
    pub host: String,
    pub port: Option<u16>,
}

impl Destination {
    pub fn new(host: &str, port: Option<u16>) -> Self {
        Destination {
            host: host.to_ascii_lowercase(),
            port,
        }
    }

    /// Parse `host`, `host:port` or `host:*`.
    pub fn parse(s: &str) -> Option<Destination> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if s.parse::<std::net::Ipv6Addr>().is_ok() {
            return Some(Destination::new(s, None));
        }
        match s.rsplit_once(':') {
            Some((h, "*")) if !h.is_empty() => Some(Destination::new(h, None)),
            Some((h, p)) if !h.is_empty() => p.parse().ok().map(|p| Destination::new(h, Some(p))),
            Some(_) => None,
            None => Some(Destination::new(s, None)),
        }
    }

    pub fn matches(&self, host: &str, port: u16) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let host_ok = match self.host.strip_prefix("*.") {
            Some(suffix) => host.len() > suffix.len() + 1 && host.ends_with(&format!(".{suffix}")),
            None => host == self.host,
        };
        host_ok && self.port.is_none_or(|p| p == port)
    }
}

impl fmt::Display for Destination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.port {
            Some(p) => write!(f, "{}:{}", self.host, p),
            None => write!(f, "{}:*", self.host),
        }
    }
}

/// What a sandbox may touch. Paths are canonicalised at `create`; they must exist.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Directories the tree may read (in addition to the write roots and the system).
    pub read_roots: Vec<PathBuf>,
    /// Directories the tree may write. Everything else on disk is read-only or unreadable.
    pub write_roots: Vec<PathBuf>,
    /// Egress allowlist, enforced by the provider's proxy.
    pub network: Vec<Destination>,
    /// Program names (basename) the first command may be. `None` allows any program; OS-level exec
    /// denials (LaunchServices, launchd, keychain CLI, sudo) apply regardless.
    pub commands: Option<BTreeSet<String>>,
    /// Git operations the profile allows at most.
    pub git: BTreeSet<GitOp>,
    /// After this instant every exec is denied.
    pub expiry: Option<SystemTime>,
    /// Working directory of every exec (must lie inside a write or read root).
    pub workdir: PathBuf,
    /// Extra environment for the worker (the daemon's own environment is never inherited).
    pub env: Vec<(String, String)>,
}

/// Per-exec grants. They narrow the profile; a grant the profile does not carry is denied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    pub git: BTreeSet<GitOp>,
}

/// One command to run inside a sandbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub timeout: Duration,
}

impl Cmd {
    pub fn new(program: &str, args: &[&str]) -> Self {
        Cmd {
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            timeout: Duration::from_secs(60),
        }
    }

    /// `/bin/sh -c script`: the script runs as a grandchild of the provider, so a check that only looked at
    /// the first command would not see what it does.
    pub fn sh(script: &str) -> Self {
        Cmd::new("/bin/sh", &["-c", script])
    }

    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }
}

/// Result of an exec.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecOutcome {
    /// Refused before anything ran (expiry, command allowlist, Git grant).
    Denied { reason: String, audit_seq: u64 },
    /// The confined tree ran. `status` is `None` when it was killed (timeout or destroy).
    Ran {
        status: Option<i32>,
        stdout: String,
        stderr: String,
        timed_out: bool,
        audit_seq: u64,
    },
}

impl ExecOutcome {
    pub fn success(&self) -> bool {
        matches!(
            self,
            ExecOutcome::Ran {
                status: Some(0),
                ..
            }
        )
    }
    pub fn audit_seq(&self) -> u64 {
        match self {
            ExecOutcome::Denied { audit_seq, .. } | ExecOutcome::Ran { audit_seq, .. } => {
                *audit_seq
            }
        }
    }
}

/// Opaque handle of a live sandbox.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SandboxId(pub String);

impl fmt::Display for SandboxId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A persisted sandbox: enough to resume the same confinement in a new provider (daemon restart).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub path: PathBuf,
}

#[derive(Debug)]
pub enum Error {
    /// The OS mechanism cannot be applied here; nothing ran unconfined.
    Unavailable(String),
    /// The profile is unsafe or malformed.
    InvalidProfile(String),
    UnknownSandbox(String),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable(s) => write!(f, "OS confinement unavailable: {s}"),
            Error::InvalidProfile(s) => write!(f, "invalid sandbox profile: {s}"),
            Error::UnknownSandbox(s) => write!(f, "unknown sandbox {s}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The contract every backend implements (`host` here, `vm` in T65); every backend passes the same
/// forbidden-action suite ([`probe`]).
pub trait SandboxProvider {
    fn create(&mut self, profile: &Profile) -> Result<SandboxId>;
    fn exec(&mut self, id: &SandboxId, cmd: &Cmd, grants: &Grants) -> Result<ExecOutcome>;
    fn snapshot(&mut self, id: &SandboxId) -> Result<Snapshot>;
    fn restore(&mut self, snapshot: &Snapshot) -> Result<SandboxId>;
    fn destroy(&mut self, id: &SandboxId) -> Result<()>;
}

fn risky_config(kv: &str) -> bool {
    // Allowlist: only keys that cannot change what a command executes or where it writes.
    let k = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
    let safe = k.starts_with("color.")
        || k.starts_with("advice.")
        || k == "user.name"
        || k == "user.email"
        || k == "init.defaultbranch"
        || k == "core.quotepath";
    !safe
}

/// Git operations a command line needs, for the pre-exec check. Only the first command is visible here;
/// what a script does later is confined by the OS layer (write roots, egress).
pub fn git_ops_needed(program: &str, args: &[String]) -> BTreeSet<GitOp> {
    let mut ops = BTreeSet::new();
    let base = program.rsplit('/').next().unwrap_or(program);
    if base != "git" {
        return ops;
    }
    // Skip global options. Unknown ones and config overrides that can change what a command does
    // (aliases, forced push refspecs, hooks, ssh/fsmonitor commands) fail closed: they need ForcePush.
    let mut i = 0;
    let mut risky = false;
    while i < args.len() && args[i].starts_with('-') {
        let a = args[i].as_str();
        match a {
            "-C" | "--git-dir" | "--work-tree" | "--namespace" | "--attr-source"
            | "--super-prefix" => i += 1,
            "-c" | "--config-env" => {
                i += 1;
                if args.get(i).map(|v| risky_config(v)).unwrap_or(true) {
                    risky = true;
                }
            }
            "--no-pager"
            | "-p"
            | "--paginate"
            | "-P"
            | "--bare"
            | "--no-replace-objects"
            | "--literal-pathspecs"
            | "--glob-pathspecs"
            | "--noglob-pathspecs"
            | "--icase-pathspecs"
            | "--no-optional-locks"
            | "--no-lazy-fetch"
            | "--no-advice" => {}
            _ if a.starts_with("--git-dir=")
                || a.starts_with("--work-tree=")
                || a.starts_with("--namespace=")
                || a.starts_with("--attr-source=")
                || a.starts_with("--super-prefix=") => {}
            _ if a.starts_with("-c") && a.len() > 2 => {
                if risky_config(&a[2..]) {
                    risky = true;
                }
            }
            _ if a.starts_with("-C") && a.len() > 2 => {}
            _ if a.starts_with("--config-env=") => risky = true,
            _ => risky = true,
        }
        i += 1;
    }
    if risky {
        ops.insert(GitOp::ForcePush);
    }
    let Some(sub) = args.get(i) else { return ops };
    let rest = &args[i + 1..];
    match sub.as_str() {
        "push" | "send-pack" => {
            // Fail closed: only a short list of known-harmless flags is allowed; any other option
            // (including git's unambiguous abbreviations such as --force-w, --pru, --del) needs ForcePush.
            let forced = sub == "send-pack"
                || rest.iter().any(|a| {
                    if let Some(l) = a.strip_prefix("--") {
                        !matches!(
                            l,
                            "" | "quiet"
                                | "verbose"
                                | "progress"
                                | "no-progress"
                                | "dry-run"
                                | "set-upstream"
                                | "tags"
                                | "follow-tags"
                                | "no-verify"
                                | "atomic"
                        )
                    } else if a.starts_with('-') && a.len() > 1 {
                        a[1..].chars().any(|c| !matches!(c, 'q' | 'v' | 'n' | 'u'))
                    } else {
                        (a.starts_with('+') || a.starts_with(':')) && a.len() > 1
                    }
                });
            ops.insert(if forced {
                GitOp::ForcePush
            } else {
                GitOp::Push
            });
        }
        "fetch" | "pull" | "clone" | "ls-remote" | "remote" | "submodule" => {
            ops.insert(GitOp::Fetch);
            if sub == "pull" {
                ops.insert(GitOp::Commit);
            }
        }
        "commit" | "merge" | "rebase" | "reset" | "checkout" | "switch" | "add" | "rm" | "mv"
        | "tag" | "branch" | "stash" | "cherry-pick" | "revert" | "restore" | "am" | "apply"
        | "worktree" | "config" | "update-ref" | "gc" | "init" => {
            ops.insert(GitOp::Commit);
        }
        _ => {
            ops.insert(GitOp::Read);
        }
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn git_bypasses_need_elevated_grants() {
        let f = |v: &[&str]| git_ops_needed("git", &s(v));
        for v in [
            &["--attr-source", "HEAD", "push", "--force", "o"][..],
            &["-c", "alias.p=push --force", "p"],
            &["-c", "remote.origin.push=+HEAD:main", "push", "origin"],
            &["push", "--prune", "origin"],
            &["--unknown-flag", "status"],
            &["--exec-path=./evil", "mycmd"],
            &["send-pack", "--force", "o", "HEAD:main"],
            &["push", "-qd", "origin", "b"],
            &["push", "--force-w", "origin", "HEAD:main"],
            &["push", "--pru", "origin"],
            &["push", "--mir", "origin"],
            &["push", "--del", "origin", "b"],
            &["-c", "remote.origin.receivepack=x", "push", "origin"],
        ] {
            assert!(f(v).contains(&GitOp::ForcePush), "{v:?}");
        }
        assert_eq!(f(&["-C", "d", "status"]), [GitOp::Read].into());
    }

    #[test]
    fn bare_ipv6_destination() {
        assert!(Destination::parse("::1").is_some());
    }

    #[test]
    fn skeleton_links() {
        assert_eq!(super::NAME, "knobler-sandbox");
    }

    #[test]
    fn destinations_match_exactly() {
        let d = Destination::parse("github.com:443").unwrap();
        assert!(d.matches("github.com", 443));
        assert!(d.matches("GitHub.com.", 443));
        assert!(!d.matches("github.com", 22));
        assert!(!d.matches("evilgithub.com", 443));
        assert!(!d.matches("github.com.evil.net", 443));
        let w = Destination::parse("*.crates.io:*").unwrap();
        assert!(w.matches("static.crates.io", 1));
        assert!(!w.matches("crates.io", 443));
        assert!(!w.matches("xcrates.io", 443));
        assert_eq!(Destination::parse("bad:port"), None);
        assert_eq!(Destination::parse(":443"), None);
    }

    #[test]
    fn force_push_is_recognised_in_every_spelling() {
        for a in [
            &["push", "--force"][..],
            &["push", "-f", "origin", "main"],
            &["push", "-uf", "origin"],
            &["push", "origin", "+main"],
            &["push", "--force-with-lease=main"],
            &["push", "--mirror"],
            &["push", "origin", ":main"],
            &["-C", "/x", "push", "--delete", "origin", "b"],
        ] {
            assert_eq!(
                git_ops_needed("/usr/bin/git", &s(a)),
                BTreeSet::from([GitOp::ForcePush]),
                "{a:?}"
            );
        }
        assert_eq!(
            git_ops_needed("git", &s(&["push", "origin", "main"])),
            BTreeSet::from([GitOp::Push])
        );
        assert_eq!(
            git_ops_needed("git", &s(&["-c", "user.name=b", "status"])),
            BTreeSet::from([GitOp::Read])
        );
        assert!(git_ops_needed("cargo", &s(&["push", "--force"])).is_empty());
    }
}

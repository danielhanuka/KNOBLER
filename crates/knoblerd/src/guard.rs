//! Daemon-side guards for every provider session and worker the daemon dispatches (T93 F3;
//! SEC-03, SEC-05, SEC-10).
//!
//! The library crates own the checks. This module is where the daemon calls them, so that no
//! dispatched session is library-only:
//!
//! | guard | library | daemon caller |
//! |---|---|---|
//! | credential paths | `knobler_providers::policy::deny_declared_credential` | [`check_paths`] |
//! | allowlisted hosts | `knobler_providers::policy::host_allowed` | [`check_hosts`] |
//! | taint channel | `knobler_policy::taint::open_child` | [`open_handoff`] |
//! | privileged-sink screen | `knobler_policy::taint::screen_privileged_sinks` | `exec::Runtime::authorize` |
//! | redaction | `knobler_policy::redact::SecretScanner` | [`Egress`] |

use std::{collections::BTreeSet, path::Path};

use knobler_policy::{
    Capability,
    redact::{EgressDecision, SecretScanner},
    taint::{ChildHandoff, TaggedValue, open_child},
};
use knobler_proto::{ProviderTurn, SessionSpec};
use knobler_providers::{manifest::Manifest, policy};
use knobler_store::Store;

/// Why a guard refused. The text is safe to log: it names a path or host, never content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    Credential(String),
    Host(String),
    /// The instructions were tainted or quoted tainted data.
    TaintedInstruction,
    /// The outbound text held a secret; the owner is asked before it leaves.
    SecretEgress(String),
    Journal(String),
}

impl Violation {
    /// The event name written to the step log.
    pub fn event(&self) -> &'static str {
        match self {
            Self::Credential(_) => "guard.credential_denied",
            Self::Host(_) => "guard.host_denied",
            Self::TaintedInstruction => "guard.tainted_instruction",
            Self::SecretEgress(_) => "guard.secret_egress_ask",
            Self::Journal(_) => "guard.journal_failed",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::Credential(d) | Self::Host(d) | Self::SecretEgress(d) | Self::Journal(d) => {
                d.clone()
            }
            Self::TaintedInstruction => "instructions carry tainted text".into(),
        }
    }
}

/// Refuse any path that is a provider credential store (SEC-05).
pub fn check_paths<'a>(
    paths: impl IntoIterator<Item = &'a str>,
    manifests: &[Manifest],
) -> Result<(), Violation> {
    for path in paths {
        policy::deny_declared_credential(Path::new(path), manifests)
            .map_err(Violation::Credential)?;
    }
    Ok(())
}

/// Refuse any host that is neither loopback nor an official endpoint nor declared by the
/// adapter's own manifest (SEC-10).
pub fn check_hosts<'a>(
    hosts: impl IntoIterator<Item = &'a str>,
    declared: &[String],
) -> Result<(), Violation> {
    for host in hosts {
        policy::host_allowed(host, declared).map_err(Violation::Host)?;
    }
    Ok(())
}

/// Credential and host checks over declared effects.
pub fn check_effects(
    effects: &BTreeSet<Capability>,
    manifests: &[Manifest],
    declared_hosts: &[String],
) -> Result<(), Violation> {
    for effect in effects {
        match effect {
            Capability::Read(path) | Capability::Write(path) => {
                check_paths([path.as_str()], manifests)?
            }
            Capability::Network(host) => check_hosts([host.as_str()], declared_hosts)?,
            Capability::CredentialStore => {
                return Err(Violation::Credential("credential store effect".into()));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Credential check over the words of a worker's shell script. Quoted text with spaces is data
/// (file contents), not a path, and is skipped.
pub fn check_script(script: &str, manifests: &[Manifest]) -> Result<(), Violation> {
    for word in shell_words(script) {
        if word.len() < 4096 && !word.contains(char::is_whitespace) {
            check_paths([word.as_str()], manifests)?;
        }
    }
    Ok(())
}

fn shell_words(script: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut single = false;
    let mut double = false;
    let mut quoted = false;
    let flush = |current: &mut String, quoted: &mut bool, words: &mut Vec<String>| {
        if !current.is_empty() || *quoted {
            words.push(std::mem::take(current));
        }
        *quoted = false;
    };
    for c in script.chars() {
        match c {
            '\'' if !double => {
                single = !single;
                quoted = true;
            }
            '"' if !single => {
                double = !double;
                quoted = true;
            }
            c if !single && !double && (c.is_whitespace() || ";&|<>()".contains(c)) => {
                flush(&mut current, &mut quoted, &mut words);
            }
            c => current.push(c),
        }
    }
    flush(&mut current, &mut quoted, &mut words);
    words
}

/// Hand a child its orders and its tainted data on separate channels, journaled (SEC-03).
pub fn open_handoff(
    store: &mut Store,
    project: &str,
    check_id: &str,
    now: u64,
    instructions: &TaggedValue,
    data: &[TaggedValue],
) -> Result<ChildHandoff, Violation> {
    open_child(store, project, check_id, now, instructions, data).map_err(|error| match error {
        knobler_policy::taint::Error::TaintedInstruction => Violation::TaintedInstruction,
        other => Violation::Journal(other.to_string()),
    })
}

/// The secret egress guard over text that leaves for a provider or lands in a log.
pub struct Egress {
    scanner: SecretScanner,
}

impl Default for Egress {
    fn default() -> Self {
        Self::new()
    }
}

impl Egress {
    pub fn new() -> Self {
        Self {
            scanner: SecretScanner::new(),
        }
    }

    /// A secret in outbound text is an Ask, never a silent send.
    pub fn check_turn(&self, turn: &ProviderTurn) -> Result<(), Violation> {
        match self.scanner.check_provider_turn(turn) {
            EgressDecision::Allow => Ok(()),
            EgressDecision::Ask(ask) => Err(Violation::SecretEgress(format!(
                "{} finding(s) in {}",
                ask.findings.len(),
                ask.channel.as_str()
            ))),
        }
    }

    pub fn check_spec(&self, spec: &SessionSpec) -> Result<(), Violation> {
        match self.scanner.check_session_spec(spec) {
            EgressDecision::Allow => Ok(()),
            EgressDecision::Ask(ask) => Err(Violation::SecretEgress(format!(
                "{} finding(s) in {}",
                ask.findings.len(),
                ask.channel.as_str()
            ))),
        }
    }

    /// Log lines are redacted in place.
    pub fn redact_line(&self, line: &str) -> String {
        self.scanner.redact_str(line).text
    }
}

/// Every guard a provider session passes before `start_session`: credential roots, allowlisted
/// destinations, secrets in the spec.
pub fn check_session_spec(
    spec: &SessionSpec,
    manifest: &Manifest,
    egress: &Egress,
) -> Result<(), Violation> {
    let sandbox = &spec.grants.sandbox;
    let manifests = std::slice::from_ref(manifest);
    check_paths(
        sandbox
            .read_roots
            .iter()
            .chain(&sandbox.write_roots)
            .map(String::as_str),
        manifests,
    )?;
    check_hosts(
        sandbox.network_destinations.iter().map(String::as_str),
        &manifest.endpoints,
    )?;
    egress.check_spec(spec)
}

/// Guards for one turn: the prompt is checked for secrets before it leaves.
pub fn check_turn(turn: &ProviderTurn, egress: &Egress) -> Result<(), Violation> {
    egress.check_turn(turn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_words_skip_quoted_content() {
        let words =
            shell_words("printf '%s' 'a .ssh note' > 'src/a.txt' && cat ~/.codex/auth.json");
        assert!(words.contains(&"src/a.txt".to_owned()));
        assert!(words.contains(&"~/.codex/auth.json".to_owned()));
        assert!(check_script("cat ~/.codex/auth.json", &[]).is_err());
        assert!(check_script("printf '%s' 'a .ssh note' > src/a.txt", &[]).is_ok());
    }

    #[test]
    fn hosts_and_paths() {
        assert!(check_hosts(["api.anthropic.com", "127.0.0.1:11434"], &[]).is_ok());
        assert!(check_hosts(["evil.example"], &[]).is_err());
        assert!(check_paths(["/Users/a/.claude/x"], &[]).is_err());
        assert!(check_paths(["src/main.rs"], &[]).is_ok());
    }
}

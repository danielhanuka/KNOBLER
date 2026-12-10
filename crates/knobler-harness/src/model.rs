use std::fmt;
use std::io;

use sha2::{Digest, Sha256};

pub const SCHEMA_VERSION: u32 = 1;
pub(crate) const MAX_FILE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_DIR_ENTRIES: usize = 1024;
pub(crate) const MAX_WALK_DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Scope {
    Global,
    Project,
}

impl Scope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Project => "project",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "global" => Some(Self::Global),
            "project" => Some(Self::Project),
            _ => None,
        }
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Registry entry kinds. The first seven are HAR-01. Policy, decision and
/// failure are the rest of the portable tree in the harness contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Kind {
    Instruction,
    Skill,
    Hook,
    Tool,
    Agent,
    Template,
    Test,
    Policy,
    Decision,
    Failure,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Instruction => "instruction",
            Self::Skill => "skill",
            Self::Hook => "hook",
            Self::Tool => "tool",
            Self::Agent => "agent",
            Self::Template => "template",
            Self::Test => "test",
            Self::Policy => "policy",
            Self::Decision => "decision",
            Self::Failure => "failure",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "instruction" => Some(Self::Instruction),
            "skill" => Some(Self::Skill),
            "hook" => Some(Self::Hook),
            "tool" => Some(Self::Tool),
            "agent" => Some(Self::Agent),
            "template" => Some(Self::Template),
            "test" => Some(Self::Test),
            "policy" => Some(Self::Policy),
            "decision" => Some(Self::Decision),
            "failure" => Some(Self::Failure),
            _ => None,
        }
    }

    pub(crate) fn gated(self) -> bool {
        matches!(self, Self::Skill | Self::Hook)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    id.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub(crate) fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

pub(crate) fn valid_event(event: &str) -> bool {
    event == "*" || valid_id(event)
}

pub(crate) fn valid_label(text: &str) -> bool {
    !text.is_empty() && text.len() <= 256 && text.chars().all(|c| c.is_ascii_graphic())
}

pub(crate) fn is_hex64(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoadError {
    pub scope: Scope,
    pub path: String,
    pub reason: String,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Store(knobler_store::Error),
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Store(error) => write!(f, "{error}"),
            Self::Invalid(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<knobler_store::Error> for Error {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_of_abc() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn ids_reject_uppercase_and_traversal() {
        assert!(valid_id("audit"));
        assert!(valid_id("0001"));
        assert!(!valid_id("../etc"));
        assert!(!valid_id("Audit"));
        assert!(!valid_id(""));
        assert!(!valid_id("-x"));
    }
}

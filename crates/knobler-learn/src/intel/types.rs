//! Shared errors, digests and token rules for technology intelligence.
//!
//! User-facing sentences are Hebrew and say what happened, what was preserved
//! and what to do next (`docs/HEBREW_UX.md` rule 10). Stored tokens and
//! evidence JSON never carry bidirectional controls.

use std::fmt;
use std::io;

use sha2::{Digest, Sha256};

/// Largest representation accepted from one conditional fetch.
pub const MAX_BODY: usize = 8 * 1024 * 1024;

/// Errors from a technology-intelligence cycle.
#[derive(Debug)]
pub enum IntelError {
    Io(io::Error),
    /// Stable machine code. Hebrew text does not include the raw detail.
    Validation(&'static str),
    Transport {
        code: &'static str,
        detail: String,
    },
    Worktree {
        detail: String,
    },
    State {
        detail: String,
    },
}

impl IntelError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::Validation(code) => code,
            Self::Transport { code, .. } => code,
            Self::Worktree { .. } => "worktree",
            Self::State { .. } => "state",
        }
    }

    /// Hebrew-first message: what happened, what was preserved, what is next.
    pub fn hebrew(&self) -> String {
        match self {
            Self::Io(_) => "קריאת מצב המודיעין נכשלה. הקבצים הקודמים נשמרו. יש לבדוק את הרשאות התיקייה ולנסות שוב.".into(),
            Self::Validation("replay-required") => "אי אפשר לאמץ את גרסת הכלי. הגרסה הפעילה נשמרה. יש להשלים קודם הרצה חוזרת תואמת של ההפעלות המוקלטות.".into(),
            Self::Validation("no-candidate") => "אין גרסה מועמדת לאימוץ. הגרסה הפעילה נשמרה. יש להמתין לשינוי שעובר הרצה חוזרת.".into(),
            Self::Validation("catalog-exists") => "לקטלוג הזה כבר יש מצב. הקבצים הקודמים נשמרו. יש לפתוח את התיקייה הקיימת במקום ליצור אותה מחדש.".into(),
            Self::Validation("catalog") | Self::Validation("pin") | Self::Validation("state") | Self::Validation("path") => {
                "הקלט של המודיעין אינו תקין. המצב הקודם נשמר. יש לתקן את הקלט ולנסות שוב.".into()
            }
            Self::Validation(_) => "הקלט של המודיעין אינו תקין. המצב הקודם נשמר. יש לתקן את הקלט ולנסות שוב.".into(),
            Self::Transport { .. } => "הבדיקה המותנית של המקור נכשלה. הצילום הקודם נשמר. יש לבדוק את הכתובת ולנסות שוב.".into(),
            Self::Worktree { .. } => "יצירת עץ העבודה המבודד נכשלה. המקור המוצמד לא שונה. יש לבדוק ש-git זמין ולנסות שוב.".into(),
            Self::State { .. } => "שמירת מצב המודיעין נכשלה. ההחלטה הקודמת נשמרה. יש לפנות מקום בדיסק ולנסות שוב.".into(),
        }
    }
}

impl fmt::Display for IntelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hebrew())
    }
}

impl std::error::Error for IntelError {}

impl From<io::Error> for IntelError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

pub fn change_id(pin_id: &str, previous_digest: &str, next_digest: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"knobler-intel-change-v1\0");
    hasher.update(pin_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(previous_digest.as_bytes());
    hasher.update(b"\0");
    hasher.update(next_digest.as_bytes());
    hex(&hasher.finalize())[..16].to_string()
}

/// Component of a decision token. Colons and controls cannot split the token.
pub fn token_component(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars().take(80) {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '+' | '-') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() { "_".into() } else { out }
}

pub fn is_safe_id(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() || value.len() > 80 {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

pub fn percent_encode(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0xf) as usize] as char);
            }
        }
    }
    out
}

pub fn percent_decode(value: &str) -> Result<String, IntelError> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(IntelError::Validation("state"));
            }
            let high = hex_val(bytes[index + 1])?;
            let low = hex_val(bytes[index + 2])?;
            out.push((high << 4) | low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).map_err(|_| IntelError::Validation("state"))
}

fn hex_val(byte: u8) -> Result<u8, IntelError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(IntelError::Validation("state")),
    }
}

/// Where a watched document comes from.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SourceKind {
    Upstream,
    License,
    Terms,
    Nvd,
    Ghsa,
    Registry,
    Arxiv,
    ProviderCli,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Upstream => "upstream",
            Self::License => "license",
            Self::Terms => "terms",
            Self::Nvd => "nvd",
            Self::Ghsa => "ghsa",
            Self::Registry => "registry",
            Self::Arxiv => "arxiv",
            Self::ProviderCli => "cli",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "upstream" => Self::Upstream,
            "license" => Self::License,
            "terms" => Self::Terms,
            "nvd" => Self::Nvd,
            "ghsa" => Self::Ghsa,
            "registry" => Self::Registry,
            "arxiv" => Self::Arxiv,
            "cli" => Self::ProviderCli,
            _ => return None,
        })
    }
}

/// Deterministic class assigned before any summary.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum FindingClass {
    License,
    Security,
    Protocol,
    Cli,
    Terms,
    Registry,
    Pin,
    Other,
}

impl FindingClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::License => "license",
            Self::Security => "security",
            Self::Protocol => "protocol",
            Self::Cli => "cli",
            Self::Terms => "terms",
            Self::Registry => "registry",
            Self::Pin => "pin",
            Self::Other => "other",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "license" => Self::License,
            "security" => Self::Security,
            "protocol" => Self::Protocol,
            "cli" => Self::Cli,
            "terms" => Self::Terms,
            "registry" => Self::Registry,
            "pin" => Self::Pin,
            "other" => Self::Other,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    pub class: FindingClass,
    pub code: String,
    pub detail: String,
}

/// Result of replaying recorded adapter sessions against a candidate CLI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReplayVerdict {
    NotRequired,
    Passed {
        version: String,
    },
    Failed {
        version: String,
        session: String,
        reason: String,
    },
}

impl ReplayVerdict {
    pub fn code(&self) -> String {
        match self {
            Self::NotRequired => "-".into(),
            Self::Passed { .. } => "pass".into(),
            Self::Failed { reason, .. } => format!("fail:{reason}"),
        }
    }
}

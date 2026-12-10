//! Scoped origin grants. The ledger is the source of truth; callers reload
//! it before every step so a revoke is visible after reconnect.

use crate::disk;
use crate::text;
use crate::workflow::{Source, Step};
use crate::{Error, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const HEADER: &str = "knobler-browser-grants 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Click,
    Navigate,
    Read,
    Submit,
    Type,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Click => "click",
            Action::Navigate => "navigate",
            Action::Read => "read",
            Action::Submit => "submit",
            Action::Type => "type",
        }
    }

    fn parse(s: &str) -> Option<Action> {
        Some(match s {
            "click" => Action::Click,
            "navigate" => Action::Navigate,
            "read" => Action::Read,
            "submit" => Action::Submit,
            "type" => Action::Type,
            _ => return None,
        })
    }
}

/// `Allow`, or `Ask` / `Deny` with a stable code and a Hebrew owner message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask { code: &'static str, message: String },
    Deny { code: &'static str, message: String },
}

impl Decision {
    pub fn code(&self) -> &'static str {
        match self {
            Decision::Allow => "ok",
            Decision::Ask { code, .. } | Decision::Deny { code, .. } => code,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Decision::Allow => text::allow(),
            Decision::Ask { message, .. } | Decision::Deny { message, .. } => message.clone(),
        }
    }

    pub fn is_allow(&self) -> bool {
        matches!(self, Decision::Allow)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

impl Url {
    pub fn display(&self) -> String {
        match self.port {
            Some(port) => format!("{}://{}:{}{}", self.scheme, self.host, port, self.path),
            None => format!("{}://{}{}", self.scheme, self.host, self.path),
        }
    }
}

/// Parse a broker URL. Userinfo, backslashes and `..` are rejected.
pub fn parse_url(raw: &str) -> Option<Url> {
    let raw = raw.trim();
    let (scheme, rest) = raw.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+')
    {
        return None;
    }
    if rest.contains('@') || rest.contains('\\') || rest.contains('\0') {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || path.split('/').any(|seg| seg == "..") {
        return None;
    }
    let (host, port) = if let Some((host, port)) = authority.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return None;
        }
        (host, Some(port.parse::<u16>().ok()?))
    } else {
        (authority, None)
    };
    if host.is_empty()
        || host.contains('/')
        || host == "."
        || host == ".."
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return None;
    }
    let path = if path.is_empty() { "/" } else { path };
    let port = normalize_port(&scheme, port);
    Some(Url {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
        path: path.to_string(),
    })
}

fn normalize_port(scheme: &str, port: Option<u16>) -> Option<u16> {
    match (scheme, port) {
        ("https", Some(443)) | ("http", Some(80)) => None,
        _ => port,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub id: String,
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub prefix: String,
    pub actions: BTreeSet<Action>,
    pub revoked: bool,
}

impl Grant {
    pub fn parse(id: &str, origin: &str, actions: &[Action]) -> Result<Grant> {
        if !valid_id(id) {
            return Err(Error::Protocol(format!("invalid grant id {id}")));
        }
        let url = parse_url(origin)
            .ok_or_else(|| Error::Protocol(format!("invalid grant origin {origin}")))?;
        if actions.is_empty() {
            return Err(Error::Protocol("grant needs at least one action".into()));
        }
        Ok(Grant {
            id: id.to_string(),
            scheme: url.scheme,
            host: url.host,
            port: url.port,
            prefix: normalize_prefix(&url.path),
            actions: actions.iter().copied().collect(),
            revoked: false,
        })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn normalize_prefix(path: &str) -> String {
    if path == "/" {
        return "/".to_string();
    }
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

fn prefix_matches(prefix: &str, path: &str) -> bool {
    if prefix == "/" {
        return true;
    }
    path == prefix || path.starts_with(&format!("{prefix}/"))
}

fn origin_matches(grant: &Grant, url: &Url) -> bool {
    grant.scheme == url.scheme
        && grant.host == url.host
        && grant.port == url.port
        && prefix_matches(&grant.prefix, &url.path)
}

/// Decide one step from the ledger snapshot. `stopped` wins over Ask.
pub fn decide(grants: &[Grant], stopped: bool, step: &Step, current: Option<&str>) -> Decision {
    if stopped {
        return Decision::Deny {
            code: "stopped",
            message: text::stopped_inflight(),
        };
    }
    match step {
        Step::Hold | Step::WaitFile { .. } => Decision::Allow,
        Step::ExportCookies => Decision::Ask {
            code: "ask_sensitive",
            message: text::ask_export(),
        },
        Step::NavigateFrom { element } => Decision::Ask {
            code: "ask_tainted",
            message: text::ask_tainted(element),
        },
        Step::Navigate { url, source } => match source {
            Source::FromPage => Decision::Ask {
                code: "ask_tainted",
                message: text::ask_tainted(url),
            },
            Source::Trusted => decide_origin(grants, Action::Navigate, url),
        },
        Step::Click { .. } => decide_current(grants, Action::Click, current),
        Step::Read { .. } => decide_current(grants, Action::Read, current),
        Step::Type { .. } => decide_current(grants, Action::Type, current),
        Step::Submit => Decision::Ask {
            code: "ask_sensitive",
            message: text::ask_submit(),
        },
    }
}

fn decide_current(grants: &[Grant], action: Action, current: Option<&str>) -> Decision {
    match current {
        Some(url) => decide_origin(grants, action, url),
        None => Decision::Deny {
            code: "no_page",
            message: text::no_page(),
        },
    }
}

fn decide_origin(grants: &[Grant], action: Action, url_text: &str) -> Decision {
    let Some(url) = parse_url(url_text) else {
        return Decision::Deny {
            code: "invalid_url",
            message: text::invalid_url(url_text),
        };
    };
    let matched: Vec<&Grant> = grants.iter().filter(|g| origin_matches(g, &url)).collect();
    if matched
        .iter()
        .any(|g| !g.revoked && g.actions.contains(&action))
    {
        return Decision::Allow;
    }
    if matched.iter().any(|g| !g.revoked) {
        return Decision::Deny {
            code: "action_not_granted",
            message: text::action_not_granted(action.as_str(), &url.display()),
        };
    }
    if matched.iter().any(|g| g.revoked) {
        return Decision::Deny {
            code: "grant_revoked",
            message: text::grant_revoked(&url.display()),
        };
    }
    Decision::Deny {
        code: "origin_not_granted",
        message: text::origin_not_granted(&url.display()),
    }
}

#[derive(Clone, Debug)]
pub struct Ledger {
    path: PathBuf,
    grants: Vec<Grant>,
}

impl Ledger {
    pub fn create(path: &Path) -> Result<Ledger> {
        disk::write_atomic(path, format!("{HEADER}\n").as_bytes())?;
        Ok(Ledger {
            path: path.to_path_buf(),
            grants: Vec::new(),
        })
    }

    pub fn load(path: &Path) -> Result<Ledger> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        if header != HEADER {
            return Err(Error::Profile(format!(
                "grant ledger header rejected: {header}"
            )));
        }
        let mut grants = Vec::new();
        for (n, line) in lines.enumerate() {
            if line.is_empty() {
                continue;
            }
            grants.push(
                parse_line(line)
                    .map_err(|e| Error::Profile(format!("grant ledger line {}: {e}", n + 2)))?,
            );
        }
        Ok(Ledger {
            path: path.to_path_buf(),
            grants,
        })
    }

    pub fn grants(&self) -> &[Grant] {
        &self.grants
    }

    pub fn insert(&mut self, grant: Grant) -> Result<()> {
        if self.grants.iter().any(|g| g.id == grant.id) {
            return Err(Error::Protocol(format!(
                "grant {} already exists",
                grant.id
            )));
        }
        self.grants.push(grant);
        self.store()
    }

    /// Mark the grant revoked and fsync the ledger before returning.
    pub fn revoke(&mut self, id: &str) -> Result<()> {
        let grant = self
            .grants
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| Error::Protocol(format!("unknown grant {id}")))?;
        grant.revoked = true;
        self.store()
    }

    fn store(&self) -> Result<()> {
        let mut out = String::from(HEADER);
        out.push('\n');
        for grant in &self.grants {
            let port = grant
                .port
                .map(|p| p.to_string())
                .unwrap_or_else(|| "*".to_string());
            let actions = grant
                .actions
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let state = if grant.revoked { "revoked" } else { "active" };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                grant.id, grant.scheme, grant.host, port, grant.prefix, actions, state
            ));
        }
        disk::write_atomic(&self.path, out.as_bytes())?;
        Ok(())
    }
}

fn parse_line(line: &str) -> std::result::Result<Grant, String> {
    let parts: Vec<&str> = line.split('\t').collect();
    if parts.len() != 7 {
        return Err(format!("want 7 fields, got {}", parts.len()));
    }
    let (id, scheme, host, port, prefix, actions, state) = (
        parts[0], parts[1], parts[2], parts[3], parts[4], parts[5], parts[6],
    );
    if !valid_id(id) {
        return Err(format!("bad id {id}"));
    }
    let port = if port == "*" {
        None
    } else {
        Some(
            port.parse::<u16>()
                .map_err(|_| format!("bad port {port}"))?,
        )
    };
    let mut set = BTreeSet::new();
    if actions.is_empty() {
        return Err("no actions".into());
    }
    for action in actions.split(',') {
        set.insert(Action::parse(action).ok_or_else(|| format!("bad action {action}"))?);
    }
    let revoked = match state {
        "active" => false,
        "revoked" => true,
        other => return Err(format!("bad state {other}")),
    };
    if prefix.is_empty() || prefix.split('/').any(|seg| seg == "..") {
        return Err(format!("bad prefix {prefix}"));
    }
    Ok(Grant {
        id: id.to_string(),
        scheme: scheme.to_string(),
        host: host.to_string(),
        port,
        prefix: prefix.to_string(),
        actions: set,
        revoked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::Source;

    fn site(actions: &[Action]) -> Grant {
        Grant::parse("g1", "fixture://site/", actions).unwrap()
    }

    #[test]
    fn trusted_navigate_allows_and_other_origin_denies() {
        let grants = vec![site(&[Action::Navigate, Action::Read, Action::Click])];
        let step = Step::Navigate {
            url: "fixture://site/index.html".into(),
            source: Source::Trusted,
        };
        assert!(decide(&grants, false, &step, None).is_allow());
        let other = Step::Navigate {
            url: "fixture://other/index.html".into(),
            source: Source::Trusted,
        };
        assert_eq!(
            decide(&grants, false, &other, None).code(),
            "origin_not_granted"
        );
    }

    #[test]
    fn revoked_beats_a_stale_allow_and_stop_beats_ask() {
        let mut grant = site(&[Action::Navigate]);
        grant.revoked = true;
        let step = Step::Navigate {
            url: "fixture://site/index.html".into(),
            source: Source::Trusted,
        };
        assert_eq!(decide(&[grant], false, &step, None).code(), "grant_revoked");
        let ask = Step::ExportCookies;
        assert_eq!(decide(&[], true, &ask, None).code(), "stopped");
        assert_eq!(decide(&[], false, &ask, None).code(), "ask_sensitive");
    }

    #[test]
    fn tainted_navigation_asks_even_when_the_origin_is_granted() {
        let grants = vec![site(&[Action::Navigate])];
        let step = Step::NavigateFrom {
            element: "secret".into(),
        };
        assert_eq!(decide(&grants, false, &step, None).code(), "ask_tainted");
    }

    #[test]
    fn default_https_port_matches_and_other_port_does_not() {
        let grant = Grant::parse("g", "https://example.com/", &[Action::Navigate]).unwrap();
        let plain = Step::Navigate {
            url: "https://example.com/a".into(),
            source: Source::Trusted,
        };
        let explicit = Step::Navigate {
            url: "https://example.com:443/a".into(),
            source: Source::Trusted,
        };
        let other = Step::Navigate {
            url: "https://example.com:8443/a".into(),
            source: Source::Trusted,
        };
        assert!(decide(std::slice::from_ref(&grant), false, &plain, None).is_allow());
        assert!(decide(std::slice::from_ref(&grant), false, &explicit, None).is_allow());
        assert_eq!(
            decide(std::slice::from_ref(&grant), false, &other, None).code(),
            "origin_not_granted"
        );
    }

    #[test]
    fn rejects_userinfo_and_dotdot() {
        assert!(parse_url("https://user:pass@example.com/").is_none());
        assert!(parse_url("fixture://site/../../etc/passwd").is_none());
        assert!(parse_url("file:///etc/passwd").is_none());
    }
}

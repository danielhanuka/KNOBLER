//! Zero-cost dispatch rules (SEC-07), eligibility (ORC-02), outbound allowlist (SEC-10) and the
//! credential-path guard (SEC-05). All of it is code at the adapter boundary.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};

use knobler_proto::{BillingPath, ErrorKind, ProviderCapabilities, QuotaStatus};

use crate::manifest::Manifest;

/// Official inference hosts. Anything else is refused, which excludes every third-party router.
pub const OFFICIAL_HOSTS: &[&str] = &[
    "api.anthropic.com",
    "claude.ai",
    "api.openai.com",
    "chatgpt.com",
    "auth.openai.com",
    "generativelanguage.googleapis.com",
    "cloudcode-pa.googleapis.com",
    "api.x.ai",
    "api2.cursor.sh",
    "opencode.ai",
];

/// Contiguous lowercased path-component sequences for credential directories/files named in
/// `tasks/executors.json` and SSH stores. Matched on component boundaries so unrelated paths like
/// `proj/config.toml` or `proj/keychain_guide.md` are never over-blocked.
const CREDENTIAL_PATH_SEGMENTS: &[&[&str]] = &[
    &[".claude"],
    &[".codex"],
    &[".gemini"],
    &[".grok"],
    &[".cursor"],
    &[".config", "cursor"],
    &[".config", "opencode"],
    &[".config", "git", "credentials"],
    &[".local", "share", "opencode", "auth.json"],
    &["library", "keychains"],
    &["library", "application support", "antigravity"],
    &[".ssh"],
    &[".aws"],
    &[".docker", "config.json"],
    &[".gnupg"],
    &[".kube"],
];

/// Standalone credential and SSH private-key filenames refused anywhere on disk.
const CREDENTIAL_FILENAMES: &[&str] = &[
    ".claude.json",
    "auth.json",
    ".credentials.json",
    "oauth_creds.json",
    "google_accounts.json",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".git-credentials",
    "id_rsa",
    "id_ed25519",
    "id_ecdsa",
    "id_dsa",
    "id_ed25519_sk",
    "id_ecdsa_sk",
    "id_xmss",
];

/// Zero-budget dispatch gate: only `included` billing with recorded evidence dispatches.
pub fn dispatch_gate(manifest: &Manifest) -> Result<(), ErrorKind> {
    let b = &manifest.billing;
    match b.path {
        BillingPath::Included if !b.evidence.is_empty() && !b.evidence_at.is_empty() => Ok(()),
        _ => Err(ErrorKind::BudgetBlocked),
    }
}

/// A model outside the manifest's billing evidence (a cloud tag on a local runtime) is paid or
/// unknown billing, so it blocks dispatch like any other.
pub fn model_gate(manifest: &Manifest, model: Option<&str>) -> Result<(), ErrorKind> {
    let Some(model) = model else { return Ok(()) };
    let lower = model.to_ascii_lowercase();
    let denied = manifest
        .model_deny_suffixes
        .iter()
        .any(|s| lower.ends_with(&s.to_ascii_lowercase()));
    let unlisted =
        !manifest.model_allow.is_empty() && !manifest.model_allow.iter().any(|a| a == model);
    if denied || unlisted {
        return Err(ErrorKind::BudgetBlocked);
    }
    Ok(())
}

pub fn gate_capabilities(caps: &ProviderCapabilities) -> Result<(), ErrorKind> {
    match caps.billing {
        BillingPath::Included => Ok(()),
        _ => Err(ErrorKind::BudgetBlocked),
    }
}

/// ORC-02: only adapters that pass the gate are offered to the owner.
pub fn eligible(manifests: &[Manifest]) -> Vec<&Manifest> {
    manifests
        .iter()
        .filter(|m| dispatch_gate(m).is_ok())
        .collect()
}

/// The executor string recorded for a session: exactly what the owner selected.
pub fn executor_label(manifest: &Manifest, model: Option<&str>) -> String {
    format!("{}:{}", manifest.id, model.unwrap_or("default"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuotaDecision {
    /// The step pauses until the window resets. Nothing is retried.
    Pause {
        window: Option<String>,
        reset_at: Option<String>,
    },
    /// Another eligible adapter the owner allowed, with quota left.
    Fallback(String),
}

/// Quota exhaustion never retries and never falls back to anything paid.
pub fn on_quota(
    exhausted: &Manifest,
    status: &QuotaStatus,
    candidates: &[(&Manifest, bool)],
) -> QuotaDecision {
    for (m, allowed) in candidates {
        if *allowed && m.id != exhausted.id && dispatch_gate(m).is_ok() {
            return QuotaDecision::Fallback(m.id.clone());
        }
    }
    QuotaDecision::Pause {
        window: status.window.clone(),
        reset_at: status.reset_at.clone(),
    }
}

fn validate_port(port: &str, raw: &str) -> Result<(), String> {
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid host port: {raw}"));
    }
    match port.parse::<u16>() {
        Ok(p) if p > 0 => Ok(()),
        _ => Err(format!("invalid host port: {raw}")),
    }
}

/// Strictly parse an endpoint or URL string into a canonical lowercased host (without port).
/// Rejects userinfo (`@`), embedded `://`, query/fragment tricks on schemeless hosts,
/// non-IPv6 bracketed hosts, malformed ports, control/whitespace chars, and invalid DNS labels.
fn parse_host(raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(format!("invalid host: {raw}"));
    }

    let (has_scheme, authority) = if let Some((scheme, rest)) = raw.split_once("://") {
        if rest.contains("://") {
            return Err(format!("invalid host with embedded scheme: {raw}"));
        }
        match scheme.to_ascii_lowercase().as_str() {
            "http" | "https" | "ws" | "wss" => {}
            _ => return Err(format!("unsupported endpoint scheme: {raw}")),
        }
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        (true, &rest[..end])
    } else {
        if raw.contains('/') || raw.contains('?') || raw.contains('#') {
            return Err(format!("invalid schemeless host: {raw}"));
        }
        (false, raw)
    };

    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return Err(format!("invalid host authority: {raw}"));
    }

    if let Some(rest) = authority.strip_prefix('[') {
        let Some((inner, after)) = rest.split_once(']') else {
            return Err(format!("unclosed IPv6 bracket: {raw}"));
        };
        if inner.contains('[') || inner.contains(']') || after.contains('[') || after.contains(']')
        {
            return Err(format!("invalid IPv6 brackets: {raw}"));
        }
        let ip: Ipv6Addr = inner
            .parse()
            .map_err(|_| format!("invalid bracketed IPv6 host: {raw}"))?;
        if !after.is_empty() {
            let Some(port) = after.strip_prefix(':') else {
                return Err(format!("invalid trailing authority after IPv6 host: {raw}"));
            };
            validate_port(port, raw)?;
        }
        return Ok(ip.to_string());
    }

    if authority.contains('[') || authority.contains(']') {
        return Err(format!("unexpected IPv6 bracket in host: {raw}"));
    }

    if !has_scheme && let Ok(ip) = authority.parse::<Ipv6Addr>() {
        return Ok(ip.to_string());
    }

    let host = match authority.split_once(':') {
        Some((h, port)) => {
            if port.contains(':') {
                return Err(format!("invalid host port separator: {raw}"));
            }
            validate_port(port, raw)?;
            h
        }
        None => authority,
    };

    if host.is_empty() || host.len() > 253 {
        return Err(format!("invalid host length: {raw}"));
    }

    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Ok(ip.to_string());
    }

    for label in host.split('.') {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(format!("invalid host label: {raw}"));
        }
    }

    Ok(host.to_ascii_lowercase())
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub fn is_loopback(host: &str) -> bool {
    parse_host(host).is_ok_and(|h| is_loopback_host(&h))
}

/// `extra` is the manifest's own endpoint list, itself checked against the official list.
pub fn host_allowed(host: &str, extra: &[String]) -> Result<(), String> {
    let h = parse_host(host)?;
    if is_loopback_host(&h)
        || OFFICIAL_HOSTS
            .iter()
            .any(|o| h == *o || h.ends_with(&format!(".{o}")))
    {
        return Ok(());
    }
    if extra
        .iter()
        .filter_map(|e| parse_host(e).ok())
        .any(|e| e == h)
    {
        return Ok(());
    }
    Err(format!("host not allowlisted: {h}"))
}

/// Audit an outbound connection list (SEC-10). Returns offending hosts.
pub fn audit_outbound(hosts: &[String], manifest: &Manifest) -> Vec<String> {
    let declared: Vec<String> = manifest
        .endpoints
        .iter()
        .filter_map(|e| parse_host(e).ok())
        .collect();
    hosts
        .iter()
        .filter(|raw| match parse_host(raw) {
            Ok(h) => {
                host_allowed(raw, &[]).is_err()
                    || (!is_loopback_host(&h) && !declared.iter().any(|e| e == &h))
            }
            Err(_) => true,
        })
        .cloned()
        .collect()
}

enum PathSeg {
    Prefix(OsString),
    Root,
    Parent,
    Normal(OsString),
}

fn push_front_components(queue: &mut VecDeque<PathSeg>, path: &Path) {
    let mut segs = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => segs.push(PathSeg::Prefix(p.as_os_str().to_os_string())),
            Component::RootDir => segs.push(PathSeg::Root),
            Component::CurDir => {}
            Component::ParentDir => segs.push(PathSeg::Parent),
            Component::Normal(n) => segs.push(PathSeg::Normal(n.to_os_string())),
        }
    }
    for seg in segs.into_iter().rev() {
        queue.push_front(seg);
    }
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut has_root = false;
    let mut normal_depth = 0usize;
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => {
                out.push(Component::RootDir.as_os_str());
                has_root = true;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if normal_depth > 0 {
                    out.pop();
                    normal_depth -= 1;
                } else if !has_root {
                    out.push(Component::ParentDir.as_os_str());
                }
            }
            Component::Normal(n) => {
                out.push(n);
                normal_depth += 1;
            }
        }
    }
    out
}

fn resolve_symlinks(path: &Path) -> Result<PathBuf, String> {
    const MAX_SYMLINK_HOPS: usize = 40;
    let mut queue = VecDeque::new();
    push_front_components(&mut queue, path);
    let mut cur = PathBuf::new();
    let mut has_root = false;
    let mut normal_depth = 0usize;
    let mut hops = 0usize;

    while let Some(seg) = queue.pop_front() {
        match seg {
            PathSeg::Prefix(p) => cur.push(p),
            PathSeg::Root => {
                cur.push(Component::RootDir.as_os_str());
                has_root = true;
            }
            PathSeg::Parent => {
                if normal_depth > 0 {
                    cur.pop();
                    normal_depth -= 1;
                } else if !has_root {
                    cur.push(Component::ParentDir.as_os_str());
                }
            }
            PathSeg::Normal(n) => {
                cur.push(&n);
                normal_depth += 1;
                if let Ok(meta) = std::fs::symlink_metadata(&cur)
                    && meta.file_type().is_symlink()
                {
                    hops += 1;
                    if hops > MAX_SYMLINK_HOPS {
                        return Err(format!(
                            "refusing path with symlink loop: {}",
                            path.display()
                        ));
                    }
                    let target = std::fs::read_link(&cur).map_err(|e| {
                        format!("refusing unreadable symlink {}: {e}", path.display())
                    })?;
                    if target.is_absolute() {
                        cur.clear();
                        has_root = false;
                        normal_depth = 0;
                    } else {
                        cur.pop();
                        normal_depth -= 1;
                    }
                    push_front_components(&mut queue, &target);
                }
            }
        }
    }
    Ok(cur)
}

fn candidate_paths(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![normalize_lexical(path), resolve_symlinks(path)?];
    if let Ok(canon) = std::fs::canonicalize(path)
        && !out.contains(&canon)
    {
        out.push(canon);
    }
    Ok(out)
}

fn lowercase_components(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect()
}

fn has_component_subsequence(haystack: &[String], needle: &[&str]) -> bool {
    !needle.is_empty()
        && haystack.len() >= needle.len()
        && haystack
            .windows(needle.len())
            .any(|w| w.iter().zip(needle.iter()).all(|(a, b)| a == b))
}

fn matches_credential_components(comps: &[String]) -> bool {
    CREDENTIAL_PATH_SEGMENTS
        .iter()
        .any(|seg| has_component_subsequence(comps, seg))
        || comps.iter().any(|c| {
            CREDENTIAL_FILENAMES.contains(&c.as_str())
                || c.starts_with(".claude.json.")
                || c.ends_with(".keychain")
                || c.ends_with(".keychain-db")
        })
}

#[cfg(unix)]
fn file_identity(path: &Path) -> Option<(u64, u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some((meta.dev(), meta.ino(), meta.nlink()))
}

#[cfg(unix)]
fn hardlink_matches_home_credential(
    target_dev: u64,
    target_ino: u64,
    home: &Path,
    extra_roots: &[PathBuf],
) -> bool {
    let mut roots: Vec<PathBuf> = CREDENTIAL_PATH_SEGMENTS
        .iter()
        .map(|segs| {
            let mut p = home.to_path_buf();
            for s in *segs {
                p.push(s);
            }
            p
        })
        .collect();
    for name in CREDENTIAL_FILENAMES {
        roots.push(home.join(name));
    }
    roots.extend(extra_roots.iter().cloned());

    // Roots are followed through one symlink (a credential store kept elsewhere
    // and linked into $HOME); entries below them are not. The walk is bounded,
    // and running out of budget fails closed: an unproven file is refused.
    const BUDGET: usize = 2048;
    let mut stack: Vec<(PathBuf, bool)> = roots.into_iter().map(|p| (p, true)).collect();
    let mut visited = 0usize;
    while let Some((entry, is_root)) = stack.pop() {
        if visited >= BUDGET {
            return true;
        }
        let meta = if is_root {
            std::fs::metadata(&entry)
        } else {
            std::fs::symlink_metadata(&entry)
        };
        let Ok(meta) = meta else {
            continue;
        };
        visited += 1;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            use std::os::unix::fs::MetadataExt;
            if meta.dev() == target_dev && meta.ino() == target_ino {
                return true;
            }
        } else if meta.is_dir()
            && let Ok(rd) = std::fs::read_dir(&entry)
        {
            for item in rd.flatten() {
                if visited + stack.len() > BUDGET {
                    return true;
                }
                stack.push((item.path(), false));
            }
        }
    }
    false
}

fn check_hardlink_against_credentials(path: &Path, extra_roots: &[PathBuf]) -> Result<(), String> {
    #[cfg(unix)]
    {
        if let Some((dev, ino, nlink)) = file_identity(path)
            && nlink > 1
            && let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
            && hardlink_matches_home_credential(dev, ino, &home, extra_roots)
        {
            return Err(format!(
                "refusing hardlink to credential path: {}",
                path.display()
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = (path, extra_roots);
    Ok(())
}

/// Checks `path` against known credential paths and hardlinks to credentials under `home`.
pub fn deny_credential_path_in_home(path: &Path, home: Option<&Path>) -> Result<(), String> {
    for candidate in candidate_paths(path)? {
        let comps = lowercase_components(&candidate);
        if matches_credential_components(&comps) {
            return Err(format!("refusing credential path: {}", path.display()));
        }
    }
    #[cfg(unix)]
    {
        if let Some((dev, ino, nlink)) = file_identity(path)
            && nlink > 1
            && let Some(home) = home
            && hardlink_matches_home_credential(dev, ino, home, &[])
        {
            return Err(format!(
                "refusing hardlink to credential path: {}",
                path.display()
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = home;
    Ok(())
}

pub fn deny_credential_path(path: &Path) -> Result<(), String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    deny_credential_path_in_home(path, home.as_deref())
}

pub fn deny_declared_credential(path: &Path, manifests: &[Manifest]) -> Result<(), String> {
    deny_credential_path(path)?;
    let candidate_comps: Vec<Vec<String>> = candidate_paths(path)?
        .iter()
        .map(|p| lowercase_components(p))
        .collect();
    for m in manifests {
        for c in &m.credential_paths {
            let mut needle = lowercase_components(&normalize_lexical(Path::new(c)));
            if needle.first().is_some_and(|s| s == "~") {
                needle.remove(0);
            }
            if needle.is_empty() {
                continue;
            }
            let refs: Vec<&str> = needle.iter().map(String::as_str).collect();
            if candidate_comps
                .iter()
                .any(|comps| has_component_subsequence(comps, &refs))
            {
                return Err(format!(
                    "refusing credential path of {}: {}",
                    m.id,
                    path.display()
                ));
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let extra: Vec<PathBuf> = manifests
            .iter()
            .flat_map(|m| m.credential_paths.iter())
            .map(|c| {
                if let Some(rest) = c.strip_prefix("~/") {
                    home.join(rest)
                } else {
                    PathBuf::from(c)
                }
            })
            .collect();
        check_hardlink_against_credentials(path, &extra)?;
    }
    Ok(())
}

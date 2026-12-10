//! Deterministic filters. They run before any summary and do not call a model.
//!
//! License expressions use the same allowlist as `scripts/license_check.py`.
//! A provider CLI version change is not a usable decision until replay says so.

use super::catalog::{Pin, PinCatalog};
use super::document::{Snapshot, has_breaking_marker, license_allowed};
use super::types::{Finding, FindingClass, ReplayVerdict, SourceKind, token_component};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Judgment {
    pub token: String,
    pub findings: Vec<Finding>,
}

pub fn judge(
    pin: &Pin,
    catalog: &PinCatalog,
    previous: &Snapshot,
    current: &Snapshot,
    replay: &ReplayVerdict,
) -> Judgment {
    let mut findings = Vec::new();
    let token = match pin.kind {
        SourceKind::Nvd | SourceKind::Ghsa => advisory_token(pin, catalog, current, &mut findings),
        SourceKind::Terms => terms_token(current, &mut findings),
        SourceKind::Arxiv => {
            if previous.field("id") != current.field("id") && current.field("id").is_some() {
                findings.push(finding(
                    FindingClass::Other,
                    "arxiv",
                    current.field("id").unwrap_or("-"),
                ));
            }
            "note".into()
        }
        SourceKind::ProviderCli => cli_token(pin, previous, current, replay, &mut findings),
        SourceKind::License => license_file_token(previous, current, &mut findings),
        SourceKind::Registry => registry_token(previous, current, &mut findings),
        SourceKind::Upstream => upstream_token(previous, current, &mut findings),
    };
    if findings.is_empty() && previous.digest != current.digest && !current.catalog_marker() {
        findings.push(finding(FindingClass::Other, "content", "payload changed"));
    }
    Judgment { token, findings }
}

/// Token of the catalog itself. The first matching fetch compares against this.
pub fn catalog_token(pin: &Pin, catalog: &PinCatalog) -> String {
    let snapshot = pin.catalog_snapshot();
    judge(
        pin,
        catalog,
        &snapshot,
        &snapshot,
        &ReplayVerdict::NotRequired,
    )
    .token
}

fn advisory_token(
    pin: &Pin,
    catalog: &PinCatalog,
    current: &Snapshot,
    findings: &mut Vec<Finding>,
) -> String {
    let id = current.field("cve").or_else(|| current.field("ghsa"));
    let Some(id) = id else {
        return "clear".into();
    };
    let package = current.field("package").unwrap_or("");
    let matches = catalog.matching_pins(package);
    if matches.is_empty() || package.is_empty() {
        findings.push(finding(FindingClass::Security, "unrelated", id));
        return "clear".into();
    }
    let _ = pin;
    let names = matches
        .iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<_>>()
        .join(",");
    findings.push(finding(
        FindingClass::Security,
        "advisory",
        &format!("{id} {package} {names}"),
    ));
    format!("block:advisory:{}", token_component(id))
}

fn terms_token(current: &Snapshot, findings: &mut Vec<Finding>) -> String {
    let changed = current.field("changed").unwrap_or("none");
    if changed == "none" {
        return "terms:stable".into();
    }
    let code = if matches!(
        changed,
        "billing" | "retention" | "automation" | "distribution"
    ) {
        changed
    } else {
        "other"
    };
    findings.push(finding(FindingClass::Terms, code, changed));
    format!("review:terms:{code}")
}

fn cli_token(
    pin: &Pin,
    previous: &Snapshot,
    current: &Snapshot,
    replay: &ReplayVerdict,
    findings: &mut Vec<Finding>,
) -> String {
    let pinned = previous
        .field("version")
        .or(pin.version.as_deref())
        .unwrap_or("-");
    let version = current.field("version").unwrap_or(pinned);
    if version == pinned {
        return format!("cli:{}", token_component(version));
    }
    findings.push(finding(
        FindingClass::Cli,
        "upgrade",
        &format!("{pinned} -> {version}"),
    ));
    match replay {
        ReplayVerdict::Passed { version: replayed } if replayed == version => {
            format!("propose-cli:{}", token_component(version))
        }
        ReplayVerdict::Failed { reason, .. } => {
            findings.push(finding(FindingClass::Cli, reason, version));
            format!("reject-cli:{}", token_component(version))
        }
        ReplayVerdict::NotRequired | ReplayVerdict::Passed { .. } => {
            findings.push(finding(FindingClass::Cli, "no-sessions", version));
            format!("reject-cli:{}", token_component(version))
        }
    }
}

fn license_file_token(
    previous: &Snapshot,
    current: &Snapshot,
    findings: &mut Vec<Finding>,
) -> String {
    let license = current.field("license").unwrap_or("");
    if license.is_empty() || !license_allowed(license) {
        findings.push(finding(FindingClass::License, "denied", license));
        return format!(
            "block:license:{}",
            token_component(if license.is_empty() {
                "missing"
            } else {
                license
            })
        );
    }
    let previous_license = previous.field("license").unwrap_or("");
    if !previous.catalog_marker()
        && previous_license == license
        && previous.digest != current.digest
        && previous.payload != current.payload
    {
        findings.push(finding(
            FindingClass::License,
            "license-text",
            &current.digest[..12.min(current.digest.len())],
        ));
        return format!(
            "review:license-text:{}",
            &current.digest[..12.min(current.digest.len())]
        );
    }
    if previous_license != license && !previous_license.is_empty() {
        findings.push(finding(
            FindingClass::License,
            "expression",
            &format!("{previous_license} -> {license}"),
        ));
        return format!("review:license:{}", token_component(license));
    }
    format!("license:{}", token_component(license))
}

fn registry_token(previous: &Snapshot, current: &Snapshot, findings: &mut Vec<Finding>) -> String {
    if current.field("yanked") == Some("true") {
        findings.push(finding(
            FindingClass::Registry,
            "yanked",
            current.field("version").unwrap_or("-"),
        ));
        return "block:yanked".into();
    }
    let license = current
        .field("license")
        .or_else(|| previous.field("license"))
        .unwrap_or("");
    if license.is_empty() || !license_allowed(license) {
        findings.push(finding(FindingClass::License, "denied", license));
        return format!(
            "block:license:{}",
            token_component(if license.is_empty() {
                "missing"
            } else {
                license
            })
        );
    }
    let version = current
        .field("version")
        .or_else(|| previous.field("version"))
        .unwrap_or("-");
    let previous_version = previous.field("version").unwrap_or(version);
    if previous_version != version {
        findings.push(finding(
            FindingClass::Registry,
            "version",
            &format!("{previous_version} -> {version}"),
        ));
    }
    let identity = format!(
        "reg:{}:{}",
        token_component(version),
        token_component(license)
    );
    if let Some(token) = sticky_protocol(previous, current, &identity, findings) {
        return token;
    }
    identity
}

fn upstream_token(previous: &Snapshot, current: &Snapshot, findings: &mut Vec<Finding>) -> String {
    let license = current
        .field("license")
        .or_else(|| previous.field("license"))
        .unwrap_or("");
    let previous_license = previous.field("license").unwrap_or("");
    if !license.is_empty() && !license_allowed(license) {
        findings.push(finding(
            FindingClass::License,
            "denied",
            &format!("{previous_license} -> {license}"),
        ));
        return format!("block:license:{}", token_component(license));
    }
    if !previous_license.is_empty() && previous_license != license && !license.is_empty() {
        findings.push(finding(
            FindingClass::License,
            "expression",
            &format!("{previous_license} -> {license}"),
        ));
        return format!("review:license:{}", token_component(license));
    }
    let commit = current
        .field("commit")
        .or_else(|| previous.field("commit"))
        .unwrap_or("-");
    let previous_commit = previous.field("commit").unwrap_or(commit);
    let version = current
        .field("version")
        .or_else(|| previous.field("version"))
        .unwrap_or("-");
    let previous_version = previous.field("version").unwrap_or(version);
    let protocol = current
        .field("protocol")
        .or_else(|| previous.field("protocol"))
        .unwrap_or("-");
    let previous_protocol = previous.field("protocol").unwrap_or(protocol);
    if previous_protocol != protocol {
        findings.push(finding(
            FindingClass::Protocol,
            "field",
            &format!("{previous_protocol} -> {protocol}"),
        ));
    }
    if previous_commit != commit {
        findings.push(finding(
            FindingClass::Pin,
            "commit",
            &format!("{previous_commit} -> {commit}"),
        ));
    }
    if previous_version != version {
        findings.push(finding(
            FindingClass::Pin,
            "version",
            &format!("{previous_version} -> {version}"),
        ));
    }
    let license_token = if license.is_empty() { "-" } else { license };
    let identity = format!(
        "pin:{}:{}:{}:{}",
        token_component(commit),
        token_component(license_token),
        token_component(version),
        token_component(protocol)
    );
    if let Some(token) = sticky_protocol(previous, current, &identity, findings) {
        return token;
    }
    identity
}

/// A breaking marker keeps the same decision token for as long as it stays.
fn sticky_protocol(
    previous: &Snapshot,
    current: &Snapshot,
    identity: &str,
    findings: &mut Vec<Finding>,
) -> Option<String> {
    let current_break = has_breaking_marker(&current.payload);
    let previous_break = has_breaking_marker(&previous.payload);
    if current_break && !previous_break {
        findings.push(finding(
            FindingClass::Protocol,
            "breaking",
            "BREAKING CHANGE",
        ));
    }
    if current_break && !current.catalog_marker() {
        Some(format!("review:protocol:breaking:{identity}"))
    } else {
        None
    }
}

pub fn primary_class(findings: &[Finding]) -> FindingClass {
    findings
        .iter()
        .map(|finding| finding.class)
        .min_by_key(|class| rank(*class))
        .unwrap_or(FindingClass::Other)
}

fn rank(class: FindingClass) -> u8 {
    match class {
        FindingClass::Security => 0,
        FindingClass::License => 1,
        FindingClass::Cli => 2,
        FindingClass::Protocol => 3,
        FindingClass::Terms => 4,
        FindingClass::Registry => 5,
        FindingClass::Pin => 6,
        FindingClass::Other => 7,
    }
}

fn finding(class: FindingClass, code: &str, detail: &str) -> Finding {
    Finding {
        class,
        code: code.into(),
        detail: detail.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intel::document::{feed_document, parse_document};
    use crate::intel::types::SourceKind;

    fn sample_upstream() -> (PinCatalog, Pin) {
        let pin = Pin {
            id: "up-sample".into(),
            kind: SourceKind::Upstream,
            url: "https://example.test/sample".into(),
            decision_id: Some("up-sample".into()),
            license: Some("Apache-2.0".into()),
            commit: Some("aaa".into()),
            version: Some("1.0.0".into()),
            protocol: Some("kcp-v0".into()),
            package: Some("example/sample".into()),
            provider: None,
        };
        let catalog = PinCatalog::new(vec![pin.clone()]).unwrap();
        (catalog, pin)
    }

    #[test]
    fn license_denial_beats_a_commit_move_and_a_clean_pin_stays_put() {
        let (catalog, pin) = sample_upstream();
        let previous = pin.catalog_snapshot();
        let same = parse_document(pin.baseline_document().as_bytes());
        let stable = judge(
            &pin,
            &catalog,
            &previous,
            &same,
            &ReplayVerdict::NotRequired,
        );
        assert_eq!(stable.token, catalog_token(&pin, &catalog));
        let moved = parse_document(
            feed_document(
                &[
                    ("commit", "bbb"),
                    ("license", "GPL-3.0-only"),
                    ("version", "1.0.0"),
                    ("protocol", "kcp-v0"),
                    ("package", "example/sample"),
                    ("source", "upstream"),
                ],
                "changed\n",
            )
            .as_bytes(),
        );
        let blocked = judge(&pin, &catalog, &same, &moved, &ReplayVerdict::NotRequired);
        assert_eq!(blocked.token, "block:license:GPL-3.0-only");
        assert!(
            blocked
                .findings
                .iter()
                .any(|finding| finding.class == FindingClass::License)
        );
    }

    #[test]
    fn cli_upgrade_without_replay_is_rejected() {
        let pin = Pin {
            id: "cli-sample".into(),
            kind: SourceKind::ProviderCli,
            url: "https://example.test/cli".into(),
            decision_id: Some("cli-sample".into()),
            license: None,
            commit: None,
            version: Some("1.0.0".into()),
            protocol: None,
            package: Some("example/sample".into()),
            provider: Some("sample".into()),
        };
        let catalog = PinCatalog::new(vec![pin.clone()]).unwrap();
        let previous = parse_document(pin.baseline_document().as_bytes());
        let next = parse_document(
            feed_document(
                &[
                    ("version", "2.0.0"),
                    ("provider", "sample"),
                    ("source", "cli"),
                ],
                "",
            )
            .as_bytes(),
        );
        let rejected = judge(
            &pin,
            &catalog,
            &previous,
            &next,
            &ReplayVerdict::NotRequired,
        );
        assert_eq!(rejected.token, "reject-cli:2.0.0");
        let passed = judge(
            &pin,
            &catalog,
            &previous,
            &next,
            &ReplayVerdict::Passed {
                version: "2.0.0".into(),
            },
        );
        assert_eq!(passed.token, "propose-cli:2.0.0");
    }
}

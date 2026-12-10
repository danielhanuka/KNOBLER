//! Handoff package for a mid-task provider switch (ORC-04, `docs/CONTRACTS.md`).
//!
//! The package carries the approved plan and its digest, the diff, artifacts, the public
//! transcript, receipts, open questions, and the effective harness manifest digest.

use crate::plan::Plan;
use crate::sha256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptEntry {
    pub provider: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub step: String,
    pub provider: String,
    pub executor: String,
    pub plan_digest: String,
    pub harness_manifest_digest: String,
    pub diff_digest: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffPackage {
    pub approved_plan: Plan,
    pub plan_digest: String,
    pub diff: String,
    pub artifacts: Vec<Artifact>,
    pub transcript: Vec<TranscriptEntry>,
    pub receipts: Vec<Receipt>,
    pub open_questions: Vec<String>,
    pub harness_manifest_digest: String,
}

impl HandoffPackage {
    /// Contract components that are missing or inconsistent.
    /// An empty list means the package is complete per `docs/CONTRACTS.md`.
    pub fn incomplete(&self) -> Vec<&'static str> {
        let mut gaps = vec![];
        if self.approved_plan.validate().is_err() {
            gaps.push("approved plan");
        }
        if self.plan_digest != self.approved_plan.digest() {
            gaps.push("plan digest");
        }
        if !diff_well_formed(&self.diff) {
            gaps.push("diff");
        }
        if !artifacts_match(&self.diff, &self.artifacts) {
            gaps.push("artifacts");
        }
        if !transcript_public(&self.transcript) {
            gaps.push("public transcript");
        }
        if !receipts_bound(self) {
            gaps.push("receipts");
        }
        if self
            .open_questions
            .iter()
            .any(|q| q.trim().is_empty() || q.contains('\0'))
        {
            gaps.push("open questions");
        }
        if !is_hex64(&self.harness_manifest_digest) {
            gaps.push("effective harness manifest digest");
        }
        gaps
    }
}

pub fn is_hex64(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A public transcript line. Credential-shaped text is replaced and does not travel.
pub fn public_line(text: &str) -> String {
    const MARKERS: &[&str] = &[
        "BEGIN PRIVATE KEY",
        "BEGIN OPENSSH",
        "api_key=",
        "sk-",
        "xoxb-",
    ];
    if MARKERS.iter().any(|marker| text.contains(marker)) {
        "[סודי]".to_string()
    } else {
        text.to_string()
    }
}

fn diff_well_formed(diff: &str) -> bool {
    if diff == "diff --knobler/empty\n" {
        return true;
    }
    diff.lines()
        .next()
        .is_some_and(|line| line.starts_with("diff --git "))
        && diff.lines().any(|line| line.starts_with("--- "))
        && diff.lines().any(|line| line.starts_with("+++ "))
}

fn artifacts_match(diff: &str, artifacts: &[Artifact]) -> bool {
    let mut paths: Vec<&str> = diff
        .lines()
        .filter_map(|line| line.strip_prefix("+++ b/"))
        .collect();
    paths.sort_unstable();
    let mut got: Vec<&str> = artifacts.iter().map(|a| a.path.as_str()).collect();
    got.sort_unstable();
    paths == got
        && artifacts
            .iter()
            .all(|a| !a.path.is_empty() && is_hex64(&a.sha256))
}

fn transcript_public(entries: &[TranscriptEntry]) -> bool {
    !entries.is_empty()
        && entries.iter().all(|entry| {
            !entry.provider.is_empty()
                && !entry.text.is_empty()
                && !entry.text.contains('\0')
                && !entry.text.contains('\n')
                && public_line(&entry.text) == entry.text
        })
}

fn receipts_bound(package: &HandoffPackage) -> bool {
    let diff_digest = sha256::hex(package.diff.as_bytes());
    !package.receipts.is_empty()
        && package.receipts.iter().all(|receipt| {
            !receipt.step.is_empty()
                && !receipt.provider.is_empty()
                && !receipt.executor.is_empty()
                && receipt.plan_digest == package.plan_digest
                && receipt.harness_manifest_digest == package.harness_manifest_digest
                && receipt.diff_digest == diff_digest
        })
}

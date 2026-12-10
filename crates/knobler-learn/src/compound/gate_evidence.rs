//! Bridge between `knobler-gates` (T31) evidence logs and the LRN-01 compounding
//! loop.

use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::types::{CompoundError, EvidenceKind, EvidenceLink, hex};

/// A single failed gate line parsed from a `knobler-gates` evidence log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedGateFailure {
    pub gate: String,
    pub reason: String,
    pub line_number: usize,
}

/// Parse `<gate> FAIL <reason>` lines produced by `knobler_gates::Run::verify`.
///
/// Multi-word gate labels such as `perf-smoke DaemonColdStart Cold FAIL ...`
/// are preserved intact in [`ParsedGateFailure::gate`].
pub fn parse_gate_evidence(content: &str) -> Vec<ParsedGateFailure> {
    let mut failures = Vec::new();
    for (index, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((gate, reason)) = line.split_once(" FAIL ") {
            let gate = gate.trim();
            let reason = reason.trim();
            if !gate.is_empty() && !reason.is_empty() {
                failures.push(ParsedGateFailure {
                    gate: gate.to_owned(),
                    reason: reason.to_owned(),
                    line_number: index + 1,
                });
            }
        }
    }
    failures
}

/// Build an [`EvidenceLink`] for a `knobler-gates` evidence file with its
/// SHA-256 content digest.
pub fn evidence_link_from_gate_file(
    path: &Path,
    summary: impl Into<String>,
) -> Result<EvidenceLink, CompoundError> {
    let bytes = fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = format!("sha256:{}", hex(&hasher.finalize()));
    let reference = path.to_string_lossy().into_owned();
    let summary = summary.into();
    if reference.trim().is_empty() || summary.trim().is_empty() {
        return Err(CompoundError::Validation("gate evidence reference and summary must be non-empty"));
    }
    Ok(EvidenceLink {
        kind: EvidenceKind::GateLog,
        reference,
        digest: Some(digest),
        summary,
    })
}

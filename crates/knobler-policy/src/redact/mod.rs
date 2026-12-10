//! Secret egress guard (SEC-13).
//!
//! Deterministic boundary scanner covering known token formats, private keys,
//! `.env` values, Keychain secrets, and high-entropy values near credential
//! names across provider payloads, context packs, attachments, log lines,
//! evidence files, and store exports.
//!
//! - Outbound hits (`ProviderPayload`, `ContextPack`, outbound `Attachment`)
//!   return [`EgressDecision::Ask`] with a redacted preview and never send
//!   silently.
//! - Local persistence channels (`LogLine`, `EvidenceFile`, `Export`, stored
//!   `Attachment`) are redacted in place.
//! - The scanner is boundary code and intentionally offers no bypass, disable
//!   switch, or inline ignore directive.

mod env;
mod exact;
mod patterns;

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use knobler_proto::{ContextItem, ContextPack, ProviderTurn, SessionSpec, Wire};
use knobler_store::{Change, EntityType, ExportManifest, Hash, INLINE_LIMIT, Store};
use sha2::{Digest, Sha256};

use crate::hex;
use exact::ExactMatcher;
use patterns::PatternTable;

const MAX_PREVIEW_BYTES: usize = 4096;
const SNIPPET_CONTEXT_BYTES: usize = 24;
const MAX_METADATA_BYTES: usize = 4096;

/// Boundary channel evaluated by the secret egress guard.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Channel {
    /// Outbound prompt or turn sent to a provider adapter.
    ProviderPayload,
    /// Outbound context pack attached to session start or turn send.
    ContextPack,
    /// File or binary attachment (outbound -> Ask; stored/export -> redact in place).
    Attachment,
    /// Daemon, adapter, or worker log line (redacted in place).
    LogLine,
    /// Task or gate evidence file (redacted in place).
    EvidenceFile,
    /// Project/store export bundle (redacted in place).
    Export,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProviderPayload => "provider_payload",
            Self::ContextPack => "context_pack",
            Self::Attachment => "attachment",
            Self::LogLine => "log_line",
            Self::EvidenceFile => "evidence_file",
            Self::Export => "export",
        }
    }

    pub fn is_outbound(self) -> bool {
        matches!(
            self,
            Self::ProviderPayload | Self::ContextPack | Self::Attachment
        )
    }
}

/// Detector family that matched a secret span.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum FindingKind {
    PrivateKey,
    KeychainValue,
    EnvValue,
    KnownToken,
    HighEntropyCredential,
}

impl FindingKind {
    pub(crate) fn priority(self) -> u8 {
        match self {
            Self::PrivateKey => 0,
            Self::KeychainValue => 1,
            Self::EnvValue => 2,
            Self::KnownToken => 3,
            Self::HighEntropyCredential => 4,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PrivateKey => "private_key",
            Self::KeychainValue => "keychain_value",
            Self::EnvValue => "env_value",
            Self::KnownToken => "known_token",
            Self::HighEntropyCredential => "high_entropy_credential",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RawHit {
    pub start: usize,
    pub end: usize,
    pub kind: FindingKind,
    pub rule_id: &'static str,
}

/// Single deterministic secret detection. Never stores or formats raw secret bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    pub kind: FindingKind,
    pub rule_id: &'static str,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    /// Surrounding context taken strictly from the already-redacted output.
    pub preview_snippet: String,
}

impl Finding {
    pub fn placeholder(&self) -> String {
        format!("[REDACTED:{}]", self.rule_id)
    }
}

/// Result of scanning a byte slice or string without mutating it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanResult {
    pub findings: Vec<Finding>,
    pub bytes_scanned: usize,
}

impl ScanResult {
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    pub fn has_hits(&self) -> bool {
        !self.findings.is_empty()
    }
}

/// UTF-8 text redacted in place along with its findings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedactedText {
    pub text: String,
    pub findings: Vec<Finding>,
    pub redacted_count: usize,
}

/// Arbitrary bytes redacted in place along with their findings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedactedBytes {
    pub bytes: Vec<u8>,
    pub findings: Vec<Finding>,
    pub redacted_count: usize,
}

/// Owner approval request emitted whenever an outbound payload contains secrets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EgressAsk {
    pub channel: Channel,
    pub findings: Vec<Finding>,
    pub redacted_preview: String,
    pub payload_digest: Hash,
    /// Hebrew-first summary explaining what was blocked, what was preserved, and next step.
    pub hebrew_summary: String,
}

/// Decision at an outbound boundary: Allow when clean, or Ask with a redacted preview.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EgressDecision {
    Allow,
    Ask(EgressAsk),
}

impl EgressDecision {
    pub fn is_allow(&self) -> bool {
        matches!(self, Self::Allow)
    }

    pub fn is_ask(&self) -> bool {
        matches!(self, Self::Ask(_))
    }

    pub fn ask(&self) -> Option<&EgressAsk> {
        match self {
            Self::Allow => None,
            Self::Ask(ask) => Some(ask),
        }
    }
}

/// Audit context for recording an outbound egress check in `knobler-store`.
pub struct EgressAuditContext<'a> {
    pub check_id: &'a str,
    pub project: &'a str,
    pub plan_digest: Hash,
    pub now: u64,
}

/// Summary of a redacted `knobler-store` export.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedactedExportReport {
    pub manifest: ExportManifest,
    pub events_exported: usize,
    pub redactions_applied: usize,
    pub findings: Vec<Finding>,
}

/// Source of Keychain secret values supplied by the host platform or test harness.
///
/// The scanner itself never reads credential files or macOS Keychain databases
/// directly; callers inject values through this trait.
pub trait KeychainSource {
    fn load_secrets(&self) -> Vec<(String, String)>;
}

/// In-memory Keychain source for tests and daemon-populated secret caches.
#[derive(Clone, Default)]
pub struct MemoryKeychain {
    entries: Vec<(String, String)>,
}

impl MemoryKeychain {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, label: impl Into<String>, secret: impl Into<String>) {
        self.entries.push((label.into(), secret.into()));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl fmt::Debug for MemoryKeychain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let labels: Vec<&str> = self.entries.iter().map(|(label, _)| label.as_str()).collect();
        f.debug_struct("MemoryKeychain")
            .field("count", &self.entries.len())
            .field("labels", &labels)
            .finish()
    }
}

impl KeychainSource for MemoryKeychain {
    fn load_secrets(&self) -> Vec<(String, String)> {
        self.entries.clone()
    }
}

/// Deterministic secret egress scanner and redactor.
///
/// Always enforces all built-in detectors plus registered `.env` and Keychain
/// secrets. There is no disable switch or inline ignore mechanism.
pub struct SecretScanner {
    patterns: PatternTable,
    exact: ExactMatcher,
    env_count: usize,
    keychain_count: usize,
}

impl Default for SecretScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for SecretScanner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretScanner")
            .field("env_secrets", &self.env_count)
            .field("keychain_secrets", &self.keychain_count)
            .field("exact_patterns", &self.exact.len())
            .finish()
    }
}

impl SecretScanner {
    pub fn new() -> Self {
        Self {
            patterns: PatternTable::new(),
            exact: ExactMatcher::new(),
            env_count: 0,
            keychain_count: 0,
        }
    }

    /// Parse `.env` text and register all eligible values for exact matching.
    pub fn load_env_str(&mut self, content: &str) -> usize {
        let mut added = 0;
        for (key, value) in env::parse_env_str(content) {
            if self.register_env_value(key, value) {
                added += 1;
            }
        }
        added
    }

    /// Parse a `.env` file on disk and register all eligible values.
    pub fn load_env_file(&mut self, path: &Path) -> io::Result<usize> {
        let pairs = env::parse_env_file(path)?;
        let mut added = 0;
        for (key, value) in pairs {
            if self.register_env_value(key, value) {
                added += 1;
            }
        }
        Ok(added)
    }

    /// Register a single `.env` key/value pair if it qualifies as non-trivial.
    pub fn register_env_value(
        &mut self,
        key: impl AsRef<str>,
        value: impl AsRef<str>,
    ) -> bool {
        let key = key.as_ref();
        let value = value.as_ref();
        if !env::is_registerable_env_value(key, value) {
            return false;
        }
        if self.exact.insert(
            value.as_bytes().to_vec(),
            FindingKind::EnvValue,
            "env-secret",
            false,
        ) {
            self.env_count += 1;
            return true;
        }
        false
    }

    /// Register a secret held in the Keychain (verbatim, plus base64 and
    /// percent-encoded forms for values >= 8 bytes so trivial re-encoding is caught).
    pub fn register_keychain_secret(
        &mut self,
        _label: impl AsRef<str>,
        value: impl AsRef<str>,
    ) -> bool {
        let raw = value.as_ref().as_bytes();
        if raw.len() < 4 {
            return false;
        }
        let inserted = self.exact.insert(
            raw.to_vec(),
            FindingKind::KeychainValue,
            "keychain-secret",
            false,
        );
        if raw.len() >= 8 {
            let b64 = env::base64_unpadded(raw);
            self.exact.insert(
                b64.into_bytes(),
                FindingKind::KeychainValue,
                "keychain-secret",
                true,
            );
            let b64_url = env::base64_url_unpadded(raw);
            self.exact.insert(
                b64_url.into_bytes(),
                FindingKind::KeychainValue,
                "keychain-secret",
                true,
            );
            let pct = env::percent_encode(raw);
            if pct.as_bytes() != raw {
                self.exact.insert(
                    pct.into_bytes(),
                    FindingKind::KeychainValue,
                    "keychain-secret",
                    false,
                );
            }
        }
        if inserted {
            self.keychain_count += 1;
        }
        inserted
    }

    /// Load all secrets from a [`KeychainSource`].
    pub fn load_keychain(&mut self, source: &dyn KeychainSource) -> usize {
        let mut added = 0;
        for (label, secret) in source.load_secrets() {
            if self.register_keychain_secret(label, secret) {
                added += 1;
            }
        }
        added
    }

    /// Scan arbitrary bytes deterministically without modifying them.
    pub fn scan_bytes(&self, input: &[u8]) -> ScanResult {
        let merged = self.scan_raw_hits(input);
        if merged.is_empty() {
            return ScanResult {
                findings: Vec::new(),
                bytes_scanned: input.len(),
            };
        }
        let (_, findings) = apply_redaction(input, &merged);
        ScanResult {
            findings,
            bytes_scanned: input.len(),
        }
    }

    /// Scan a UTF-8 string deterministically without modifying it.
    pub fn scan_str(&self, input: &str) -> ScanResult {
        let mut merged = self.scan_raw_hits(input.as_bytes());
        if merged.is_empty() {
            return ScanResult {
                findings: Vec::new(),
                bytes_scanned: input.len(),
            };
        }
        align_hits_to_utf8(input, &mut merged);
        let (_, findings) = apply_redaction(input.as_bytes(), &merged);
        ScanResult {
            findings,
            bytes_scanned: input.len(),
        }
    }

    /// Redact arbitrary bytes in place (safe for binary attachments with embedded text).
    pub fn redact_bytes(&self, input: &[u8]) -> RedactedBytes {
        let merged = self.scan_raw_hits(input);
        if merged.is_empty() {
            return RedactedBytes {
                bytes: input.to_vec(),
                findings: Vec::new(),
                redacted_count: 0,
            };
        }
        let (bytes, findings) = apply_redaction(input, &merged);
        let redacted_count = findings.len();
        RedactedBytes {
            bytes,
            findings,
            redacted_count,
        }
    }

    /// Redact a UTF-8 string in place. Guaranteed to return valid UTF-8.
    pub fn redact_str(&self, input: &str) -> RedactedText {
        let mut merged = self.scan_raw_hits(input.as_bytes());
        if merged.is_empty() {
            return RedactedText {
                text: input.to_owned(),
                findings: Vec::new(),
                redacted_count: 0,
            };
        }
        align_hits_to_utf8(input, &mut merged);
        let (bytes, findings) = apply_redaction(input.as_bytes(), &merged);
        let text = String::from_utf8(bytes)
            .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
        let redacted_count = findings.len();
        RedactedText {
            text,
            findings,
            redacted_count,
        }
    }

    /// Evaluate an outbound byte payload. Any hit returns `Ask` with a redacted preview.
    pub fn check_outbound_bytes(&self, channel: Channel, input: &[u8]) -> EgressDecision {
        let merged = self.scan_raw_hits(input);
        if merged.is_empty() {
            return EgressDecision::Allow;
        }
        let (redacted, findings) = apply_redaction(input, &merged);
        let preview_text = String::from_utf8_lossy(&redacted);
        let redacted_preview = truncate_utf8(&preview_text, MAX_PREVIEW_BYTES);
        let payload_digest = sha256_bytes(input);
        let hebrew_summary = format_hebrew_ask(channel, findings.len());
        EgressDecision::Ask(EgressAsk {
            channel,
            findings,
            redacted_preview,
            payload_digest,
            hebrew_summary,
        })
    }

    /// Evaluate an outbound UTF-8 payload. Any hit returns `Ask` with a redacted preview.
    pub fn check_outbound_str(&self, channel: Channel, input: &str) -> EgressDecision {
        let mut merged = self.scan_raw_hits(input.as_bytes());
        if merged.is_empty() {
            return EgressDecision::Allow;
        }
        align_hits_to_utf8(input, &mut merged);
        let (redacted, findings) = apply_redaction(input.as_bytes(), &merged);
        let preview_text = String::from_utf8(redacted)
            .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
        let redacted_preview = truncate_utf8(&preview_text, MAX_PREVIEW_BYTES);
        let payload_digest = sha256_bytes(input.as_bytes());
        let hebrew_summary = format_hebrew_ask(channel, findings.len());
        EgressDecision::Ask(EgressAsk {
            channel,
            findings,
            redacted_preview,
            payload_digest,
            hebrew_summary,
        })
    }

    /// Evaluate an outbound [`ContextPack`] before dispatch.
    pub fn check_context_pack(&self, pack: &ContextPack) -> EgressDecision {
        let (redacted_pack, findings) = self.redact_context_pack(pack);
        if findings.is_empty() {
            return EgressDecision::Allow;
        }
        let mut preview = String::new();
        for (idx, item) in redacted_pack.items.iter().enumerate() {
            if idx > 0 {
                preview.push_str("\n---\n");
            }
            preview.push_str(&format!("[{}] {}\n", item.provenance, item.content));
        }
        let payload_digest = sha256_bytes(pack.encode().to_json().as_bytes());
        let hebrew_summary = format_hebrew_ask(Channel::ContextPack, findings.len());
        EgressDecision::Ask(EgressAsk {
            channel: Channel::ContextPack,
            findings,
            redacted_preview: truncate_utf8(&preview, MAX_PREVIEW_BYTES),
            payload_digest,
            hebrew_summary,
        })
    }

    /// Evaluate an outbound [`ProviderTurn`] (message content + optional context pack).
    pub fn check_provider_turn(&self, turn: &ProviderTurn) -> EgressDecision {
        let content_redacted = self.redact_str(&turn.content);
        let (pack_preview, pack_findings) = match &turn.context_pack {
            Some(pack) => {
                let (red_pack, hits) = self.redact_context_pack(pack);
                let mut text = String::new();
                for item in &red_pack.items {
                    text.push_str(&format!("\n[context:{}] {}", item.provenance, item.content));
                }
                (text, hits)
            }
            None => (String::new(), Vec::new()),
        };

        let mut findings = content_redacted.findings;
        let only_pack = findings.is_empty() && !pack_findings.is_empty();
        findings.extend(pack_findings);
        if findings.is_empty() {
            return EgressDecision::Allow;
        }
        let channel = if only_pack {
            Channel::ContextPack
        } else {
            Channel::ProviderPayload
        };
        let mut preview = content_redacted.text;
        preview.push_str(&pack_preview);
        let payload_digest = sha256_bytes(turn.encode().to_json().as_bytes());
        let hebrew_summary = format_hebrew_ask(channel, findings.len());
        EgressDecision::Ask(EgressAsk {
            channel,
            findings,
            redacted_preview: truncate_utf8(&preview, MAX_PREVIEW_BYTES),
            payload_digest,
            hebrew_summary,
        })
    }

    /// Evaluate an outbound [`SessionSpec`] (provider/model, grants, and context pack).
    pub fn check_session_spec(&self, spec: &SessionSpec) -> EgressDecision {
        let (redacted_spec, findings) = self.redact_session_spec(spec);
        if findings.is_empty() {
            return EgressDecision::Allow;
        }
        let preview = redacted_spec.encode().to_json();
        let payload_digest = sha256_bytes(spec.encode().to_json().as_bytes());
        let channel = if spec.context_pack.is_some() {
            Channel::ContextPack
        } else {
            Channel::ProviderPayload
        };
        let hebrew_summary = format_hebrew_ask(channel, findings.len());
        EgressDecision::Ask(EgressAsk {
            channel,
            findings,
            redacted_preview: truncate_utf8(&preview, MAX_PREVIEW_BYTES),
            payload_digest,
            hebrew_summary,
        })
    }

    /// Redact a [`ContextPack`] in place and recompute its SHA-256 digest.
    pub fn redact_context_pack(&self, pack: &ContextPack) -> (ContextPack, Vec<Finding>) {
        let mut findings = Vec::new();
        let mut items = Vec::with_capacity(pack.items.len());
        let mut digest = Sha256::new();
        digest.update(b"KNOBLER context pack v1\0");
        for item in &pack.items {
            let red_content = self.redact_str(&item.content);
            let red_prov = self.redact_str(&item.provenance);
            findings.extend(red_content.findings);
            findings.extend(red_prov.findings);
            digest.update((red_prov.text.len() as u64).to_be_bytes());
            digest.update(red_prov.text.as_bytes());
            digest.update((red_content.text.len() as u64).to_be_bytes());
            digest.update(red_content.text.as_bytes());
            digest.update([u8::from(item.taint)]);
            items.push(ContextItem {
                content: red_content.text,
                provenance: red_prov.text,
                taint: item.taint,
            });
        }
        let new_digest = if findings.is_empty() {
            pack.digest.clone()
        } else {
            hex(&digest.finalize())
        };
        (
            ContextPack {
                items,
                digest: new_digest,
            },
            findings,
        )
    }

    /// Redact a [`ProviderTurn`] (content and optional context pack) for owner-approved
    /// redacted transmission.
    pub fn redact_provider_turn(&self, turn: &ProviderTurn) -> (ProviderTurn, Vec<Finding>) {
        let red_content = self.redact_str(&turn.content);
        let mut findings = red_content.findings;
        let context_pack = match &turn.context_pack {
            Some(pack) => {
                let (red_pack, pack_hits) = self.redact_context_pack(pack);
                findings.extend(pack_hits);
                Some(red_pack)
            }
            None => None,
        };
        (
            ProviderTurn {
                content: red_content.text,
                context_pack,
            },
            findings,
        )
    }

    /// Redact a [`SessionSpec`] for owner-approved redacted session start.
    pub fn redact_session_spec(&self, spec: &SessionSpec) -> (SessionSpec, Vec<Finding>) {
        let mut findings = Vec::new();
        let red_str = |s: &str, out: &mut Vec<Finding>| -> String {
            let r = self.redact_str(s);
            out.extend(r.findings);
            r.text
        };

        let mut sandbox = spec.grants.sandbox.clone();
        sandbox.read_roots = sandbox
            .read_roots
            .iter()
            .map(|s| red_str(s, &mut findings))
            .collect();
        sandbox.write_roots = sandbox
            .write_roots
            .iter()
            .map(|s| red_str(s, &mut findings))
            .collect();
        sandbox.network_destinations = sandbox
            .network_destinations
            .iter()
            .map(|s| red_str(s, &mut findings))
            .collect();
        sandbox.commands = sandbox
            .commands
            .iter()
            .map(|s| red_str(s, &mut findings))
            .collect();
        sandbox.git_operations = sandbox
            .git_operations
            .iter()
            .map(|s| red_str(s, &mut findings))
            .collect();
        sandbox.expires_at = red_str(&sandbox.expires_at, &mut findings);

        let provider = spec
            .provider
            .as_deref()
            .map(|s| red_str(s, &mut findings));
        let model = spec.model.as_deref().map(|s| red_str(s, &mut findings));
        let context_pack = match &spec.context_pack {
            Some(pack) => {
                let (red_pack, pack_hits) = self.redact_context_pack(pack);
                findings.extend(pack_hits);
                Some(red_pack)
            }
            None => None,
        };

        let mut grants = spec.grants.clone();
        grants.sandbox = sandbox;
        (
            SessionSpec {
                grants,
                provider,
                model,
                context_pack,
            },
            findings,
        )
    }

    /// Redact a single log line in place.
    pub fn redact_log_line(&self, line: &str) -> RedactedText {
        self.redact_str(line)
    }

    /// Redact evidence text in place.
    pub fn redact_evidence_str(&self, content: &str) -> RedactedText {
        self.redact_str(content)
    }

    /// Read an evidence file, redact secrets in place, and write the sanitized result to `dst`.
    pub fn redact_evidence_file(&self, src: &Path, dst: &Path) -> io::Result<RedactedText> {
        let content = fs::read_to_string(src)?;
        let redacted = self.redact_str(&content);
        if let Some(parent) = dst.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(dst, redacted.text.as_bytes())?;
        Ok(redacted)
    }

    /// Redact attachment bytes in place (works on both UTF-8 and binary payloads).
    pub fn redact_attachment(&self, bytes: &[u8]) -> RedactedBytes {
        self.redact_bytes(bytes)
    }

    /// Evaluate an outbound payload and append a tamper-evident audit decision to `store`.
    /// Never writes raw secret bytes into the journal.
    pub fn authorize_outbound(
        &self,
        store: &mut Store,
        audit: &EgressAuditContext<'_>,
        channel: Channel,
        payload: &[u8],
    ) -> knobler_store::Result<EgressDecision> {
        let decision = self.check_outbound_bytes(channel, payload);
        let (outcome, findings_count, rules) = match &decision {
            EgressDecision::Allow => ("allow.secret_egress", 0usize, String::from("none")),
            EgressDecision::Ask(ask) => {
                let set: BTreeSet<&'static str> =
                    ask.findings.iter().map(|f| f.rule_id).collect();
                let joined = set.into_iter().collect::<Vec<_>>().join(",");
                ("ask.secret_egress", ask.findings.len(), joined)
            }
        };
        let plan_digest = hex(&audit.plan_digest);
        let payload_digest = hex(&sha256_bytes(payload));
        let record = format!(
            "v1 egress {outcome} {} {plan_digest} {payload_digest} findings={findings_count} rules={rules}",
            channel.as_str()
        );
        let operation = format!("policy.egress/{}", audit.check_id);
        let at = audit.now.to_string();
        let kind = format!("policy.{outcome}");
        let event = store.append(Change {
            project_id: audit.project,
            entity_type: EntityType::PolicyDecision,
            entity_id: audit.check_id,
            expected_rev: 0,
            kind: &kind,
            at: &at,
            causation_op_id: &operation,
            complete_step: false,
            payload: record.as_bytes(),
            search_text: None,
        })?;
        if event.entity_type != "policy_decision"
            || event.entity_id != audit.check_id
            || event.kind != kind
            || event.at != at
            || event.payload != knobler_store::Payload::Inline(record.into_bytes())
        {
            return Err(knobler_store::Error::Invalid("egress check ID reused"));
        }
        Ok(decision)
    }

    /// Produce a redacted, hash-chain-verified `KNOBLER export v1` archive from `source`.
    ///
    /// Every journal payload, `search_text`, metadata field, and content-addressed
    /// attachment is redacted in place before the staged store is exported and verified.
    pub fn export_redacted(
        &self,
        source: &Store,
        destination: &Path,
    ) -> knobler_store::Result<RedactedExportReport> {
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let staged_dir = tempfile::tempdir_in(parent)?;
        let mut staged = Store::open(staged_dir.path())?;

        let mut rev_by_entity: HashMap<(String, String, String), i64> = HashMap::new();
        let mut cursor = 0i64;
        let mut events_exported = 0usize;
        let mut redactions_applied = 0usize;
        let mut findings = Vec::new();

        loop {
            let batch = source.events_after(cursor, 512)?;
            if batch.is_empty() {
                break;
            }
            for event in batch {
                cursor = event.seq;
                let entity_type = parse_entity_type(&event.entity_type)?;
                let raw_payload = source.read_payload(&event.payload)?;

                let red_payload = self.redact_bytes(&raw_payload);
                redactions_applied += red_payload.redacted_count;
                findings.extend(red_payload.findings);

                let red_project = self.redact_str(&event.project_id);
                redactions_applied += red_project.redacted_count;
                findings.extend(red_project.findings);

                let red_entity = self.redact_str(&event.entity_id);
                redactions_applied += red_entity.redacted_count;
                findings.extend(red_entity.findings);

                let red_kind = self.redact_str(&event.kind);
                redactions_applied += red_kind.redacted_count;
                findings.extend(red_kind.findings);

                let red_op = self.redact_str(&event.causation_op_id);
                redactions_applied += red_op.redacted_count;
                findings.extend(red_op.findings);

                let red_at = self.redact_str(&event.at);
                redactions_applied += red_at.redacted_count;
                findings.extend(red_at.findings);

                let red_search = match &event.search_text {
                    Some(text) => {
                        let r = self.redact_str(text);
                        redactions_applied += r.redacted_count;
                        findings.extend(r.findings);
                        Some(clamp_utf8(&r.text, INLINE_LIMIT))
                    }
                    None => None,
                };

                let project_id = clamp_utf8(&red_project.text, MAX_METADATA_BYTES);
                let entity_id = clamp_utf8(&red_entity.text, MAX_METADATA_BYTES);
                let kind = clamp_utf8(&red_kind.text, MAX_METADATA_BYTES);
                let causation_op_id = clamp_utf8(&red_op.text, MAX_METADATA_BYTES);
                let at = clamp_utf8(&red_at.text, MAX_METADATA_BYTES);

                let key = (
                    project_id.clone(),
                    event.entity_type.clone(),
                    entity_id.clone(),
                );
                let expected_rev = *rev_by_entity.get(&key).unwrap_or(&0);

                staged.append(Change {
                    project_id: &project_id,
                    entity_type,
                    entity_id: &entity_id,
                    expected_rev,
                    kind: &kind,
                    at: &at,
                    causation_op_id: &causation_op_id,
                    complete_step: event.completed,
                    payload: &red_payload.bytes,
                    search_text: red_search.as_deref(),
                })?;

                rev_by_entity.insert(key, expected_rev + 1);
                events_exported += 1;
            }
        }

        let manifest = staged.export(destination)?;
        drop(staged);
        drop(staged_dir);

        let residual = self.verify_export_clean(destination)?;
        if !residual.is_empty() {
            let _ = fs::remove_dir_all(destination);
            return Err(knobler_store::Error::Integrity(
                "redacted export failed residual secret scan",
            ));
        }

        Ok(RedactedExportReport {
            manifest,
            events_exported,
            redactions_applied,
            findings,
        })
    }

    /// Scan every file in an exported archive (`manifest.txt`, raw `journal.sqlite3`,
    /// and every content-addressed attachment) and return any residual secret hits.
    pub fn verify_export_clean(&self, export_dir: &Path) -> knobler_store::Result<Vec<Finding>> {
        let mut residual = Vec::new();
        for name in ["manifest.txt", "journal.sqlite3"] {
            let bytes = fs::read(export_dir.join(name))?;
            residual.extend(self.scan_bytes(&bytes).findings);
        }
        let attachments_dir = export_dir.join("attachments");
        if attachments_dir.is_dir() {
            let mut entries: Vec<_> = fs::read_dir(&attachments_dir)?
                .collect::<io::Result<Vec<_>>>()?;
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                if entry.file_type()?.is_file() {
                    let bytes = fs::read(entry.path())?;
                    residual.extend(self.scan_bytes(&bytes).findings);
                }
            }
        }
        Ok(residual)
    }

    fn scan_raw_hits(&self, input: &[u8]) -> Vec<RawHit> {
        let len = input.len();
        if len < 4 {
            return Vec::new();
        }
        let mut hits = Vec::new();
        let has_exact = !self.exact.is_empty();
        let mut i = 0usize;
        while i < len {
            let b0 = input[i];
            if i + 1 < len {
                let pair = ((b0 as usize) << 8) | (input[i + 1] as usize);
                if has_exact && self.exact.has_pair(pair) {
                    self.exact.match_at(input, i, pair as u16, &mut hits);
                }
                if self.patterns.has_pair(pair) {
                    if let Some(advance_to) = patterns::match_pattern_at(input, i, &mut hits) {
                        i = advance_to;
                        continue;
                    }
                }
            }
            if b0 == b'=' || b0 == b':' {
                patterns::match_credential_assignment(input, i, &mut hits);
            }
            i += 1;
        }
        merge_hits(hits)
    }
}

fn merge_hits(mut hits: Vec<RawHit>) -> Vec<RawHit> {
    if hits.is_empty() {
        return hits;
    }
    hits.sort_by_key(|h| (h.start, Reverse(h.end), h.kind.priority(), h.rule_id));
    let mut merged: Vec<RawHit> = Vec::with_capacity(hits.len());
    for hit in hits {
        if hit.start >= hit.end {
            continue;
        }
        if let Some(last) = merged.last_mut() {
            if hit.start < last.end {
                if hit.end > last.end {
                    last.end = hit.end;
                }
                if hit.kind.priority() < last.kind.priority() {
                    last.kind = hit.kind;
                    last.rule_id = hit.rule_id;
                }
                continue;
            }
        }
        merged.push(hit);
    }
    merged
}

fn align_hits_to_utf8(input: &str, hits: &mut Vec<RawHit>) {
    let len = input.len();
    for hit in hits.iter_mut() {
        while hit.start > 0 && !input.is_char_boundary(hit.start) {
            hit.start -= 1;
        }
        while hit.end < len && !input.is_char_boundary(hit.end) {
            hit.end += 1;
        }
    }
    let remerged = merge_hits(std::mem::take(hits));
    *hits = remerged;
}

fn apply_redaction(input: &[u8], merged: &[RawHit]) -> (Vec<u8>, Vec<Finding>) {
    let mut out = Vec::with_capacity(input.len() + merged.len() * 16);
    let mut positions = Vec::with_capacity(merged.len());
    let mut cursor = 0usize;
    let mut line = 1usize;

    for hit in merged {
        let prefix = &input[cursor..hit.start];
        line += prefix.iter().filter(|&&b| b == b'\n').count();
        out.extend_from_slice(prefix);

        let red_start = out.len();
        out.extend_from_slice(b"[REDACTED:");
        out.extend_from_slice(hit.rule_id.as_bytes());
        out.push(b']');
        let red_end = out.len();

        positions.push((hit, line, red_start, red_end));

        line += input[hit.start..hit.end]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        cursor = hit.end;
    }
    out.extend_from_slice(&input[cursor..]);

    let mut findings = Vec::with_capacity(positions.len());
    for (hit, hit_line, red_start, red_end) in positions {
        let mut snip_start = red_start.saturating_sub(SNIPPET_CONTEXT_BYTES);
        while snip_start < red_start && (out[snip_start] & 0b1100_0000) == 0b1000_0000 {
            snip_start += 1;
        }
        let mut snip_end = (red_end + SNIPPET_CONTEXT_BYTES).min(out.len());
        while snip_end > red_end && snip_end < out.len() && (out[snip_end] & 0b1100_0000) == 0b1000_0000 {
            snip_end -= 1;
        }
        let raw_snip = String::from_utf8_lossy(&out[snip_start..snip_end]);
        let preview_snippet = raw_snip.replace(['\r', '\n'], " ");
        findings.push(Finding {
            kind: hit.kind,
            rule_id: hit.rule_id,
            start: hit.start,
            end: hit.end,
            line: hit_line,
            preview_snippet,
        });
    }

    (out, findings)
}

fn format_hebrew_ask(channel: Channel, count: usize) -> String {
    let channel_he = match channel {
        Channel::ProviderPayload => "מטען יוצא לספק",
        Channel::ContextPack => "חבילת הקשר יוצאת",
        Channel::Attachment => "קובץ מצורף יוצא",
        Channel::LogLine => "שורת יומן",
        Channel::EvidenceFile => "קובץ ראיות",
        Channel::Export => "ייצוא",
    };
    format!(
        "זוהו {count} סודות פוטנציאליים בתוך {channel_he}. התוכן לא נשלח לספק ונשמר מקומית. יש לבדוק את התצוגה המקדימה המושחרת ולאשר שליחה מושחרת או לבטל."
    )
}

fn sha256_bytes(bytes: &[u8]) -> Hash {
    let mut digest = Sha256::new();
    digest.update(bytes);
    digest.finalize().into()
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let suffix = "\n...[truncated]";
    let budget = max_bytes.saturating_sub(suffix.len());
    let mut end = budget.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + suffix.len());
    out.push_str(&text[..end]);
    out.push_str(suffix);
    out
}

fn clamp_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn parse_entity_type(name: &str) -> knobler_store::Result<EntityType> {
    match name {
        "project" => Ok(EntityType::Project),
        "plan" => Ok(EntityType::Plan),
        "step" => Ok(EntityType::Step),
        "attempt" => Ok(EntityType::Attempt),
        "grant" => Ok(EntityType::Grant),
        "receipt" => Ok(EntityType::Receipt),
        "event_cursor" => Ok(EntityType::EventCursor),
        "policy_decision" => Ok(EntityType::PolicyDecision),
        _ => Err(knobler_store::Error::Integrity("unknown entity type")),
    }
}

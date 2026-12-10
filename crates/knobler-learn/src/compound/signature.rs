//! Normalized failure and rejection signatures for the LRN-01 compounding loop.
//!
//! Two occurrences of the same underlying gate failure or owner rejection map to
//! the same [`NormalizedSignature`] even when volatile details such as line
//! numbers, file paths, commit hashes, or Hebrew niqqud differ.

use knobler_proto::{Object, Value, Wire};
use knobler_store::normalize_search;
use sha2::{Digest, Sha256};

use super::types::{hex, required_field};

const MAX_CLASS_CHARS: usize = 96;
const MAX_TOKEN_CHARS: usize = 64;

/// Normalized signature `(error_class, file_kind, step_type)` shared by failed
/// gates and owner rejections.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct NormalizedSignature {
    pub error_class: String,
    pub file_kind: String,
    pub step_type: String,
    pub signature_id: String,
}

impl NormalizedSignature {
    /// Build a normalized signature from raw components.
    pub fn from_raw(error_class: &str, file_kind: &str, step_type: &str) -> Self {
        let error_class = normalize_error_class(error_class);
        let file_kind = normalize_file_kind(file_kind);
        let step_type = normalize_step_type(step_type);
        let signature_id = compute_signature_id(&error_class, &file_kind, &step_type);
        Self {
            error_class,
            file_kind,
            step_type,
            signature_id,
        }
    }

    /// Build a normalized signature for a failed gate.
    pub fn from_gate_failure(
        gate: &str,
        detail: &str,
        explicit_error_class: Option<&str>,
        file_kind_or_path: Option<&str>,
        step_type: &str,
    ) -> Self {
        let error_class = match explicit_error_class {
            Some(explicit) if !explicit.trim().is_empty() => normalize_error_class(explicit),
            _ => normalize_gate_error_class(gate, detail),
        };
        let file_kind = normalize_file_kind(file_kind_or_path.unwrap_or("general"));
        let step_type = normalize_step_type(step_type);
        let signature_id = compute_signature_id(&error_class, &file_kind, &step_type);
        Self {
            error_class,
            file_kind,
            step_type,
            signature_id,
        }
    }

    /// Build a normalized signature for an owner rejection (plan revision or
    /// rejected hunk with a comment).
    pub fn from_owner_rejection(
        rejection_tag: &str,
        comment: &str,
        explicit_error_class: Option<&str>,
        file_kind_or_path: Option<&str>,
        step_type: &str,
    ) -> Self {
        let error_class = match explicit_error_class {
            Some(explicit) if !explicit.trim().is_empty() => normalize_error_class(explicit),
            _ => normalize_rejection_error_class(rejection_tag, comment),
        };
        let default_file_kind = if rejection_tag == "plan_revision" {
            "plan"
        } else {
            "general"
        };
        let file_kind = normalize_file_kind(file_kind_or_path.unwrap_or(default_file_kind));
        let step_type = normalize_step_type(step_type);
        let signature_id = compute_signature_id(&error_class, &file_kind, &step_type);
        Self {
            error_class,
            file_kind,
            step_type,
            signature_id,
        }
    }

    /// Stable human-readable canonical key for display and diagnostics.
    pub fn canonical_key(&self) -> String {
        format!(
            "v1|{}|{}|{}",
            self.error_class, self.file_kind, self.step_type
        )
    }

    /// Short identifier suitable for filenames and labels (first 12 hex chars).
    pub fn short_id(&self) -> &str {
        let end = self.signature_id.len().min(12);
        &self.signature_id[..end]
    }
}

impl Wire for NormalizedSignature {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        let error_class: String = required_field(object, "error_class")?;
        let file_kind: String = required_field(object, "file_kind")?;
        let step_type: String = required_field(object, "step_type")?;
        let signature_id: String = required_field(object, "signature_id")?;
        let expected = compute_signature_id(&error_class, &file_kind, &step_type);
        if signature_id != expected {
            return Err("signature_id does not match normalized fields".into());
        }
        Ok(Self {
            error_class,
            file_kind,
            step_type,
            signature_id,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("error_class".into(), self.error_class.encode());
        object.insert("file_kind".into(), self.file_kind.encode());
        object.insert("step_type".into(), self.step_type.encode());
        object.insert("signature_id".into(), self.signature_id.encode());
        Value::Object(object)
    }
}

/// Normalize a gate name and failure detail into a stable error class.
pub fn normalize_gate_error_class(gate: &str, detail: &str) -> String {
    let gate_norm = normalize_gate_name(gate);
    let lower = normalize_search(detail).to_lowercase();

    if lower.contains("change outside allowed paths") {
        return "diff_scope_outside_allowed_paths".into();
    }
    if lower.contains("auditor rejected candidate") {
        return "auditor_rejected".into();
    }
    if lower.contains("independent auditor required") {
        return "auditor_independence_required".into();
    }
    if lower.contains("auditor unavailable") {
        return "auditor_unavailable".into();
    }
    if lower.contains("measurement unavailable") {
        return "perf_measurement_unavailable".into();
    }
    if lower.contains("samples=") && lower.contains("limit=") {
        return "perf_budget_exceeded".into();
    }
    if lower.contains("command launch failed") {
        return format!("{gate_norm}_launch_failed");
    }
    if let Some(code) = extract_compiler_error_code(&lower) {
        return format!("{gate_norm}_{code}");
    }
    if lower.trim_start().starts_with("exit status:") {
        return format!("{gate_norm}_exit_failure");
    }

    let normalized_detail = normalize_error_class(detail);
    if normalized_detail == "unknown_error" {
        return format!("{gate_norm}_failure");
    }
    if normalized_detail.starts_with(&gate_norm) {
        normalized_detail
    } else {
        truncate_identifier(&format!("{gate_norm}_{normalized_detail}"), MAX_CLASS_CHARS)
    }
}

/// Normalize an owner rejection kind and comment into a stable error class.
pub fn normalize_rejection_error_class(rejection_tag: &str, comment: &str) -> String {
    let tag = normalize_identifier(rejection_tag, MAX_TOKEN_CHARS);
    let body = normalize_error_class(comment);
    if tag.is_empty() {
        return body;
    }
    if body == "unknown_error" {
        return format!("{tag}_rejected");
    }
    if body.starts_with(&tag) {
        body
    } else {
        truncate_identifier(&format!("{tag}_{body}"), MAX_CLASS_CHARS)
    }
}

/// Normalize an arbitrary error description or owner comment by removing
/// volatile paths, line numbers, hashes, and Hebrew niqqud/final-letter variants.
pub fn normalize_error_class(raw: &str) -> String {
    let folded = normalize_search(raw).to_lowercase();
    if let Some(code) = extract_compiler_error_code(&folded) {
        return format!("compiler_{code}");
    }

    let mut tokens: Vec<String> = Vec::new();
    for raw_token in folded.split_whitespace() {
        let trimmed = raw_token.trim_matches(|ch: char| {
            matches!(
                ch,
                ',' | ';'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '"'
                    | '\''
                    | '`'
                    | ':'
                    | '.'
                    | '!'
                    | '?'
            )
        });
        if trimmed.is_empty() {
            continue;
        }
        if looks_like_path(trimmed) || looks_like_hex_digest(trimmed) || is_pure_numeric(trimmed) {
            continue;
        }
        let cleaned = strip_line_col_suffix(trimmed);
        for part in cleaned.split(|ch: char| !ch.is_alphanumeric()) {
            if part.is_empty() || is_pure_numeric(part) || looks_like_hex_digest(part) {
                continue;
            }
            tokens.push(part.to_owned());
        }
    }

    let joined = tokens.join("_");
    let normalized = truncate_identifier(&joined, MAX_CLASS_CHARS);
    if normalized.is_empty() {
        "unknown_error".into()
    } else {
        normalized
    }
}

/// Normalize a file path or file kind into a canonical lowercase kind token.
pub fn normalize_file_kind(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "general".into();
    }
    let lowered = normalize_search(trimmed).to_lowercase();
    let basename = lowered
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(lowered.as_str());

    match basename {
        "cargo.toml" => return "toml".into(),
        "dockerfile" => return "dockerfile".into(),
        "makefile" => return "makefile".into(),
        "skill.md" => return "skill".into(),
        "agents.md" => return "md".into(),
        _ => {}
    }

    if let Some(ext) = basename
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .filter(|ext| !ext.is_empty() && ext.chars().all(char::is_alphanumeric))
    {
        return canonical_extension(ext);
    }

    let alias = canonical_extension(&normalize_identifier(basename, MAX_TOKEN_CHARS));
    if alias.is_empty() {
        "general".into()
    } else {
        alias
    }
}

/// Normalize a step type label into canonical snake_case.
pub fn normalize_step_type(raw: &str) -> String {
    let normalized = normalize_identifier(&normalize_search(raw).to_lowercase(), MAX_TOKEN_CHARS);
    if normalized.is_empty() {
        "general".into()
    } else {
        normalized
    }
}

/// Normalize a gate name (such as `"perf-smoke DaemonColdStart Cold"` or `"diff-scope"`).
pub fn normalize_gate_name(gate: &str) -> String {
    let lowered = normalize_search(gate).to_lowercase();
    let first = lowered.split_whitespace().next().unwrap_or("");
    let normalized = normalize_identifier(first, MAX_TOKEN_CHARS);
    if normalized.is_empty() {
        "gate".into()
    } else {
        normalized
    }
}

/// Deterministic SHA-256 signature ID over length-prefixed normalized fields.
pub fn compute_signature_id(error_class: &str, file_kind: &str, step_type: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"KNOBLER compound signature v1\0");
    for field in [error_class, file_kind, step_type] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    hex(&digest.finalize())
}

fn canonical_extension(ext: &str) -> String {
    match ext {
        "rust" | "rs" => "rs".into(),
        "typescript" | "ts" => "ts".into(),
        "tsx" => "tsx".into(),
        "javascript" | "js" => "js".into(),
        "python" | "py" => "py".into(),
        "markdown" | "md" => "md".into(),
        "yml" | "yaml" => "yaml".into(),
        other => other.to_owned(),
    }
}

fn normalize_identifier(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            prev_sep = false;
        } else if !prev_sep {
            out.push('_');
            prev_sep = true;
        }
    }
    truncate_identifier(&out, max_chars)
}

fn truncate_identifier(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim_matches('_');
    let truncated: String = trimmed.chars().take(max_chars).collect();
    truncated.trim_matches('_').to_owned()
}

fn extract_compiler_error_code(lower: &str) -> Option<String> {
    let bytes = lower.as_bytes();
    for (index, window) in bytes.windows(5).enumerate() {
        let is_e_code = window[0] == b'e' && window[1..5].iter().all(u8::is_ascii_digit);
        if !is_e_code {
            continue;
        }
        let before_ok = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
        let after_ok = index + 5 == bytes.len() || !bytes[index + 5].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return std::str::from_utf8(window).ok().map(str::to_owned);
        }
    }
    None
}

fn looks_like_path(token: &str) -> bool {
    if token.contains('/') || token.contains('\\') {
        return true;
    }
    let candidate = strip_line_col_suffix(token);
    matches!(
        candidate.rsplit_once('.'),
        Some((stem, ext))
            if !stem.is_empty()
                && matches!(
                    ext,
                    "rs" | "swift" | "ts" | "tsx" | "js" | "py" | "toml" | "json" | "yaml"
                        | "yml" | "md" | "sql" | "sh" | "log"
                )
    )
}

fn strip_line_col_suffix(token: &str) -> &str {
    let mut current = token;
    while let Some((prefix, suffix)) = current.rsplit_once(':') {
        if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) {
            current = prefix;
        } else {
            break;
        }
    }
    current
}

fn is_pure_numeric(token: &str) -> bool {
    !token.is_empty()
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'_'))
        && token.bytes().any(|byte| byte.is_ascii_digit())
}

fn looks_like_hex_digest(token: &str) -> bool {
    let core = token
        .strip_prefix("sha256:")
        .or_else(|| token.strip_prefix("0x"))
        .unwrap_or(token);
    core.len() >= 8
        && core.bytes().all(|byte| byte.is_ascii_hexdigit())
        && core.bytes().any(|byte| byte.is_ascii_digit())
}

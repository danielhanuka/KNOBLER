//! Representations returned by a conditional fetch.
//!
//! `knobler-feed v1` is the normalized document. Raw license text, registry
//! JSON, NVD/GHSA JSON and arXiv Atom are scanned without a model. Scanners
//! never follow a URL that appears in the body.

use std::collections::BTreeMap;

use knobler_proto::Value;

use super::types::sha256_hex;

/// One fetched representation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub fields: BTreeMap<String, String>,
    pub payload: String,
    pub digest: String,
}

impl Snapshot {
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields.get(key).map(String::as_str)
    }

    pub fn catalog_marker(&self) -> bool {
        self.digest == "catalog"
    }
}

/// Build a normalized feed body. Tests and the builtin baseline use this.
pub fn feed_document(fields: &[(&str, &str)], payload: &str) -> String {
    let mut out = String::from("knobler-feed v1\n");
    for (key, value) in fields {
        out.push_str(key);
        out.push_str(": ");
        out.push_str(value);
        out.push('\n');
    }
    out.push_str("---\n");
    out.push_str(payload);
    out
}

pub fn parse_document(bytes: &[u8]) -> Snapshot {
    let text = String::from_utf8_lossy(bytes).into_owned();
    let digest = sha256_hex(bytes);
    if let Some(rest) = text
        .strip_prefix("knobler-feed v1\n")
        .or_else(|| text.strip_prefix("knobler-feed v1\r\n"))
    {
        let mut fields = BTreeMap::new();
        let mut payload = String::new();
        let mut in_payload = false;
        for line in rest.split_inclusive('\n') {
            if !in_payload && (line == "---\n" || line == "---\r\n" || line.trim() == "---") {
                in_payload = true;
                continue;
            }
            if in_payload {
                payload.push_str(line);
            } else if let Some((key, value)) = line.split_once(':') {
                let key = key.trim().to_ascii_lowercase();
                let value = value.trim();
                if is_header_key(&key) && !value.is_empty() && !fields.contains_key(&key) {
                    fields.insert(key, value.to_string());
                }
            }
        }
        scan_text(&payload, &mut fields);
        return Snapshot {
            fields,
            payload,
            digest,
        };
    }

    let mut fields = BTreeMap::new();
    let trimmed = text.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let slice = if trimmed.len() > 1_048_576 {
            &trimmed[..1_048_576]
        } else {
            trimmed
        };
        if let Ok(value) = Value::parse(slice) {
            absorb_json(&value, &mut fields, 0);
        }
    }
    scan_text(
        if text.len() > 1_048_576 {
            &text[..1_048_576]
        } else {
            &text
        },
        &mut fields,
    );
    scan_arxiv(&text, &mut fields);
    Snapshot {
        fields,
        payload: text,
        digest,
    }
}

fn is_header_key(key: &str) -> bool {
    matches!(
        key,
        "commit"
            | "license"
            | "version"
            | "protocol"
            | "provider"
            | "package"
            | "source"
            | "cve"
            | "ghsa"
            | "severity"
            | "yanked"
            | "id"
            | "title"
            | "summary"
            | "changed"
            | "cli"
    )
}

fn absorb_json(value: &Value, fields: &mut BTreeMap<String, String>, depth: usize) {
    if depth > 8 {
        return;
    }
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                match (key.as_str(), child) {
                    ("license" | "spdx_id", Value::String(text))
                        if !fields.contains_key("license") =>
                    {
                        if !text.eq_ignore_ascii_case("NOASSERTION") {
                            fields.insert("license".into(), text.clone());
                        }
                    }
                    ("version", Value::String(text)) if !fields.contains_key("version") => {
                        fields.insert("version".into(), text.clone());
                    }
                    ("name" | "package", Value::String(text))
                        if !fields.contains_key("package") =>
                    {
                        fields.insert("package".into(), text.clone());
                    }
                    ("sha" | "commit", Value::String(text)) if !fields.contains_key("commit") => {
                        fields.insert("commit".into(), text.clone());
                    }
                    ("title", Value::String(text)) if !fields.contains_key("title") => {
                        fields.insert("title".into(), text.clone());
                    }
                    ("summary" | "description", Value::String(text))
                        if !fields.contains_key("summary") =>
                    {
                        fields.insert("summary".into(), text.clone());
                    }
                    ("severity", Value::String(text)) if !fields.contains_key("severity") => {
                        fields.insert("severity".into(), text.clone());
                    }
                    ("yanked", Value::Bool(flag)) if !fields.contains_key("yanked") => {
                        fields.insert("yanked".into(), if *flag { "true" } else { "false" }.into());
                    }
                    ("id" | "ghsaId" | "ghsa_id", Value::String(text)) => {
                        absorb_identifier(text, fields)
                    }
                    _ => absorb_json(child, fields, depth + 1),
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                absorb_json(item, fields, depth + 1);
            }
        }
        _ => {}
    }
}

fn absorb_identifier(text: &str, fields: &mut BTreeMap<String, String>) {
    let upper = text.to_ascii_uppercase();
    if upper.starts_with("CVE-") && !fields.contains_key("cve") {
        fields.insert("cve".into(), upper);
    } else if upper.starts_with("GHSA-") && !fields.contains_key("ghsa") {
        fields.insert("ghsa".into(), upper);
    } else if !fields.contains_key("id") {
        fields.insert("id".into(), text.to_string());
    }
}

fn scan_text(text: &str, fields: &mut BTreeMap<String, String>) {
    if !fields.contains_key("cve") {
        if let Some(id) = find_cve(text) {
            fields.insert("cve".into(), id);
        }
    }
    if !fields.contains_key("ghsa") {
        if let Some(id) = find_ghsa(text) {
            fields.insert("ghsa".into(), id);
        }
    }
    if !fields.contains_key("license") {
        if let Some(license) = license_phrases(text) {
            fields.insert("license".into(), license);
        }
    }
}

fn scan_arxiv(text: &str, fields: &mut BTreeMap<String, String>) {
    let lower = text.to_ascii_lowercase();
    if !lower.contains("arxiv.org") && !lower.contains("<entry") {
        return;
    }
    if !fields.contains_key("id") {
        if let Some(id) = between(&lower, "arxiv.org/abs/", "<") {
            fields.insert("id".into(), format!("arxiv:{id}"));
        }
    }
    if !fields.contains_key("title") {
        if let Some(title) = xml_text(text, "title") {
            fields.insert("title".into(), title);
        }
    }
    if !fields.contains_key("summary") {
        if let Some(summary) = xml_text(text, "summary") {
            fields.insert("summary".into(), summary);
        }
    }
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = text.split_once(start)?.1;
    let value = rest.split(end).next()?.trim();
    if value.is_empty() { None } else { Some(value) }
}

fn xml_text(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let rest = text.split_once(&open)?.1;
    let value = rest.split_once(&close)?.0;
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        None
    } else {
        Some(collapsed)
    }
}

fn find_cve(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 13 < bytes.len() {
        if bytes[index..].len() >= 4 && bytes[index..index + 4].eq_ignore_ascii_case(b"CVE-") {
            let mut end = index + 4;
            let year_start = end;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            if end - year_start == 4 && end < bytes.len() && bytes[end] == b'-' {
                end += 1;
                let num_start = end;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if (4..=7).contains(&(end - num_start)) {
                    return Some(text[index..end].to_ascii_uppercase());
                }
            }
        }
        index += 1;
    }
    None
}

fn find_ghsa(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 19 <= bytes.len() {
        if bytes[index..index + 5].eq_ignore_ascii_case(b"GHSA-") && ghsa_at(bytes, index) {
            return Some(text[index..index + 19].to_ascii_uppercase());
        }
        index += 1;
    }
    None
}

fn ghsa_at(bytes: &[u8], index: usize) -> bool {
    let chunk = &bytes[index..index + 19];
    let groups = [5..9, 10..14, 15..19];
    chunk[4] == b'-'
        && chunk[9] == b'-'
        && chunk[14] == b'-'
        && groups
            .into_iter()
            .all(|range| chunk[range].iter().all(|byte| byte.is_ascii_alphanumeric()))
}

fn license_phrases(text: &str) -> Option<String> {
    let upper = text.to_ascii_uppercase();
    let mut found = Vec::new();
    let phrases = [
        ("GNU AFFERO GENERAL PUBLIC LICENSE", "AGPL-3.0-only"),
        ("GNU GENERAL PUBLIC LICENSE", "GPL-3.0-only"),
        ("BUSINESS SOURCE LICENSE", "BUSL-1.1"),
        ("SERVER SIDE PUBLIC LICENSE", "SSPL-1.0"),
        ("MOZILLA PUBLIC LICENSE", "MPL-2.0"),
        ("APACHE LICENSE", "Apache-2.0"),
        ("BSD 3-CLAUSE", "BSD-3-Clause"),
        ("BSD 2-CLAUSE", "BSD-2-Clause"),
        ("ISC LICENSE", "ISC"),
        ("MIT LICENSE", "MIT"),
        ("PERMISSION IS HEREBY GRANTED, FREE OF CHARGE", "MIT"),
    ];
    for (phrase, id) in phrases {
        if upper.contains(phrase) && !found.contains(&id) {
            found.push(id);
        }
    }
    for id in KNOWN_IDS {
        if contains_token(&upper, &id.to_ascii_uppercase()) && !found.contains(&id) {
            found.push(id);
        }
    }
    match found.as_slice() {
        [] => None,
        [one] => Some((*one).to_string()),
        many => Some(many.join(" AND ")),
    }
}

const KNOWN_IDS: &[&str] = &[
    "AGPL-3.0-only",
    "AGPL-3.0-or-later",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "BUSL-1.1",
    "CC0-1.0",
    "FSL-1.1-MIT",
    "GPL-2.0-only",
    "GPL-2.0-or-later",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "ISC",
    "LGPL-2.0-only",
    "LGPL-2.1-only",
    "LGPL-3.0-only",
    "MIT",
    "MPL-2.0",
    "SSPL-1.0",
    "Zlib",
];

fn contains_token(upper: &str, id_upper: &str) -> bool {
    upper.match_indices(id_upper).any(|(index, _)| {
        let before_ok = index == 0 || !upper.as_bytes()[index - 1].is_ascii_alphanumeric();
        let after = index + id_upper.len();
        let after_ok = after >= upper.len() || !upper.as_bytes()[after].is_ascii_alphanumeric();
        before_ok && after_ok
    })
}

const ALLOW: &[&str] = &[
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "CC0-1.0",
    "ISC",
    "MIT",
    "Zlib",
];

/// SPDX expression check. `OR` allows one permitted term. `AND` requires every
/// term. `WITH` is not an allowlist exception. Same shape as `scripts/license_check.py`.
pub fn license_allowed(expression: &str) -> bool {
    let tokens = tokenize_license(expression);
    let mut parser = LicParser {
        tokens: &tokens,
        index: 0,
    };
    match parser.alternatives() {
        Ok(allowed) if parser.index == parser.tokens.len() => allowed,
        _ => false,
    }
}

fn tokenize_license(expression: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in expression.chars() {
        if ch == '(' || ch == ')' {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            tokens.push(ch.to_string());
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

struct LicParser<'a> {
    tokens: &'a [String],
    index: usize,
}

impl LicParser<'_> {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.index).map(String::as_str)
    }

    fn bump(&mut self) -> Option<String> {
        let token = self.tokens.get(self.index)?.clone();
        self.index += 1;
        Some(token)
    }

    fn alternatives(&mut self) -> Result<bool, ()> {
        let mut allowed = self.conjunction()?;
        while self.peek() == Some("OR") {
            self.bump();
            allowed = self.conjunction()? || allowed;
        }
        Ok(allowed)
    }

    fn conjunction(&mut self) -> Result<bool, ()> {
        let mut allowed = self.atom()?;
        while self.peek() == Some("AND") {
            self.bump();
            allowed = self.atom()? && allowed;
        }
        Ok(allowed)
    }

    fn atom(&mut self) -> Result<bool, ()> {
        let current = self.bump().ok_or(())?;
        if current == "(" {
            let allowed = self.alternatives()?;
            if self.bump().as_deref() != Some(")") {
                return Err(());
            }
            return Ok(allowed);
        }
        if matches!(current.as_str(), ")" | "AND" | "OR" | "WITH") || !is_license_id(&current) {
            return Err(());
        }
        if self.peek() == Some("WITH") {
            self.bump();
            let exception = self.bump().ok_or(())?;
            if matches!(exception.as_str(), ")" | "AND" | "OR" | "WITH")
                || !is_license_id(&exception)
            {
                return Err(());
            }
            return Ok(false);
        }
        Ok(ALLOW.binary_search(&current.as_str()).is_ok())
    }
}

fn is_license_id(token: &str) -> bool {
    let body = token.strip_suffix('+').unwrap_or(token);
    !body.is_empty()
        && body
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

pub fn has_breaking_marker(payload: &str) -> bool {
    payload.lines().any(|line| {
        let trimmed = line.trim();
        trimmed == "BREAKING CHANGE" || trimmed.starts_with("BREAKING CHANGE:")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn license_expression_matches_the_allowlist_cases() {
        let allowed = [
            "MIT",
            "(MIT OR GPL-3.0-only) AND Apache-2.0",
            "MIT OR GPL-2.0-only WITH Classpath-exception-2.0",
        ];
        let denied = [
            "Unicode-3.0",
            "MIT trailing",
            "MIT AND GPL-3.0-only",
            "(MIT",
            "MIT OR",
            "MIT OR (GPL-3.0-only",
            "MIT WITH",
            "MIT OR )",
            "MIT OR GPL-2.0-only WITH OR",
            "GPL-3.0-only",
            "",
        ];
        for expression in allowed {
            assert!(license_allowed(expression), "{expression}");
        }
        for expression in denied {
            assert!(!license_allowed(expression), "{expression}");
        }
    }

    #[test]
    fn raw_gpl_text_and_feed_headers_are_distinct() {
        let raw = parse_document(b"GNU GENERAL PUBLIC LICENSE\nVersion 3\n");
        assert_eq!(raw.field("license"), Some("GPL-3.0-only"));
        let feed = parse_document(
            b"knobler-feed v1\nlicense: Apache-2.0\ncommit: abc\n---\nGNU GENERAL PUBLIC LICENSE\n",
        );
        assert_eq!(feed.field("license"), Some("Apache-2.0"));
        assert_eq!(feed.field("commit"), Some("abc"));
    }

    #[test]
    fn json_registry_and_advisory_ids_are_extracted() {
        let npm = parse_document(br#"{"name":"monaco-editor","version":"0.59.0","license":"MIT"}"#);
        assert_eq!(npm.field("package"), Some("monaco-editor"));
        assert_eq!(npm.field("version"), Some("0.59.0"));
        assert_eq!(npm.field("license"), Some("MIT"));
        let nvd = parse_document(br#"{"cve":{"id":"CVE-2026-10001"},"package":"openai/codex"}"#);
        assert_eq!(nvd.field("cve"), Some("CVE-2026-10001"));
        let ghsa = parse_document(br#"{"ghsaId":"GHSA-abcd-ef12-3456","package":"other"}"#);
        assert_eq!(ghsa.field("ghsa"), Some("GHSA-ABCD-EF12-3456"));
    }

    #[test]
    fn arxiv_atom_title_is_data() {
        let body = br#"<feed><entry><id>http://arxiv.org/abs/2612.00001v1</id><title>Agent notes</title><summary>A summary.</summary></entry></feed>"#;
        let snap = parse_document(body);
        assert_eq!(snap.field("title"), Some("Agent notes"));
        assert!(snap.field("id").unwrap().contains("2612.00001"));
    }
}

//! Deterministic redaction for recordings: tokens, keys, emails, home paths. The kit never
//! reads provider credentials, but a model can echo a secret, so recordings are scrubbed.

const PREFIXES: &[&str] = &[
    "sk-",
    "sk_",
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "AKIA",
    "AIza",
    "eyJ",
    "ya29.",
    "glpat-",
    "Bearer",
];

fn secret_like(token: &str) -> bool {
    let t = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if t.len() >= 12 && PREFIXES.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    // Long mixed-case alphanumeric blobs with digits look like keys.
    t.len() >= 32
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars().any(|c| c.is_ascii_uppercase())
        && t.chars().any(|c| c.is_ascii_lowercase())
}

fn redact_home(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("/Users/") {
        out.push_str(&rest[..i]);
        out.push_str("/Users/REDACTED");
        let after = &rest[i + "/Users/".len()..];
        rest = after
            .find(|c: char| c == '/' || c == '"' || c.is_whitespace())
            .map_or("", |j| &after[j..]);
    }
    out.push_str(rest);
    out
}

/// Replace secret-like tokens by `[REDACTED]`. Quotes and JSON structure are kept.
pub fn redact(line: &str) -> String {
    let line = redact_home(line);
    let mut out = String::with_capacity(line.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if !token.is_empty() {
            if secret_like(token) || (token.contains('@') && token.contains('.') && token.len() > 5)
            {
                out.push_str("[REDACTED]");
            } else {
                out.push_str(token);
            }
            token.clear();
        }
    };
    for c in line.chars() {
        if c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | ',' | ';' | '(' | ')' | '{' | '}' | '[' | ']' | '<' | '>' | '=' | ':'
            )
        {
            flush(&mut token, &mut out);
            out.push(c);
        } else {
            token.push(c);
        }
    }
    flush(&mut token, &mut out);
    out
}

/// True when a line still holds something `redact` would change.
pub fn is_dirty(line: &str) -> bool {
    redact(line) != line
}

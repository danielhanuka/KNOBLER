//! `.env` parsing, credential-name classification, placeholder filtering,
//! and small dependency-free encoders used to match encoded Keychain secrets.

use std::fs;
use std::io;
use std::path::Path;

const METADATA_SUFFIXES: &[&[u8]] = &[
    b"algo",
    b"algorithm",
    b"allow",
    b"at",
    b"budget",
    b"check",
    b"count",
    b"deny",
    b"desc",
    b"description",
    b"digest",
    b"dir",
    b"dirs",
    b"enabled",
    b"env",
    b"error",
    b"expires",
    b"expiry",
    b"field",
    b"fields",
    b"file",
    b"files",
    b"format",
    b"guard",
    b"hash",
    b"header",
    b"headers",
    b"hint",
    b"id",
    b"ids",
    b"kind",
    b"kinds",
    b"label",
    b"labels",
    b"len",
    b"length",
    b"limit",
    b"list",
    b"message",
    b"mode",
    b"modes",
    b"msg",
    b"name",
    b"names",
    b"path",
    b"paths",
    b"pattern",
    b"patterns",
    b"policy",
    b"prefix",
    b"prompt",
    b"provider",
    b"regex",
    b"required",
    b"reset",
    b"rule",
    b"rules",
    b"scanner",
    b"scope",
    b"signature",
    b"signatures",
    b"since",
    b"size",
    b"source",
    b"state",
    b"status",
    b"store",
    b"suffix",
    b"text",
    b"timeout",
    b"title",
    b"ttl",
    b"type",
    b"types",
    b"until",
    b"uri",
    b"url",
    b"var",
    b"version",
    b"window",
];

const SENSITIVE_KEY_QUALIFIERS: &[&[u8]] = &[
    b"access",
    b"account",
    b"admin",
    b"aes",
    b"anthropic",
    b"api",
    b"apns",
    b"app",
    b"auth",
    b"aws",
    b"azure",
    b"bearer",
    b"bucket",
    b"cdn",
    b"client",
    b"consumer",
    b"database",
    b"db",
    b"decrypt",
    b"decryption",
    b"device",
    b"ecdsa",
    b"ed25519",
    b"encrypt",
    b"encryption",
    b"fcm",
    b"gcp",
    b"google",
    b"gpg",
    b"hmac",
    b"jwt",
    b"kms",
    b"license",
    b"mail",
    b"master",
    b"oauth",
    b"openai",
    b"pair",
    b"pairing",
    b"pgp",
    b"priv",
    b"private",
    b"push",
    b"relay",
    b"root",
    b"rsa",
    b"s3",
    b"secret",
    b"service",
    b"session",
    b"sign",
    b"signing",
    b"smtp",
    b"ssh",
    b"ssl",
    b"storage",
    b"stripe",
    b"tls",
    b"vault",
    b"webhook",
];

const NON_SECRET_KEY_QUALIFIERS: &[&[u8]] = &[
    b"cache", b"foreign", b"hash", b"hot", b"index", b"lookup", b"map", b"meta", b"primary",
    b"pub", b"public", b"short", b"sort",
];

const NON_SECRET_TOKEN_QUALIFIERS: &[&[u8]] = &[
    b"ast",
    b"cancel",
    b"cancellation",
    b"continuation",
    b"current",
    b"cursor",
    b"eof",
    b"first",
    b"last",
    b"lex",
    b"lexer",
    b"next",
    b"page",
    b"parse",
    b"parser",
    b"prev",
    b"syntax",
];

const PASS_QUALIFIERS: &[&[u8]] = &[
    b"admin",
    b"app",
    b"auth",
    b"client",
    b"database",
    b"db",
    b"ftp",
    b"imap",
    b"ldap",
    b"mail",
    b"mongo",
    b"mysql",
    b"pg",
    b"postgres",
    b"proxy",
    b"redis",
    b"root",
    b"service",
    b"smtp",
    b"ssh",
    b"user",
    b"vault",
];

const BENIGN_ENV_SCALARS: &[&str] = &[
    "true",
    "false",
    "yes",
    "no",
    "on",
    "off",
    "null",
    "none",
    "localhost",
    "127.0.0.1",
    "0.0.0.0",
    "::1",
    "development",
    "production",
    "staging",
    "testing",
    "test",
    "local",
    "debug",
    "info",
    "warn",
    "warning",
    "error",
    "trace",
    "utf-8",
    "utf8",
];

const PLACEHOLDER_FRAGMENTS: &[&[u8]] = &[
    b"example",
    b"placeholder",
    b"changeme",
    b"change_me",
    b"change-me",
    b"your_api",
    b"your-api",
    b"your_secret",
    b"your-secret",
    b"your_token",
    b"your-token",
    b"your_password",
    b"your-password",
    b"replace_me",
    b"replace-me",
    b"insert_",
    b"insert-",
    b"dummy",
    b"redacted",
    b"sample_",
    b"sample-",
    b"xxxxxxxx",
    b"00000000",
    b"11111111",
    b"aaaaaaaa",
    b"abcdefgh",
];

/// Returns true if `key` is a credential-like identifier (snake_case, kebab-case,
/// camelCase, PascalCase, or SCREAMING_SNAKE_CASE), using zero heap allocations.
pub(crate) fn is_credential_name(key: &[u8]) -> bool {
    if key.is_empty() || key.len() > 64 {
        return false;
    }
    let mut words = [[0u8; 32]; 12];
    let mut lengths = [0usize; 12];
    let mut count = 0usize;
    let mut cur_len = 0usize;

    for (idx, &b) in key.iter().enumerate() {
        if matches!(b, b'_' | b'-' | b'.' | b'/') {
            if cur_len > 0 && count < 12 {
                lengths[count] = cur_len;
                count += 1;
            }
            cur_len = 0;
            continue;
        }
        if !b.is_ascii_alphanumeric() {
            return false;
        }
        if cur_len > 0 && b.is_ascii_uppercase() {
            let prev = key[idx - 1];
            let next_is_lower = idx + 1 < key.len() && key[idx + 1].is_ascii_lowercase();
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_is_lower)
            {
                if count < 12 {
                    lengths[count] = cur_len;
                    count += 1;
                }
                cur_len = 0;
            }
        }
        if count < 12 && cur_len < 32 {
            words[count][cur_len] = b.to_ascii_lowercase();
            cur_len += 1;
        }
    }
    if cur_len > 0 && count < 12 {
        lengths[count] = cur_len;
        count += 1;
    }
    if count == 0 {
        return false;
    }

    let last = &words[count - 1][..lengths[count - 1]];
    if count >= 2 && METADATA_SUFFIXES.contains(&last) {
        return false;
    }

    if last == b"token" {
        if count >= 2 {
            let prev = &words[count - 2][..lengths[count - 2]];
            if NON_SECRET_TOKEN_QUALIFIERS.contains(&prev) {
                return false;
            }
        }
        return true;
    }

    if matches!(
        last,
        b"secret"
            | b"password"
            | b"passwd"
            | b"passphrase"
            | b"pwd"
            | b"apikey"
            | b"jwt"
            | b"bearer"
            | b"credential"
            | b"credentials"
            | b"authorization"
            | b"dsn"
            | b"cookie"
            | b"pat"
    ) {
        return true;
    }

    if last == b"pass" && count >= 2 {
        let prev = &words[count - 2][..lengths[count - 2]];
        if PASS_QUALIFIERS.contains(&prev) {
            return true;
        }
    }

    if last == b"key" && count >= 2 {
        let mut has_sensitive = false;
        for idx in 0..count - 1 {
            let part = &words[idx][..lengths[idx]];
            if NON_SECRET_KEY_QUALIFIERS.contains(&part) {
                return false;
            }
            if SENSITIVE_KEY_QUALIFIERS.contains(&part) {
                has_sensitive = true;
            }
        }
        if has_sensitive {
            return true;
        }
    }

    for idx in 0..count - 1 {
        let part = &words[idx][..lengths[idx]];
        if matches!(
            part,
            b"secret" | b"password" | b"passwd" | b"passphrase" | b"apikey" | b"credential"
        ) {
            return true;
        }
    }

    false
}

/// Returns true if `value` is an obvious non-secret placeholder.
pub(crate) fn is_placeholder(value: &[u8]) -> bool {
    if value.is_empty() {
        return true;
    }
    let mut lower = [0u8; 256];
    let n = value.len().min(lower.len());
    for (dst, &src) in lower[..n].iter_mut().zip(&value[..n]) {
        *dst = src.to_ascii_lowercase();
    }
    let slice = &lower[..n];
    if matches!(
        slice,
        b"password"
            | b"pass"
            | b"secret"
            | b"token"
            | b"apikey"
            | b"api_key"
            | b"none"
            | b"null"
            | b"undefined"
            | b"true"
            | b"false"
            | b"localhost"
            | b"todo"
            | b"fixme"
    ) {
        return true;
    }
    PLACEHOLDER_FRAGMENTS
        .iter()
        .any(|frag| contains_subslice(slice, frag))
}

pub(crate) fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Parse a `.env` file on disk into `(key, value)` pairs eligible for secret scanning.
pub(crate) fn parse_env_file(path: &Path) -> io::Result<Vec<(String, String)>> {
    let content = fs::read_to_string(path)?;
    Ok(parse_env_str(&content))
}

/// Parse `.env` text into `(key, value)` pairs eligible for secret scanning.
pub(crate) fn parse_env_str(content: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let mut line = raw_line.trim_start_matches([' ', '\t', '\r']);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("export ")
            .or_else(|| line.strip_prefix("export\t"))
        {
            line = rest.trim_start_matches([' ', '\t']);
        }
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if !is_valid_env_key(key) {
            continue;
        }
        let val = parse_env_value(raw_val.trim_start_matches([' ', '\t']));
        if is_registerable_env_value(key, &val) {
            out.push((key.to_owned(), val));
        }
    }
    out
}

pub(crate) fn is_registerable_env_value(key: &str, value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if (value.starts_with("${") && value.ends_with('}'))
        || (value.starts_with('<') && value.ends_with('>'))
        || value.starts_with("[REDACTED:")
    {
        return false;
    }
    let sensitive_key = is_credential_name(key.as_bytes());
    let min_len = if sensitive_key { 4 } else { 6 };
    if value.len() < min_len {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if BENIGN_ENV_SCALARS.contains(&lower.as_str()) {
        return false;
    }
    if !sensitive_key && value.len() <= 6 && value.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    true
}

fn is_valid_env_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return false;
    }
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return false;
    }
    bytes[1..]
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn parse_env_value(raw: &str) -> String {
    let trimmed = raw.trim_end_matches('\r');
    if let Some(rest) = trimmed.strip_prefix('"') {
        let mut out = String::with_capacity(rest.len());
        let mut chars = rest.chars();
        while let Some(ch) = chars.next() {
            if ch == '"' {
                break;
            }
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => break,
                }
            } else {
                out.push(ch);
            }
        }
        return out;
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        return match rest.find('\'') {
            Some(end) => rest[..end].to_owned(),
            None => rest.to_owned(),
        };
    }
    // Unquoted value: strip inline comment preceded by horizontal whitespace.
    let bytes = trimmed.as_bytes();
    let mut end = bytes.len();
    for i in 1..bytes.len() {
        if bytes[i] == b'#' && matches!(bytes[i - 1], b' ' | b'\t') {
            end = i - 1;
            break;
        }
    }
    trimmed[..end].trim_end_matches([' ', '\t']).to_owned()
}

/// Standard Base64 without `=` padding, for matching encoded Keychain secrets.
pub(crate) fn base64_unpadded(input: &[u8]) -> String {
    encode_base64(
        input,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
    )
}

/// URL-safe Base64 without `=` padding, for matching encoded Keychain secrets.
pub(crate) fn base64_url_unpadded(input: &[u8]) -> String {
    encode_base64(
        input,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
    )
}

fn encode_base64(input: &[u8], table: &[u8; 64]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let chunks = input.chunks_exact(3);
    let rem = chunks.remainder();
    for c in chunks {
        let n = ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | (c[2] as u32);
        out.push(table[((n >> 18) & 63) as usize] as char);
        out.push(table[((n >> 12) & 63) as usize] as char);
        out.push(table[((n >> 6) & 63) as usize] as char);
        out.push(table[(n & 63) as usize] as char);
    }
    match rem {
        [a] => {
            let n = (*a as u32) << 16;
            out.push(table[((n >> 18) & 63) as usize] as char);
            out.push(table[((n >> 12) & 63) as usize] as char);
        }
        [a, b] => {
            let n = ((*a as u32) << 16) | ((*b as u32) << 8);
            out.push(table[((n >> 18) & 63) as usize] as char);
            out.push(table[((n >> 12) & 63) as usize] as char);
            out.push(table[((n >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

/// RFC 3986 percent-encoding for matching URL-encoded Keychain secrets.
pub(crate) fn percent_encode(input: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

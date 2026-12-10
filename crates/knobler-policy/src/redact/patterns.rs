//! Deterministic, linear-time byte scanners for private keys, known token
//! formats, URL/header credentials, and high-entropy secrets near credential names.

use super::env::{contains_subslice, is_credential_name, is_placeholder};
use super::{FindingKind, RawHit};

const MAX_PEM_BLOCK: usize = 64 * 1024;
const MAX_TRUNCATED_PEM: usize = 16 * 1024;
const MAX_CREDENTIAL_VALUE: usize = 256;

/// Precomputed 65,536-bit 2-byte prefix bitset for known token, private key,
/// URL credential, and authorization header prefixes.
pub(crate) struct PatternTable {
    pair_bits: Box<[u64; 1024]>,
}

impl PatternTable {
    pub(crate) fn new() -> Self {
        let mut bits = Box::new([0u64; 1024]);
        let prefixes: &[[u8; 2]] = &[
            *b"--", // PEM private keys
            *b"Pu", // PuTTY private keys
            *b"sk", // OpenAI, Anthropic, Stripe
            *b"rk", // Stripe restricted keys
            *b"wh", // Stripe webhook secrets
            *b"gh", // GitHub classic tokens
            *b"gi", // GitHub fine-grained PATs
            *b"gl", // GitLab tokens
            *b"AK", // AWS AKIA
            *b"AS", // AWS ASIA
            *b"AI", // AWS AIDA/AIPA, Google AIza
            *b"AR", // AWS AROA
            *b"AN", // AWS ANPA/ANVA
            *b"GO", // Google OAuth GOCSPX-
            *b"xo", // Slack xox*
            *b"xa", // Slack xapp-
            *b"np", // npm_
            *b"py", // pypi-AgE
            *b"hf", // Hugging Face hf_
            *b"SG", // SendGrid SG.
            *b"do", // DigitalOcean dop_v1_ / doo_v1_ / dor_v1_
            *b"da", // Databricks dapi
            *b"li", // Linear lin_api_
            *b"sb", // Supabase sbp_
            *b"hv", // HashiCorp Vault hvs.
            *b"ru", // RubyGems rubygems_
            *b"sh", // Shopify shpat_/shpca_/shppa_/shpss_
            *b"sq", // Square sq0atp-/sq0csp-
            *b"PM", // Postman PMAK-
            *b"AG", // age AGE-SECRET-KEY-1
            *b"ey", // JWT eyJ...
            *b":/", // URL userinfo credentials
            *b"Be", // Bearer
            *b"be", // bearer
            *b"BE", // BEARER
            *b"Ba", // Basic
            *b"ba", // basic
            *b"BA", // BASIC
        ];
        for &[a, b] in prefixes {
            let pair = ((a as usize) << 8) | (b as usize);
            bits[pair >> 6] |= 1u64 << (pair & 63);
        }
        Self { pair_bits: bits }
    }

    #[inline(always)]
    pub(crate) fn has_pair(&self, pair: usize) -> bool {
        (self.pair_bits[pair >> 6] & (1u64 << (pair & 63))) != 0
    }
}

/// Attempt to match a private key, known token, URL credential, or auth header at `i`.
/// Returns `Some(advance_to)` when a large block (like PEM) should skip internal rescanning.
pub(crate) fn match_pattern_at(input: &[u8], i: usize, hits: &mut Vec<RawHit>) -> Option<usize> {
    let tail = &input[i..];
    match tail[0] {
        b'-' => {
            if let Some(end) = match_pem_private_key(input, i) {
                hits.push(RawHit {
                    start: i,
                    end,
                    kind: FindingKind::PrivateKey,
                    rule_id: "private-key",
                });
                return Some(end);
            }
        }
        b'P' => {
            if let Some(end) = match_putty_private_key(input, i) {
                hits.push(RawHit {
                    start: i,
                    end,
                    kind: FindingKind::PrivateKey,
                    rule_id: "private-key",
                });
                return Some(end);
            }
            if is_left_boundary(input, i) && tail.starts_with(b"PMAK-") {
                let end = take_while(input, i + 5, is_alnum_dash);
                if end - (i + 5) >= 20 {
                    push_token(hits, i, end, "postman-key");
                }
            }
        }
        b's' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if tail.starts_with(b"sk-ant-") {
                let end = take_while(input, i + 7, is_token_char);
                if end - (i + 7) >= 20 {
                    push_token(hits, i, end, "anthropic-key");
                }
            } else if let Some(prefix_len) = strip_any_prefix(
                tail,
                &[
                    b"sk-proj-",
                    b"sk-svcacct-",
                    b"sk-admin-",
                    b"sk-live-",
                    b"sk-test-",
                ],
            ) {
                let end = take_while(input, i + prefix_len, is_token_char);
                if end - (i + prefix_len) >= 20 {
                    push_token(hits, i, end, "openai-key");
                }
            } else if tail.starts_with(b"sk-") {
                let end = take_while(input, i + 3, is_token_char);
                let body = &input[i + 3..end];
                if body.len() >= 20
                    && ((body.iter().any(u8::is_ascii_digit)
                        && body.iter().any(u8::is_ascii_alphabetic))
                        || (body.len() >= 40 && body.iter().all(u8::is_ascii_alphanumeric)))
                {
                    push_token(hits, i, end, "openai-key");
                }
            } else if let Some(prefix_len) = strip_any_prefix(tail, &[b"sk_live_", b"sk_test_"]) {
                let end = take_while(input, i + prefix_len, is_alnum);
                if end - (i + prefix_len) >= 16 {
                    push_token(hits, i, end, "stripe-key");
                }
            } else if tail.starts_with(b"sbp_") {
                let end = take_while(input, i + 4, is_hex);
                if end - (i + 4) >= 32 {
                    push_token(hits, i, end, "supabase-token");
                }
            } else if let Some(prefix_len) =
                strip_any_prefix(tail, &[b"shpat_", b"shpca_", b"shppa_", b"shpss_"])
            {
                let end = take_while(input, i + prefix_len, is_hex);
                if end - (i + prefix_len) >= 32 {
                    push_token(hits, i, end, "shopify-token");
                }
            } else if let Some(prefix_len) = strip_any_prefix(tail, &[b"sq0atp-", b"sq0csp-"]) {
                let end = take_while(input, i + prefix_len, is_token_char);
                if end - (i + prefix_len) >= 20 {
                    push_token(hits, i, end, "square-token");
                }
            }
        }
        b'r' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if let Some(prefix_len) = strip_any_prefix(tail, &[b"rk_live_", b"rk_test_"]) {
                let end = take_while(input, i + prefix_len, is_alnum);
                if end - (i + prefix_len) >= 16 {
                    push_token(hits, i, end, "stripe-key");
                }
            } else if tail.starts_with(b"rubygems_") {
                let end = take_while(input, i + 9, is_hex);
                if end - (i + 9) >= 32 {
                    push_token(hits, i, end, "rubygems-key");
                }
            }
        }
        b'w' => {
            if is_left_boundary(input, i) && tail.starts_with(b"whsec_") {
                let end = take_while(input, i + 6, is_alnum);
                if end - (i + 6) >= 16 {
                    push_token(hits, i, end, "stripe-key");
                }
            }
        }
        b'g' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if let Some(prefix_len) =
                strip_any_prefix(tail, &[b"ghp_", b"gho_", b"ghu_", b"ghs_", b"ghr_"])
            {
                let end = take_while(input, i + prefix_len, is_alnum);
                if end - (i + prefix_len) >= 30 {
                    push_token(hits, i, end, "github-token");
                }
            } else if tail.starts_with(b"github_pat_") {
                let end = take_while(input, i + 11, is_alnum_underscore);
                if end - (i + 11) >= 22 {
                    push_token(hits, i, end, "github-token");
                }
            } else if let Some(prefix_len) =
                strip_any_prefix(tail, &[b"glpat-", b"gloas-", b"glrt-", b"gldt-"])
            {
                let end = take_while(input, i + prefix_len, is_token_char);
                if end - (i + prefix_len) >= 18 {
                    push_token(hits, i, end, "gitlab-token");
                }
            }
        }
        b'A' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if tail.starts_with(b"AIza") {
                if i + 39 <= input.len()
                    && input[i + 4..i + 39].iter().all(|&b| is_token_char(b))
                    && is_right_boundary(input, i + 39)
                {
                    push_token(hits, i, i + 39, "google-api-key");
                }
            } else if tail.starts_with(b"AGE-SECRET-KEY-1") {
                let end = take_while(input, i + 16, is_upper_alnum);
                if end - (i + 16) >= 40 {
                    push_token(hits, i, end, "age-secret-key");
                }
            } else if strip_any_prefix(
                tail,
                &[
                    b"AKIA", b"ASIA", b"AIDA", b"AROA", b"AIPA", b"ANPA", b"ANVA",
                ],
            )
            .is_some()
                && i + 20 <= input.len()
                && input[i + 4..i + 20].iter().all(|&b| is_upper_alnum(b))
                && is_right_boundary(input, i + 20)
            {
                push_token(hits, i, i + 20, "aws-access-key");
            }
        }
        b'G' => {
            if is_left_boundary(input, i) && tail.starts_with(b"GOCSPX-") {
                let end = take_while(input, i + 7, is_token_char);
                if end - (i + 7) >= 20 {
                    push_token(hits, i, end, "google-oauth-secret");
                }
            }
        }
        b'x' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if let Some(prefix_len) = strip_any_prefix(
                tail,
                &[
                    b"xoxb-", b"xoxp-", b"xoxa-", b"xoxr-", b"xoxs-", b"xapp-",
                ],
            ) {
                let end = take_while(input, i + prefix_len, is_alnum_dash);
                if end - (i + prefix_len) >= 16 {
                    push_token(hits, i, end, "slack-token");
                }
            }
        }
        b'n' => {
            if is_left_boundary(input, i) && tail.starts_with(b"npm_") {
                let end = take_while(input, i + 4, is_alnum);
                if end - (i + 4) >= 30 {
                    push_token(hits, i, end, "npm-token");
                }
            }
        }
        b'p' => {
            if is_left_boundary(input, i) && tail.starts_with(b"pypi-AgE") {
                let end = take_while(input, i + 8, is_token_char);
                if end - (i + 8) >= 30 {
                    push_token(hits, i, end, "pypi-token");
                }
            }
        }
        b'h' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if tail.starts_with(b"hf_") {
                let end = take_while(input, i + 3, is_alnum);
                if end - (i + 3) >= 28 {
                    push_token(hits, i, end, "huggingface-token");
                }
            } else if tail.starts_with(b"hvs.") {
                let end = take_while(input, i + 4, is_token_char);
                if end - (i + 4) >= 20 {
                    push_token(hits, i, end, "vault-token");
                }
            }
        }
        b'S' => {
            if is_left_boundary(input, i) && tail.starts_with(b"SG.") {
                let seg1_end = take_while(input, i + 3, is_token_char);
                if seg1_end - (i + 3) >= 16
                    && seg1_end < input.len()
                    && input[seg1_end] == b'.'
                {
                    let seg2_end = take_while(input, seg1_end + 1, is_token_char);
                    if seg2_end - (seg1_end + 1) >= 16 {
                        push_token(hits, i, seg2_end, "sendgrid-key");
                    }
                }
            }
        }
        b'd' => {
            if !is_left_boundary(input, i) {
                return None;
            }
            if let Some(prefix_len) =
                strip_any_prefix(tail, &[b"dop_v1_", b"doo_v1_", b"dor_v1_"])
            {
                let end = take_while(input, i + prefix_len, is_hex);
                if end - (i + prefix_len) >= 40 {
                    push_token(hits, i, end, "digitalocean-token");
                }
            } else if tail.starts_with(b"dapi")
                && i + 36 <= input.len()
                && input[i + 4..i + 36].iter().all(|&b| is_hex(b))
                && is_right_boundary(input, i + 36)
            {
                push_token(hits, i, i + 36, "databricks-token");
            }
        }
        b'l' => {
            if is_left_boundary(input, i) && tail.starts_with(b"lin_api_") {
                let end = take_while(input, i + 8, is_alnum);
                if end - (i + 8) >= 28 {
                    push_token(hits, i, end, "linear-key");
                }
            }
        }
        b'e' => {
            if let Some(end) = match_jwt(input, i) {
                push_token(hits, i, end, "jwt");
            }
        }
        b':' => {
            if let Some((start, end)) = match_url_credentials(input, i) {
                push_token(hits, start, end, "url-credentials");
            }
        }
        b'B' | b'b' => {
            if let Some((start, end)) = match_auth_header_token(input, i) {
                push_token(hits, start, end, "auth-header-token");
            }
        }
        _ => {}
    }
    None
}

/// Scan around a `=` or `:` separator for a high-entropy value assigned to a
/// credential-like key name.
pub(crate) fn match_credential_assignment(input: &[u8], sep: usize, hits: &mut Vec<RawHit>) {
    let len = input.len();
    let val_start_after_sep = match input[sep] {
        b':' => {
            if sep > 0 && input[sep - 1] == b':' {
                return;
            }
            if sep + 1 < len && (input[sep + 1] == b':' || input[sep + 1] == b'/') {
                return;
            }
            if sep + 1 < len && input[sep + 1] == b'=' {
                sep + 2
            } else {
                sep + 1
            }
        }
        b'=' => {
            if sep > 0 && matches!(input[sep - 1], b'!' | b'<' | b'>' | b'=' | b':') {
                return;
            }
            if sep + 1 < len && input[sep + 1] == b'=' {
                return;
            }
            if sep + 1 < len && input[sep + 1] == b'>' {
                sep + 2
            } else {
                sep + 1
            }
        }
        _ => return,
    };

    // Extract key immediately preceding `sep`.
    let mut k_end = sep;
    while k_end > 0 && matches!(input[k_end - 1], b' ' | b'\t') {
        k_end -= 1;
    }
    if k_end > 0 && input[k_end - 1] == b']' {
        k_end -= 1;
    }
    if k_end > 0 && matches!(input[k_end - 1], b'"' | b'\'' | b'`') {
        k_end -= 1;
    }
    let min_k = k_end.saturating_sub(64);
    let mut k_start = k_end;
    while k_start > min_k
        && (input[k_start - 1].is_ascii_alphanumeric()
            || matches!(input[k_start - 1], b'_' | b'-' | b'.'))
    {
        k_start -= 1;
    }
    let key = &input[k_start..k_end];
    if !is_credential_name(key) {
        return;
    }

    // Extract value immediately following separator.
    let mut pos = val_start_after_sep;
    while pos < len && matches!(input[pos], b' ' | b'\t') {
        pos += 1;
    }
    if pos >= len {
        return;
    }

    let (v_start, v_end) = if matches!(input[pos], b'"' | b'\'' | b'`') {
        let quote = input[pos];
        let start = pos + 1;
        let max_end = (start + MAX_CREDENTIAL_VALUE).min(len);
        let mut end = start;
        let mut escaped = false;
        let mut closed = false;
        while end < max_end {
            let b = input[end];
            if b == b'\n' || b == b'\r' {
                break;
            }
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == quote {
                closed = true;
                break;
            }
            end += 1;
        }
        if !closed {
            return;
        }
        (start, end)
    } else {
        if matches!(
            input[pos],
            b'[' | b'{' | b'(' | b'<' | b'$' | b'&' | b'*' | b'\n' | b'\r'
        ) {
            return;
        }
        let start = pos;
        let max_end = (start + MAX_CREDENTIAL_VALUE).min(len);
        let mut end = start;
        while end < max_end && is_unquoted_value_byte(input[end]) {
            end += 1;
        }
        while end > start && matches!(input[end - 1], b'.' | b':' | b',' | b';') {
            end -= 1;
        }
        (start, end)
    };

    let val = &input[v_start..v_end];
    if is_high_entropy_secret(val) {
        hits.push(RawHit {
            start: v_start,
            end: v_end,
            kind: FindingKind::HighEntropyCredential,
            rule_id: "high-entropy-credential",
        });
    }
}

fn push_token(hits: &mut Vec<RawHit>, start: usize, end: usize, rule_id: &'static str) {
    hits.push(RawHit {
        start,
        end,
        kind: FindingKind::KnownToken,
        rule_id,
    });
}

fn match_pem_private_key(input: &[u8], start: usize) -> Option<usize> {
    let tail = &input[start..];
    if !tail.starts_with(b"-----BEGIN ") {
        return None;
    }
    let header_limit = (start + 80).min(input.len());
    let header_slice = &input[start + 11..header_limit];
    let dashes_rel = find_subslice(header_slice, b"-----")?;
    let label = &header_slice[..dashes_rel];
    if label.is_empty()
        || !contains_subslice(label, b"PRIVATE KEY")
        || !label
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b' ' | b'-'))
    {
        return None;
    }
    let body_start = start + 11 + dashes_rel + 5;
    let search_end = (start + MAX_PEM_BLOCK).min(input.len());
    let body = &input[body_start..search_end];

    // Look for matching `-----END <label>-----`.
    let mut marker = [0u8; 96];
    let marker_len = 9 + label.len() + 5;
    if marker_len <= marker.len() {
        marker[..9].copy_from_slice(b"-----END ");
        marker[9..9 + label.len()].copy_from_slice(label);
        marker[9 + label.len()..marker_len].copy_from_slice(b"-----");
        if let Some(rel) = find_subslice(body, &marker[..marker_len]) {
            return Some(body_start + rel + marker_len);
        }
    }

    // Truncated PEM key without footer: redact contiguous PEM body lines.
    let trunc_end = (start + MAX_TRUNCATED_PEM).min(input.len());
    let mut pos = body_start;
    if pos < trunc_end && input[pos] == b'\r' {
        pos += 1;
    }
    if pos < trunc_end && input[pos] == b'\n' {
        pos += 1;
    }
    while pos < trunc_end {
        let line_start = pos;
        while pos < trunc_end && input[pos] != b'\n' {
            pos += 1;
        }
        let line_end = if pos > line_start && input[pos - 1] == b'\r' {
            pos - 1
        } else {
            pos
        };
        let line = &input[line_start..line_end];
        if line.is_empty() {
            return Some(line_start);
        }
        let is_pem_line = line.starts_with(b"Proc-Type:")
            || line.starts_with(b"DEK-Info:")
            || line.starts_with(b"Version:")
            || line.starts_with(b"Comment:")
            || line
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b' '));
        if !is_pem_line {
            return Some(line_start);
        }
        if pos < trunc_end && input[pos] == b'\n' {
            pos += 1;
        }
    }
    Some(pos)
}

fn match_putty_private_key(input: &[u8], start: usize) -> Option<usize> {
    let rest = &input[start..];
    // A real header is `PuTTY-User-Key-File-<digit>: <algorithm>`.
    if !rest.starts_with(b"PuTTY-User-Key-File-")
        || rest.len() < 23
        || !rest[20].is_ascii_digit()
        || &rest[21..23] != b": "
    {
        return None;
    }
    let limit = (start + MAX_TRUNCATED_PEM).min(input.len());
    if let Some(rel) = find_subslice(&input[start..limit], b"Private-MAC:") {
        let mut end = start + rel + 12;
        while end < limit && input[end] != b'\n' && input[end] != b'\r' {
            end += 1;
        }
        return Some(end);
    }
    let mut end = start + 20;
    while end < limit && input[end] != b'\n' && input[end] != b'\r' {
        end += 1;
    }
    Some(end)
}

fn match_jwt(input: &[u8], start: usize) -> Option<usize> {
    if !is_left_boundary(input, start) || !input[start..].starts_with(b"eyJ") {
        return None;
    }
    let seg1_end = take_while(input, start, is_token_char);
    if seg1_end - start < 13 || seg1_end + 4 >= input.len() {
        return None;
    }
    if &input[seg1_end..seg1_end + 4] != b".eyJ" {
        return None;
    }
    let seg2_start = seg1_end + 1;
    let seg2_end = take_while(input, seg2_start, is_token_char);
    if seg2_end - seg2_start < 13 || seg2_end >= input.len() || input[seg2_end] != b'.' {
        return None;
    }
    let seg3_start = seg2_end + 1;
    let seg3_end = take_while(input, seg3_start, is_token_char);
    if seg3_end - seg3_start < 16 {
        return None;
    }
    Some(seg3_end)
}

fn match_url_credentials(input: &[u8], colon: usize) -> Option<(usize, usize)> {
    if !input[colon..].starts_with(b"://") {
        return None;
    }
    const SCHEMES: &[&[u8]] = &[
        b"http",
        b"https",
        b"postgres",
        b"postgresql",
        b"mysql",
        b"mongodb",
        b"mongodb+srv",
        b"redis",
        b"rediss",
        b"amqp",
        b"amqps",
        b"ftp",
        b"ftps",
        b"sftp",
        b"smtp",
        b"smtps",
        b"ldap",
        b"ldaps",
    ];
    let min_s = colon.saturating_sub(16);
    let mut s_start = colon;
    while s_start > min_s
        && (input[s_start - 1].is_ascii_alphanumeric()
            || matches!(input[s_start - 1], b'+' | b'-' | b'.'))
    {
        s_start -= 1;
    }
    let scheme_raw = &input[s_start..colon];
    if scheme_raw.is_empty() || scheme_raw.len() > 16 {
        return None;
    }
    let mut scheme_lower = [0u8; 16];
    for (idx, &b) in scheme_raw.iter().enumerate() {
        scheme_lower[idx] = b.to_ascii_lowercase();
    }
    if !SCHEMES.contains(&&scheme_lower[..scheme_raw.len()]) {
        return None;
    }

    let auth_start = colon + 3;
    let max_end = (auth_start + 256).min(input.len());
    let mut auth_end = auth_start;
    while auth_end < max_end {
        let b = input[auth_end];
        if b.is_ascii_whitespace()
            || matches!(
                b,
                b'/' | b'?' | b'#' | b'"' | b'\'' | b'`' | b'<' | b'>' | b')' | b']' | b'}' | b',' | b';'
            )
        {
            break;
        }
        auth_end += 1;
    }
    let authority = &input[auth_start..auth_end];
    let at_rel = authority.iter().rposition(|&b| b == b'@')?;
    let userinfo = &authority[..at_rel];
    let pass_colon = userinfo.iter().position(|&b| b == b':')?;
    let user = &userinfo[..pass_colon];
    let pass = &userinfo[pass_colon + 1..];
    if user.is_empty()
        || pass.len() < 6
        || pass.starts_with(b"[REDACTED:")
        || pass.starts_with(b"$")
        || pass.starts_with(b"<")
        || pass.starts_with(b"{")
        || is_placeholder(pass)
    {
        return None;
    }
    let pass_start = auth_start + pass_colon + 1;
    let pass_end = auth_start + at_rel;
    Some((pass_start, pass_end))
}

fn match_auth_header_token(input: &[u8], start: usize) -> Option<(usize, usize)> {
    if !is_left_boundary(input, start) {
        return None;
    }
    let tail = &input[start..];
    let (prefix_len, is_basic) = if tail.len() >= 7
        && tail[..6].eq_ignore_ascii_case(b"bearer")
        && tail[6] == b' '
    {
        (7, false)
    } else if tail.len() >= 6 && tail[..5].eq_ignore_ascii_case(b"basic") && tail[5] == b' ' {
        (6, true)
    } else {
        return None;
    };

    let mut tok_start = start + prefix_len;
    while tok_start < input.len() && input[tok_start] == b' ' {
        tok_start += 1;
    }
    let tok_end = take_while(input, tok_start, is_auth_token_byte);
    let token = &input[tok_start..tok_end];
    let min_len = if is_basic { 12 } else { 16 };
    if token.len() < min_len
        || token.len() > 2048
        || token.starts_with(b"[REDACTED:")
        || is_placeholder(token)
    {
        return None;
    }

    let near_auth_header = {
        let lookback_start = start.saturating_sub(32);
        let prefix = &input[lookback_start..start];
        let mut lower = [0u8; 32];
        let n = prefix.len();
        for (dst, &src) in lower[..n].iter_mut().zip(prefix) {
            *dst = src.to_ascii_lowercase();
        }
        contains_subslice(&lower[..n], b"authorization")
    };

    if is_basic {
        // Basic auth value must be valid base64, not a plain lowercase English word,
        // and either follow an Authorization header or exhibit base64/mixed-case structure.
        if !token
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        {
            return None;
        }
        let has_upper = token.iter().any(u8::is_ascii_uppercase);
        let has_digit = token.iter().any(u8::is_ascii_digit);
        let has_b64_sym = token.iter().any(|b| matches!(b, b'+' | b'/' | b'='));
        if !near_auth_header && !has_b64_sym && !(has_upper && has_digit) {
            return None;
        }
        if shannon_entropy(token) < 2.8 {
            return None;
        }
        return Some((tok_start, tok_end));
    }

    let has_digit = token.iter().any(u8::is_ascii_digit);
    let has_token_sym = token
        .iter()
        .any(|b| matches!(b, b'.' | b'+' | b'/' | b'='));
    let entropy = shannon_entropy(token);
    if (near_auth_header && entropy >= 2.8)
        || ((has_digit || has_token_sym) && entropy >= 3.2)
        || (token.len() >= 24 && entropy >= 3.8)
    {
        Some((tok_start, tok_end))
    } else {
        None
    }
}

fn is_high_entropy_secret(val: &[u8]) -> bool {
    let len = val.len();
    if !(12..=MAX_CREDENTIAL_VALUE).contains(&len) {
        return false;
    }
    if val.starts_with(b"[REDACTED:")
        || contains_subslice(val, b"[REDACTED:")
        || looks_like_non_secret(val)
        || is_placeholder(val)
    {
        return false;
    }

    let mut has_lower = false;
    let mut has_upper = false;
    let mut has_digit = false;
    let mut has_symbol = false;
    let mut has_b64_sym = false;
    let mut all_hex = true;
    let mut camel_transitions = 0usize;

    for (idx, &b) in val.iter().enumerate() {
        if !b.is_ascii_hexdigit() {
            all_hex = false;
        }
        if b.is_ascii_lowercase() {
            has_lower = true;
        } else if b.is_ascii_uppercase() {
            has_upper = true;
            if idx > 0 && val[idx - 1].is_ascii_lowercase() {
                camel_transitions += 1;
            }
        } else if b.is_ascii_digit() {
            has_digit = true;
        } else {
            has_symbol = true;
            if matches!(b, b'+' | b'/' | b'=') {
                has_b64_sym = true;
            }
        }
    }

    let entropy = shannon_entropy(val);

    // Pure hex secret (e.g. 32+ char hex API secret or HMAC key).
    if all_hex {
        return len >= 32 && has_digit && (has_lower || has_upper) && entropy >= 3.2;
    }

    let classes =
        usize::from(has_lower) + usize::from(has_upper) + usize::from(has_digit) + usize::from(has_symbol);

    // Compact high-complexity password/secret (12..16 bytes) with >= 3 character classes.
    if len < 16 {
        return classes >= 3 && entropy >= 3.3 && camel_transitions < 2;
    }

    if classes < 2 {
        return false;
    }

    // Without digits or base64 symbols, avoid flagging snake_case/kebab-case/CamelCase identifiers.
    if !has_digit && !has_b64_sym {
        if !(has_lower && has_upper) {
            return len >= 28 && entropy >= 4.2;
        }
        if camel_transitions >= 2 && entropy < 4.2 {
            return false;
        }
    }

    if len >= 24 {
        entropy >= 3.3
    } else {
        entropy >= 3.5
    }
}

fn looks_like_non_secret(val: &[u8]) -> bool {
    if contains_subslice(val, b"://")
        || contains_subslice(val, b"::")
        || val.starts_with(b"/")
        || val.starts_with(b"./")
        || val.starts_with(b"../")
        || val.starts_with(b"~")
        || val.starts_with(b"$")
        || val.starts_with(b"{")
        || val.starts_with(b"<")
        || val.contains(&b' ')
    {
        return true;
    }

    // Reject filesystem-style paths (e.g. `crates/knobler-policy/src/lib.rs`)
    // while still allowing base64 strings containing `/`.
    if val.contains(&b'/') {
        let has_upper = val.iter().any(u8::is_ascii_uppercase);
        let has_digit = val.iter().any(u8::is_ascii_digit);
        let ends_with_ext = val.ends_with(b".rs")
            || val.ends_with(b".py")
            || val.ends_with(b".ts")
            || val.ends_with(b".js")
            || val.ends_with(b".md")
            || val.ends_with(b".json")
            || val.ends_with(b".toml")
            || val.ends_with(b".yaml")
            || val.ends_with(b".yml")
            || val.ends_with(b".txt")
            || val.ends_with(b".sh")
            || val.ends_with(b".swift")
            || val.ends_with(b".sqlite3");
        if ends_with_ext || (!has_upper && !has_digit) {
            return true;
        }
    }

    // Reject dotted code/domain expressions without digits/uppercase (e.g. `self.secret.as_str`).
    if val.contains(&b'.') {
        let has_upper = val.iter().any(u8::is_ascii_uppercase);
        let has_digit = val.iter().any(u8::is_ascii_digit);
        let has_b64 = val.iter().any(|b| matches!(b, b'+' | b'/' | b'='));
        if !has_upper && !has_digit && !has_b64 {
            return true;
        }
    }

    false
}

/// Exact Shannon entropy in bits per byte, computed with zero heap allocations.
pub(crate) fn shannon_entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0u32; 256];
    for &b in bytes {
        counts[b as usize] += 1;
    }
    let len = bytes.len() as f64;
    let mut entropy = 0.0;
    for count in counts {
        if count > 0 {
            let p = f64::from(count) / len;
            entropy -= p * p.log2();
        }
    }
    entropy
}

#[inline]
fn is_left_boundary(input: &[u8], i: usize) -> bool {
    i == 0 || !is_alnum_underscore(input[i - 1])
}

#[inline]
fn is_right_boundary(input: &[u8], end: usize) -> bool {
    end >= input.len() || !is_alnum_underscore(input[end])
}

#[inline]
fn is_alnum(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

#[inline]
fn is_alnum_underscore(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[inline]
fn is_alnum_dash(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-'
}

#[inline]
fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')
}

#[inline]
fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

#[inline]
fn is_upper_alnum(b: u8) -> bool {
    b.is_ascii_uppercase() || b.is_ascii_digit()
}

#[inline]
fn is_auth_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'+' | b'/' | b'=' | b'-')
}

#[inline]
fn is_unquoted_value_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'+' | b'/' | b'=' | b'_' | b'.' | b':' | b'~' | b'%' | b'!' | b'@' | b'^' | b'*' | b'-' | b'#' | b'$'
        )
}

#[inline]
fn take_while(input: &[u8], mut pos: usize, pred: fn(u8) -> bool) -> usize {
    while pos < input.len() && pred(input[pos]) {
        pos += 1;
    }
    pos
}

fn strip_any_prefix(tail: &[u8], prefixes: &[&[u8]]) -> Option<usize> {
    for prefix in prefixes {
        if tail.starts_with(prefix) {
            return Some(prefix.len());
        }
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

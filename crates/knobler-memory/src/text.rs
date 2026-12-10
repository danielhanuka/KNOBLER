//! Hebrew-aware tokens for the derived full-text index.
//!
//! The index never replaces the original text. It holds three derived
//! columns per memory:
//! - `raw`: the original text, tokenized by SQLite's `unicode61` (baseline only);
//! - `norm`: tokens after [`knobler_store::normalize_search`] (niqqud and
//!   cantillation removed, final letters folded, Unicode normalized) and lowercasing;
//! - `variants`: the same tokens with up to three leading one-letter prefixes
//!   (ו ה ב כ ל מ ש) stripped.

use knobler_store::normalize_search;

/// One-letter Hebrew prefixes (HEBREW_UX.md rule 6).
pub const PREFIXES: [char; 7] = ['ו', 'ה', 'ב', 'כ', 'ל', 'מ', 'ש'];
/// Most prefixes stripped from one word, e.g. וכשה.
const MAX_PREFIXES: usize = 3;
/// Shortest stem a stripped variant may leave, in letters.
const MIN_STEM: usize = 3;

/// Retrieval method. [`Method::DEFAULT`] is the one chosen from the judged set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Method {
    /// SQLite `unicode61` over the original text. Baseline only.
    Raw,
    /// Normalized exact tokens.
    Normalized,
    /// Normalized tokens; a query word also matches indexed words that carry
    /// one to three prefixes.
    PrefixIndex,
    /// [`Method::PrefixIndex`] plus stripping prefixes from the query words.
    PrefixBoth,
}

impl Method {
    /// Chosen from the judged query set (see evidence/T43/REPORT.md).
    pub const DEFAULT: Method = Method::PrefixBoth;
    pub const ALL: [Method; 4] = [
        Method::Raw,
        Method::Normalized,
        Method::PrefixIndex,
        Method::PrefixBoth,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Raw => "raw-unicode61",
            Self::Normalized => "normalized",
            Self::PrefixIndex => "normalized+prefix-index",
            Self::PrefixBoth => "normalized+prefix-index+prefix-query",
        }
    }
}

fn is_hebrew_letter(c: char) -> bool {
    ('\u{05d0}'..='\u{05ea}').contains(&c)
}

/// Normalized, lowercased tokens. Quote marks inside Hebrew abbreviations
/// (דו"ח, דו״ח, ע׳) join their neighbours instead of splitting the word.
pub fn tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = normalize_search(text).chars().collect();
    let mut out = Vec::new();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_alphanumeric() {
            current.extend(c.to_lowercase());
            continue;
        }
        let abbreviation = matches!(c, '"' | '\'' | '\u{05f3}' | '\u{05f4}')
            && i > 0
            && is_hebrew_letter(chars[i - 1])
            && chars.get(i + 1).is_some_and(|&n| is_hebrew_letter(n));
        if abbreviation {
            continue;
        }
        if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Forms of a Hebrew word with one to [`MAX_PREFIXES`] leading prefixes removed.
pub fn strip_variants(token: &str) -> Vec<String> {
    let letters: Vec<char> = token.chars().collect();
    if !letters.iter().all(|&c| is_hebrew_letter(c)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k < MAX_PREFIXES && k < letters.len() && PREFIXES.contains(&letters[k]) {
        k += 1;
        if letters.len() - k < MIN_STEM {
            break;
        }
        out.push(letters[k..].iter().collect());
    }
    out
}

/// Derived `(norm, variants)` columns for one memory text.
pub(crate) fn index_columns(text: &str) -> (String, String) {
    let toks = tokens(text);
    let variants: Vec<String> = toks.iter().flat_map(|t| strip_variants(t)).collect();
    (toks.join(" "), variants.join(" "))
}

fn quoted(token: &str) -> String {
    format!("\"{}\"", token.replace('\0', "").replace('"', "\"\""))
}

/// Build an FTS5 MATCH expression, or `None` when the query has no tokens.
///
/// Whitespace separates query chunks; chunks are AND-ed. A chunk that yields
/// several tokens (a path such as `src/main.rs`, a version, `D-01`) must
/// match as a phrase, in order.
pub(crate) fn match_expression(query: &str, method: Method) -> Option<String> {
    let mut clauses = Vec::new();
    for chunk in query.split_whitespace() {
        if method == Method::Raw {
            if chunk.chars().any(char::is_alphanumeric) {
                clauses.push(format!("raw : {}", quoted(chunk)));
            }
            continue;
        }
        let toks = tokens(chunk);
        match toks.len() {
            0 => {}
            1 => {
                let t = &toks[0];
                clauses.push(match method {
                    Method::Normalized => format!("norm : {}", quoted(t)),
                    Method::PrefixIndex => format!("{{norm variants}} : {}", quoted(t)),
                    _ => {
                        let mut alts = vec![quoted(t)];
                        alts.extend(strip_variants(t).iter().map(|s| quoted(s)));
                        format!("{{norm variants}} : ({})", alts.join(" OR "))
                    }
                });
            }
            _ => clauses.push(format!("norm : {}", quoted(&toks.join(" ")))),
        }
    }
    (!clauses.is_empty()).then(|| clauses.join(" AND "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_niqqud_finals_and_abbreviations() {
        assert_eq!(tokens("שָׁלוֹם"), ["שלומ"]);
        assert_eq!(tokens("בְּרֵאשִׁ֖ית"), ["בראשית"]);
        assert_eq!(tokens("מלך עץ"), tokens("מלכ עצ"));
        assert_eq!(tokens("דו\"ח"), tokens("דו״ח"));
        assert_eq!(
            tokens("src/main.rs SQLite"),
            ["src", "main", "rs", "sqlite"]
        );
    }

    #[test]
    fn strips_prefixes() {
        assert_eq!(strip_variants("כשהשרת"), ["שהשרת", "השרת", "שרת"]);
        assert_eq!(strip_variants("של"), Vec::<String>::new());
        assert_eq!(strip_variants("iphone"), Vec::<String>::new());
        assert_eq!(strip_variants("ושמרנו"), ["שמרנו", "מרנו", "רנו"]);
        assert_eq!(strip_variants("בבית"), ["בית"]);
    }

    #[test]
    fn builds_expressions() {
        assert_eq!(match_expression(" \t", Method::DEFAULT), None);
        assert_eq!(
            match_expression("src/main.rs", Method::DEFAULT).unwrap(),
            "norm : \"src main rs\""
        );
        assert_eq!(
            match_expression("בבית", Method::PrefixBoth).unwrap(),
            "{norm variants} : (\"בבית\" OR \"בית\")"
        );
    }
}

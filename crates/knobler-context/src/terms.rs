//! Term extraction shared by the index, the query and decision matching.
//!
//! Identifiers are split into lowercase subterms (`parseGoalHTTP` ->
//! `parse`, `goal`, `http`; `parse_goal` -> `parse`, `goal`) and the whole
//! lowercase identifier is kept as an extra term when it has several parts.
//! Hebrew words drop niqqud and cantillation and fold final letters, so
//! `מַטָּרָה` and `מטרה` meet. Short terms and stop words are dropped.

use std::collections::BTreeMap;

const STOP: &[&str] = &[
    "and", "are", "but", "can", "class", "const", "crate", "def", "else", "end", "enum", "false",
    "for", "from", "func", "function", "get", "has", "have", "impl", "into", "its", "let", "mod",
    "mut", "new", "none", "not", "our", "out", "per", "pub", "ref", "return", "self", "set",
    "some", "static", "str", "struct", "super", "that", "the", "then", "this", "trait", "true", "type",
    "use", "var", "via", "was", "were", "what", "when", "where", "which", "while", "with",
];

/// Hebrew points and cantillation marks (U+0591..=U+05C7, excluding the
/// punctuation maqaf U+05BE, sof pasuq U+05C3 and geresh-like U+05C0/U+05C6).
fn is_hebrew_mark(c: char) -> bool {
    matches!(c, '\u{0591}'..='\u{05BD}' | '\u{05BF}' | '\u{05C1}' | '\u{05C2}' | '\u{05C4}' | '\u{05C5}' | '\u{05C7}')
}

fn is_hebrew_letter(c: char) -> bool {
    matches!(c, '\u{05D0}'..='\u{05EA}')
}

fn fold_final(c: char) -> char {
    match c {
        'ך' => 'כ',
        'ם' => 'מ',
        'ן' => 'נ',
        'ף' => 'פ',
        'ץ' => 'צ',
        other => other,
    }
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A raw word found in text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Word<'a> {
    /// An ASCII identifier, as written.
    Ident(&'a str),
    /// A Hebrew word, normalized (no marks, final letters folded).
    Hebrew(String),
}

/// Every identifier and Hebrew word in `text`, in order.
pub fn words(text: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut hebrew = String::new();
    for (i, c) in text.char_indices() {
        if is_ident_char(c) {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            out.push(Word::Ident(&text[s..i]));
        }
        if is_hebrew_letter(c) {
            hebrew.push(fold_final(c));
        } else if !is_hebrew_mark(c) && !hebrew.is_empty() {
            out.push(Word::Hebrew(std::mem::take(&mut hebrew)));
        }
    }
    if let Some(s) = start {
        out.push(Word::Ident(&text[s..]));
    }
    if !hebrew.is_empty() {
        out.push(Word::Hebrew(hebrew));
    }
    out
}

/// Lowercase parts of an identifier, split at `_`, digits and case changes.
pub fn split_ident(ident: &str) -> Vec<String> {
    let chars: Vec<char> = ident.chars().collect();
    let mut parts = Vec::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' || c.is_ascii_digit() {
            if !cur.is_empty() {
                parts.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if c.is_ascii_uppercase() && !cur.is_empty() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if prev.is_ascii_lowercase() || (prev.is_ascii_uppercase() && next_lower) {
                parts.push(std::mem::take(&mut cur));
            }
        }
        cur.push(c.to_ascii_lowercase());
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

fn keep(term: &str) -> bool {
    term.chars().count() >= 3 && STOP.binary_search(&term).is_err()
}

fn keep_hebrew(term: &str) -> bool {
    term.chars().count() >= 2
}

/// Index terms of `text` with their counts, in sorted order.
pub fn term_counts(text: &str) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    for word in words(text) {
        add_word(&word, &mut counts, 1);
    }
    counts
}

/// Adds the terms of one word to `counts` with weight `w`.
pub fn add_word(word: &Word<'_>, counts: &mut BTreeMap<String, u32>, w: u32) {
    match word {
        Word::Ident(ident) => {
            if ident.starts_with(|c: char| c.is_ascii_digit()) {
                return;
            }
            let parts = split_ident(ident);
            if parts.len() > 1 {
                let whole = ident.to_ascii_lowercase();
                if keep(&whole) {
                    *counts.entry(whole).or_default() += w;
                }
            }
            for part in parts {
                if keep(&part) {
                    *counts.entry(part).or_default() += w;
                }
            }
        }
        Word::Hebrew(h) => {
            if keep_hebrew(h) {
                *counts.entry(h.clone()).or_default() += w;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_list_sorted() {
        let mut sorted = STOP.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, STOP);
    }

    #[test]
    fn splits() {
        assert_eq!(split_ident("parseGoalHTTPRequest"), ["parse", "goal", "http", "request"]);
        assert_eq!(split_ident("parse_goal2x"), ["parse", "goal", "x"]);
        assert_eq!(split_ident("URL"), ["url"]);
    }

    #[test]
    fn hebrew_normalized() {
        let counts = term_counts("מַטָּרָה מטרה ספרים ספרימ");
        assert_eq!(counts.get("מטרה"), Some(&2));
        assert_eq!(counts.get("ספרימ"), Some(&2));
    }

    #[test]
    fn identifiers() {
        let counts = term_counts("fn parse_goal(input: &str) -> the");
        assert!(counts.contains_key("parse_goal"));
        assert!(counts.contains_key("parse"));
        assert!(counts.contains_key("goal"));
        assert!(counts.contains_key("input"));
        assert!(!counts.contains_key("the"));
        assert!(!counts.contains_key("str"));
    }
}

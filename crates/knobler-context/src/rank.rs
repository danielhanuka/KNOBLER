//! Ranking of repository files and symbols for one step.
//!
//! Scores are integers. A file's score sums, over the query terms it
//! contains, `weight × idf × (1 + log2 tf)` with a fixed-point log2 idf;
//! symbols whose name equals an identifier of the step or the evidence add a
//! fixed bonus; files named in the failing evidence rank first in mention
//! order; files inside the step's path scope get half again. Ties break by
//! path, so the order is total and reproducible.

use std::collections::{BTreeMap, BTreeSet};

use crate::index::RepoIndex;
use crate::pack::{Evidence, StepSpec};
use crate::terms::{Word, add_word, split_ident, words};

/// Weight of terms from the failing evidence.
pub const W_EVIDENCE: u32 = 3;
/// Weight of terms from the step title and goal.
pub const W_GOAL: u32 = 2;
/// Weight of terms from acceptance commands.
pub const W_ACCEPT: u32 = 1;

const SYMBOL_BONUS: u64 = 2_000;

/// A file reference found in the evidence, resolved against the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRef {
    pub position: usize,
    pub line: Option<u32>,
}

/// What the step asks about.
#[derive(Clone, Debug, Default)]
pub struct Query {
    /// Term -> weight (highest source wins).
    pub terms: BTreeMap<String, u32>,
    /// Lowercase identifiers as written in the step or the evidence.
    pub idents: BTreeSet<String>,
    /// Evidence file references, in mention order, without duplicates.
    pub refs: Vec<PathRef>,
    /// Path globs of the step.
    pub scope: Vec<String>,
}

/// One ranked file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    pub position: usize,
    pub score: u64,
    /// Lines named by the evidence.
    pub lines: Vec<u32>,
    /// Positions of relevant symbols in the file, by line.
    pub symbols: Vec<usize>,
}

fn add_text(text: &str, weight: u32, terms: &mut BTreeMap<String, u32>, idents: &mut BTreeSet<String>) {
    let mut local = BTreeMap::new();
    for word in words(text) {
        if let Word::Ident(id) = &word {
            if id.len() >= 3 && !id.starts_with(|c: char| c.is_ascii_digit()) {
                idents.insert(id.to_ascii_lowercase());
            }
        }
        add_word(&word, &mut local, 1);
    }
    for term in local.into_keys() {
        let w = terms.entry(term).or_insert(0);
        *w = (*w).max(weight);
    }
}

fn is_ref_char(c: char) -> bool {
    !(c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';'))
}

fn looks_like_path(p: &str) -> bool {
    if p.contains('/') {
        return p.chars().any(|c| c.is_alphanumeric());
    }
    match p.rfind('.') {
        Some(i) if i > 0 => {
            let ext = &p[i + 1..];
            (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())
        }
        _ => false,
    }
}

fn resolve(index: &RepoIndex, raw: &str) -> Vec<usize> {
    let p = raw.trim_start_matches("./");
    if p.is_empty() {
        return Vec::new();
    }
    if let Some(i) = index.position(p) {
        return vec![i];
    }
    // An absolute or longer path whose tail is an indexed path: the longest
    // indexed suffix wins.
    let mut best: Option<usize> = None;
    for (i, f) in index.files().iter().enumerate() {
        if p.len() > f.path.len()
            && p.ends_with(f.path.as_str())
            && p.as_bytes()[p.len() - f.path.len() - 1] == b'/'
            && best.is_none_or(|b| index.files()[b].path.len() < f.path.len())
        {
            best = Some(i);
        }
    }
    if let Some(b) = best {
        return vec![b];
    }
    // A shorter path: indexed files ending with it (at most three, by path).
    let tail = format!("/{p}");
    index
        .files()
        .iter()
        .enumerate()
        .filter(|(_, f)| f.path.ends_with(&tail))
        .map(|(i, _)| i)
        .take(3)
        .collect()
}

/// File references in `text`: `path`, `path:line`, `path:line:col` and the
/// Python form `File "path", line N`.
pub fn find_refs(index: &RepoIndex, text: &str, out: &mut Vec<PathRef>) {
    let tokens: Vec<&str> = text.split(|c: char| !is_ref_char(c)).filter(|t| !t.is_empty()).collect();
    for (i, tok) in tokens.iter().enumerate() {
        let tok = tok.trim_end_matches(['.', ':']);
        let (path, mut line) = match tok.find(':') {
            Some(c) => {
                let digits: String = tok[c + 1..].chars().take_while(char::is_ascii_digit).collect();
                (&tok[..c], digits.parse::<u32>().ok())
            }
            None => (tok, None),
        };
        if !looks_like_path(path) {
            continue;
        }
        if line.is_none() && tokens.get(i + 1) == Some(&"line") {
            line = tokens.get(i + 2).and_then(|n| n.parse().ok());
        }
        for position in resolve(index, path) {
            let r = PathRef { position, line: line.filter(|&l| l > 0) };
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
}

/// Builds the query of a step.
pub fn query(index: &RepoIndex, step: &StepSpec, evidence: &[Evidence]) -> Query {
    let mut q = Query { scope: step.paths.clone(), ..Query::default() };
    for e in evidence {
        add_text(&e.text, W_EVIDENCE, &mut q.terms, &mut q.idents);
        find_refs(index, &e.text, &mut q.refs);
    }
    add_text(&step.title, W_GOAL, &mut q.terms, &mut q.idents);
    add_text(&step.goal, W_GOAL, &mut q.terms, &mut q.idents);
    find_refs(index, &step.goal, &mut q.refs);
    for a in &step.acceptance {
        add_text(a, W_ACCEPT, &mut q.terms, &mut q.idents);
    }
    q
}

/// log2((n + 1) / (df + 1)) in eighths, at least 1.
pub fn idf(n: u32, df: usize) -> u64 {
    let x = ((u64::from(n) + 1) << 16) / (df as u64 + 1);
    if x == 0 {
        return 1;
    }
    let l = u64::from(x.ilog2());
    let frac = if l >= 3 { (x >> (l - 3)) & 7 } else { 0 };
    (l.saturating_sub(16) * 8 + if l >= 16 { frac } else { 0 }).max(1)
}

fn segment_match(pat: &[u8], s: &[u8]) -> bool {
    match (pat.first(), s.first()) {
        (None, None) => true,
        (Some(b'*'), _) => segment_match(&pat[1..], s) || (!s.is_empty() && segment_match(pat, &s[1..])),
        (Some(b'?'), Some(_)) => segment_match(&pat[1..], &s[1..]),
        (Some(a), Some(b)) if a == b => segment_match(&pat[1..], &s[1..]),
        _ => false,
    }
}

fn glob_parts(pat: &[&str], path: &[&str]) -> bool {
    match pat.first() {
        None => path.is_empty(),
        Some(&"**") => (0..=path.len()).any(|k| glob_parts(&pat[1..], &path[k..])),
        Some(seg) => {
            !path.is_empty() && segment_match(seg.as_bytes(), path[0].as_bytes()) && glob_parts(&pat[1..], &path[1..])
        }
    }
}

/// `*` and `?` within a segment, `**` across segments.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let parts: Vec<&str> = path.split('/').collect();
    glob_parts(&pat, &parts)
}

fn symbol_relevance(name: &str, q: &Query) -> u32 {
    let lower = name.to_lowercase();
    if q.idents.contains(&lower) {
        return 100;
    }
    let mut parts: Vec<String> = Vec::new();
    for word in words(name) {
        match word {
            Word::Ident(id) => parts.extend(split_ident(id)),
            Word::Hebrew(h) => parts.push(h),
        }
    }
    parts.sort();
    parts.dedup();
    let hits: Vec<u32> = parts.iter().filter_map(|p| q.terms.get(p).copied()).collect();
    match hits.len() {
        0 => 0,
        1 if parts.len() == 1 && hits[0] >= W_EVIDENCE => 10,
        1 => 0,
        n => 10 * u32::try_from(n).unwrap_or(10),
    }
}

/// The `limit` best files for `q`, best first.
pub fn rank(index: &RepoIndex, q: &Query, limit: usize) -> Vec<Ranked> {
    let files = index.files();
    let n = index.text_files();
    let mut scores = vec![0u64; files.len()];
    for (term, &weight) in &q.terms {
        let postings = index.postings(term);
        if postings.is_empty() {
            continue;
        }
        let idf = idf(n, postings.len());
        for &(fi, tf) in postings {
            scores[fi as usize] += u64::from(weight) * idf * (1 + u64::from(tf.max(1).ilog2()));
        }
    }
    let mut exact: BTreeSet<(usize, usize)> = BTreeSet::new();
    for ident in &q.idents {
        for &(fi, si) in index.symbols_named(ident) {
            if exact.insert((fi as usize, si as usize)) {
                scores[fi as usize] += SYMBOL_BONUS;
            }
        }
    }
    let mut lines: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (rank, r) in q.refs.iter().enumerate() {
        scores[r.position] += (64 - rank.min(63) as u64) << 34;
        if let Some(l) = r.line {
            lines.entry(r.position).or_default().push(l);
        }
    }
    if !q.scope.is_empty() {
        for (fi, f) in files.iter().enumerate() {
            if scores[fi] > 0 && q.scope.iter().any(|g| glob_match(g, &f.path)) {
                scores[fi] += scores[fi] / 2;
            }
        }
    }
    let mut order: Vec<usize> = (0..files.len()).filter(|&i| scores[i] > 0 && files[i].text).collect();
    order.sort_by(|&a, &b| scores[b].cmp(&scores[a]).then_with(|| files[a].path.cmp(&files[b].path)));
    order.truncate(limit);
    order
        .into_iter()
        .map(|position| {
            let mut syms: Vec<(u32, usize)> = files[position]
                .symbols
                .iter()
                .enumerate()
                .filter_map(|(si, s)| {
                    let r = symbol_relevance(&s.name, q);
                    (r > 0 && s.kind != "impl").then_some((r, si))
                })
                .collect();
            syms.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            syms.truncate(4);
            let mut symbols: Vec<usize> = syms.into_iter().map(|(_, si)| si).collect();
            symbols.sort_by_key(|&si| files[position].symbols[si].line);
            let mut l = lines.remove(&position).unwrap_or_default();
            l.sort_unstable();
            l.dedup();
            Ranked { position, score: scores[position], lines: l, symbols }
        })
        .collect()
}

/// Start and end line (1-based, inclusive) of the `window`-line span of
/// `text` with the most query-term hits; the earliest wins ties.
pub fn best_window(text: &str, q: &Query, window: u32) -> (u32, u32) {
    let hits: Vec<u64> = text
        .lines()
        .map(|line| {
            let mut local = BTreeMap::new();
            for w in words(line) {
                add_word(&w, &mut local, 1);
            }
            local.keys().filter_map(|t| q.terms.get(t)).map(|&w| u64::from(w)).sum()
        })
        .collect();
    let total = u32::try_from(hits.len()).unwrap_or(u32::MAX).max(1);
    let w = window.max(1).min(total) as usize;
    let mut best = (0u64, 0usize);
    let mut sum: u64 = hits.iter().take(w).sum();
    best.0 = sum;
    for start in 1..=hits.len().saturating_sub(w) {
        sum = sum + hits[start + w - 1] - hits[start - 1];
        if sum > best.0 {
            best = (sum, start);
        }
    }
    let start = u32::try_from(best.1).unwrap_or(0) + 1;
    (start, (start + u32::try_from(w).unwrap_or(1) - 1).min(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        assert!(glob_match("crates/knobler-context/**", "crates/knobler-context/src/lib.rs"));
        assert!(glob_match("src/*.rs", "src/lib.rs"));
        assert!(!glob_match("src/*.rs", "src/a/lib.rs"));
        assert!(glob_match("**/*.md", "README.md"));
        assert!(glob_match("a/?.rs", "a/b.rs"));
    }

    #[test]
    fn idf_is_monotonic() {
        assert!(idf(10_000, 1) > idf(10_000, 100));
        assert!(idf(10_000, 100) > idf(10_000, 5_000));
        assert_eq!(idf(10, 10), 1);
    }
}

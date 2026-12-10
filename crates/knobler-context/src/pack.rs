//! Building a context pack for one step.
//!
//! Order of items (fixed): the approved step (instruction channel), prior
//! decisions from memory, the failing evidence, then ranked file excerpts
//! best first. Everything that came from a file, tool output or an untrusted
//! memory carries `taint = true`; only the step header and trusted decisions
//! are untainted. The digest covers [`crate::PACK_FORMAT`] and every item.

use knobler_proto::{ContextItem, ContextPack};

use crate::decisions::Decision;
use crate::digest::{FieldHasher, is_hex64};
use crate::index::{ReadError, RepoIndex};
use crate::rank::{self, Ranked};
use crate::tokens::estimate;

/// The approved step a pack is built for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepSpec {
    pub id: String,
    pub title: String,
    pub goal: String,
    /// Acceptance commands or clauses.
    pub acceptance: Vec<String>,
    /// Path globs the step may write.
    pub paths: Vec<String>,
}

/// A piece of failing evidence (check output, test log, review verdict).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evidence {
    pub label: String,
    pub text: String,
}

/// Limits of one pack, in estimated tokens ([`crate::tokens::estimate`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Whole pack.
    pub max_tokens: u32,
    /// Share of the budget the decisions may use, in percent.
    pub decisions_percent: u32,
    /// Share of the budget the evidence may use, in percent.
    pub evidence_percent: u32,
    /// Most files in the pack.
    pub max_files: usize,
    /// Lines of one excerpt, at most.
    pub window_lines: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Self { max_tokens: 6000, decisions_percent: 15, evidence_percent: 30, max_files: 12, window_lines: 60 }
    }
}

#[derive(Debug)]
pub enum PackError {
    /// The step header alone does not fit the budget.
    BudgetTooSmall { needed: u32, budget: u32 },
    /// A ranked file no longer matches the index (changed on disk, unreadable
    /// or not indexed text): refresh the index and retry.
    Read(ReadError),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BudgetTooSmall { needed, budget } => {
                write!(f, "context pack budget {budget} is below the {needed} tokens of the step itself")
            }
            Self::Read(e) => write!(f, "context pack could not read an indexed file: {e}"),
        }
    }
}

impl std::error::Error for PackError {}

/// What the dispatch receipt records about the pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackReceipt {
    pub step_id: String,
    pub format: &'static str,
    pub digest: String,
    pub index_digest: String,
    pub tokens: u32,
    pub items: usize,
    pub files: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltPack {
    pub pack: ContextPack,
    pub receipt: PackReceipt,
}

/// Digest of the items of a pack.
pub fn digest_items(items: &[ContextItem]) -> String {
    let mut h = FieldHasher::new(crate::PACK_FORMAT);
    h.field("count", &(items.len() as u64).to_be_bytes());
    for item in items {
        h.field("provenance", item.provenance.as_bytes());
        h.field("taint", &[u8::from(item.taint)]);
        h.field("content", item.content.as_bytes());
    }
    h.finish()
}

/// True when the pack's digest matches its items.
pub fn verify_digest(pack: &ContextPack) -> bool {
    is_hex64(&pack.digest) && pack.digest == digest_items(&pack.items)
}

fn step_text(step: &StepSpec) -> String {
    let mut s = format!("step {}: {}\n{}", step.id, step.title, step.goal);
    if !step.acceptance.is_empty() {
        s.push_str("\naccept:");
        for a in &step.acceptance {
            s.push_str("\n- ");
            s.push_str(a);
        }
    }
    if !step.paths.is_empty() {
        s.push_str("\npaths: ");
        s.push_str(&step.paths.join(", "));
    }
    s
}

/// Cuts `text` to at most `max` tokens, keeping head and tail (failures end
/// with the interesting lines), marking the cut. Every candidate rendering is
/// measured with [`crate::tokens::estimate`] directly, so the result never
/// exceeds the budget: `estimate(&clip(text, max)) <= max`.
fn clip(text: &str, max: u32) -> String {
    if estimate(text) <= max {
        return text.to_owned();
    }
    let marker = "\n[... cut ...]\n";
    if estimate(marker) > max {
        // Even the cut marker alone would not fit; hand back nothing.
        return String::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let render = |head: usize, tail: usize| -> String {
        let mut out = lines[..head].join("\n");
        out.push_str(marker);
        out.push_str(&lines[tail..].join("\n"));
        out
    };
    let mut head = 0usize;
    let mut tail = lines.len();
    let mut take_head = true;
    // Add lines head/tail alternately (so the failing tail survives), falling
    // back to the other side when the preferred one does not fit.
    while head < tail {
        let (pref, other) = if take_head {
            ((head + 1, tail), (head, tail - 1))
        } else {
            ((head, tail - 1), (head + 1, tail))
        };
        if estimate(&render(pref.0, pref.1)) <= max {
            head = pref.0;
            tail = pref.1;
        } else if estimate(&render(other.0, other.1)) <= max {
            head = other.0;
            tail = other.1;
        } else {
            break;
        }
        take_head = !take_head;
    }
    let out = render(head, tail);
    debug_assert!(estimate(&out) <= max, "clip must never exceed its budget");
    out
}

fn excerpt(text: &str, r: &Ranked, q: &rank::Query, window: u32) -> (u32, u32) {
    let window = window.max(1);
    let total = u32::try_from(text.lines().count()).unwrap_or(u32::MAX).max(1);
    if total <= window {
        return (1, total);
    }
    if let Some(&l) = r.lines.first() {
        let start = l.saturating_sub(window / 2).max(1);
        let end = (start + window - 1).min(total);
        return (end.saturating_sub(window - 1).max(1), end);
    }
    rank::best_window(text, q, window)
}

/// Builds the pack of `step`. A pure function of its arguments and the
/// content of the files the index covers.
pub fn build_pack(
    index: &RepoIndex,
    step: &StepSpec,
    decisions: &[Decision],
    evidence: &[Evidence],
    budget: &Budget,
) -> Result<BuiltPack, PackError> {
    let mut items = Vec::new();
    let header = step_text(step);
    let header_tokens = estimate(&header);
    if header_tokens > budget.max_tokens {
        return Err(PackError::BudgetTooSmall { needed: header_tokens, budget: budget.max_tokens });
    }
    items.push(ContextItem { content: header, provenance: format!("step:{}", step.id), taint: false });
    let mut used = header_tokens;

    let decision_cap = ((u64::from(budget.max_tokens) * u64::from(budget.decisions_percent.min(100))) / 100) as u32;
    let mut decision_used = 0;
    for d in decisions {
        let text = format!("{}: {}", d.id, d.text);
        let cost = estimate(&text);
        if cost > decision_cap.saturating_sub(decision_used) || cost > budget.max_tokens.saturating_sub(used) {
            continue;
        }
        decision_used += cost;
        used += cost;
        items.push(ContextItem { content: text, provenance: format!("memory:{}", d.id), taint: !d.trusted });
    }

    let evidence_cap = ((u64::from(budget.max_tokens) * u64::from(budget.evidence_percent.min(100))) / 100) as u32;
    let mut evidence_used = 0;
    for e in evidence {
        let room = evidence_cap.saturating_sub(evidence_used).min(budget.max_tokens.saturating_sub(used));
        if room < 16 {
            break;
        }
        let text = clip(&e.text, room);
        let cost = estimate(&text);
        if cost > budget.max_tokens.saturating_sub(used) {
            break;
        }
        evidence_used += cost;
        used += cost;
        items.push(ContextItem { content: text, provenance: format!("evidence:{}", e.label), taint: true });
    }

    let q = rank::query(index, step, evidence);
    let ranked = rank::rank(index, &q, budget.max_files.saturating_mul(2));
    let mut files = 0;
    for r in &ranked {
        if files >= budget.max_files {
            break;
        }
        let text = match index.read_verified(r.position) {
            Ok(text) => text,
            // Not text is not an inconsistency; the rank only surfaces text files.
            Err(ReadError::NotText(_)) => continue,
            Err(e) => return Err(PackError::Read(e)),
        };
        let file = &index.files()[r.position];
        let (start, end) = excerpt(&text, r, &q, budget.window_lines);
        let body: Vec<&str> = text.lines().skip(start as usize - 1).take((end - start + 1) as usize).collect();
        let mut content = format!("{}:{start}-{end}", file.path);
        if !r.symbols.is_empty() {
            let syms: Vec<String> =
                r.symbols.iter().map(|&si| format!("{} {}@{}", file.symbols[si].kind, file.symbols[si].name, file.symbols[si].line)).collect();
            content.push_str("\nsymbols: ");
            content.push_str(&syms.join(", "));
        }
        content.push('\n');
        content.push_str(&body.join("\n"));
        let room = budget.max_tokens.saturating_sub(used);
        if estimate(&content) > room {
            if room < 32 {
                break;
            }
            content = clip(&content, room);
        }
        let cost = estimate(&content);
        if cost > budget.max_tokens.saturating_sub(used) {
            break;
        }
        used += cost;
        files += 1;
        items.push(ContextItem { content, provenance: format!("file:{}", file.path), taint: true });
    }

    let digest = digest_items(&items);
    let receipt = PackReceipt {
        step_id: step.id.clone(),
        format: crate::PACK_FORMAT,
        digest: digest.clone(),
        index_digest: index.digest().to_owned(),
        tokens: used,
        items: items.len(),
        files,
    };
    Ok(BuiltPack { pack: ContextPack { items, digest }, receipt })
}

#[cfg(test)]
pub(crate) mod testkit {
    use std::fs;
    use std::path::{Path, PathBuf};

    pub fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("knobler-context-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    pub fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::*;
    use super::*;
    use crate::index::IndexOptions;

    fn repo(name: &str) -> std::path::PathBuf {
        let root = temp(name);
        write(&root, "src/goal.rs", "pub struct Goal { pub id: u32 }\npub fn parse_goal(input: &str) -> Goal {\n    Goal { id: input.len() as u32 }\n}\n");
        write(&root, "src/other.rs", "pub fn unrelated() -> u8 { 1 }\n");
        write(&root, ".env", "TOKEN=secret-value\n");
        root
    }

    fn step() -> StepSpec {
        StepSpec {
            id: "T1".into(),
            title: "Fix parse_goal".into(),
            goal: "parse_goal returns the wrong id".into(),
            acceptance: vec!["cargo test".into()],
            paths: vec!["src/**".into()],
        }
    }

    fn ev() -> Vec<Evidence> {
        vec![Evidence { label: "check".into(), text: "thread panicked at src/goal.rs:3:5\nassertion failed".into() }]
    }

    #[test]
    fn same_state_same_digest_and_taint() {
        let root = repo("det");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let b = RepoIndex::build(&root, IndexOptions { threads: 1, ..IndexOptions::default() }).unwrap();
        let p1 = build_pack(&a, &step(), &[], &ev(), &Budget::default()).unwrap();
        let p2 = build_pack(&b, &step(), &[], &ev(), &Budget::default()).unwrap();
        assert_eq!(p1.pack.digest, p2.pack.digest);
        assert!(verify_digest(&p1.pack));
        assert!(!p1.pack.items[0].taint);
        assert!(p1.pack.items[1..].iter().all(|i| i.taint));
        assert_eq!(p1.pack.items[2].provenance, "file:src/goal.rs");
        assert!(p1.pack.items.iter().all(|i| !i.content.contains("secret-value")));
        assert!(p1.receipt.tokens <= Budget::default().max_tokens);
    }

    #[test]
    fn repository_change_changes_digest_and_budget_holds() {
        let root = repo("chg");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let before = build_pack(&a, &step(), &[], &ev(), &Budget::default()).unwrap();
        write(&root, "src/goal.rs", "pub fn parse_goal() {}\n");
        let b = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let after = build_pack(&b, &step(), &[], &ev(), &Budget::default()).unwrap();
        assert_ne!(before.pack.digest, after.pack.digest);
        let tiny = Budget { max_tokens: 60, ..Budget::default() };
        let small = build_pack(&b, &step(), &[], &ev(), &tiny).unwrap();
        assert!(small.receipt.tokens <= 60);
        let none = Budget { max_tokens: 3, ..Budget::default() };
        assert!(matches!(build_pack(&b, &step(), &[], &ev(), &none), Err(PackError::BudgetTooSmall { .. })));
    }

    #[test]
    fn tampering_is_detected() {
        let root = repo("tamper");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let mut p = build_pack(&a, &step(), &[], &ev(), &Budget::default()).unwrap().pack;
        p.items[0].taint = true;
        assert!(!verify_digest(&p));
    }

    #[test]
    fn clip_never_exceeds_budget() {
        let text = "line one\nline two\nline three\nline four\nline five\nline six\n";
        for max in 0..80u32 {
            let out = clip(text, max);
            assert!(estimate(&out) <= max, "clip({max}) returned {} tokens", estimate(&out));
        }
    }

    #[test]
    fn tight_budget_does_not_underflow_or_overflow() {
        // A budget just above the step header with evidence that must be
        // clipped hard: the reviewer's overflow probe must not panic and the
        // receipt must respect the budget.
        let mut spec = step();
        spec.goal = "a word repeated ".repeat(20).trim().to_owned();
        spec.acceptance.clear();
        spec.paths.clear();
        let header = step_text(&spec);
        let evidence = vec![
            Evidence { label: "a".into(), text: "line\n".to_owned() + &"long tokens ".repeat(40) },
            Evidence { label: "b".into(), text: "x".to_owned() },
        ];
        let budget = Budget {
            max_tokens: estimate(&header) + 16,
            decisions_percent: 0,
            evidence_percent: 100,
            max_files: 5,
            window_lines: 60,
        };
        let root = repo("tight");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let built = build_pack(&a, &spec, &[], &evidence, &budget).unwrap();
        assert!(built.receipt.tokens <= budget.max_tokens, "tokens {} > {}", built.receipt.tokens, budget.max_tokens);
    }

    #[test]
    fn zero_window_lines_does_not_underflow() {
        let root = repo("win0");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let budget = Budget { window_lines: 0, ..Budget::default() };
        let built = build_pack(&a, &step(), &[], &ev(), &budget).unwrap();
        assert!(built.receipt.tokens <= budget.max_tokens);
        assert!(built.pack.items.iter().any(|i| i.provenance == "file:src/goal.rs"));
    }

    #[test]
    fn small_budget_still_includes_decisions_and_evidence() {
        let root = repo("small");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let decisions = vec![Decision { id: "d1".into(), text: "use sqlite".into(), trusted: true }];
        let budget = Budget { max_tokens: 90, decisions_percent: 20, evidence_percent: 30, ..Budget::default() };
        let built = build_pack(&a, &step(), &decisions, &ev(), &budget).unwrap();
        let prov: Vec<&str> = built.pack.items.iter().map(|i| i.provenance.as_str()).collect();
        assert!(prov.iter().any(|p| p.starts_with("memory:")), "decisions included: {prov:?}");
        assert!(prov.iter().any(|p| p.starts_with("evidence:")), "evidence included: {prov:?}");
        assert!(built.receipt.tokens <= budget.max_tokens);
    }

    #[test]
    fn stale_index_is_an_error() {
        let root = repo("stale-pack");
        let a = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        write(&root, "src/goal.rs", "pub fn changed() {}\n");
        let err = build_pack(&a, &step(), &[], &ev(), &Budget::default());
        assert!(matches!(err, Err(PackError::Read(ReadError::Stale(_)))), "got {err:?}");
    }
}

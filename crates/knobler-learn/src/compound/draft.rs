//! Proposal drafting and Hebrew approval-center summaries for LRN-01.
//!
//! Follows `docs/HEBREW_UX.md`:
//! - Rule 3: Every inserted technical value (paths, identifiers, gate names,
//!   counts, digests) in Hebrew text is wrapped in Unicode directional isolates
//!   (`LRI` `\u{2066}` ... `PDI` `\u{2069}`).
//! - Rule 5: Raw paths, identifiers, signatures, evidence links, and drafted
//!   artifacts never contain rendering aids.
//! - Rule 10: Plain, direct, gender-neutral Hebrew with English technical terms
//!   on first use.

use std::fmt::Write;

use super::signature::NormalizedSignature;
use super::types::{
    CompoundingRecord, EvidenceLink, HebrewProposalSummary, ProposalDraft, ProposalKind,
    RejectionKind, SignalKind,
};

/// Left-to-Right Isolate (U+2066), used to isolate technical values in Hebrew text.
pub const LRI: char = '\u{2066}';
/// Pop Directional Isolate (U+2069), closing an [`LRI`] span.
pub const PDI: char = '\u{2069}';

/// Wrap an inserted technical value in Unicode LRI/PDI directional isolates so
/// slashes, colons, and punctuation never jump sides inside Hebrew sentences.
pub fn isolate_ltr(value: &str) -> String {
    format!("{LRI}{value}{PDI}")
}

/// Return true if `text` contains any Unicode bidirectional formatting control.
pub fn contains_bidi_control(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
    })
}

/// Choose whether a repeated signature should propose a regression test, a
/// policy rule, or a skill update.
pub fn select_proposal_kind(
    signature: &NormalizedSignature,
    records: &[&CompoundingRecord],
) -> ProposalKind {
    if is_policy_error_class(&signature.error_class) {
        return ProposalKind::PolicyRule;
    }

    let mut saw_gate_policy = false;
    let mut saw_owner_rejection = false;
    let mut saw_owner_policy_hint = false;
    let mut saw_auditor_gate = false;

    for record in records {
        match &record.signal {
            SignalKind::GateFailure { gate, detail } => {
                let gate_lower = gate.to_lowercase();
                let detail_lower = detail.to_lowercase();
                if gate_lower.contains("scope")
                    || gate_lower.contains("policy")
                    || gate_lower.contains("sandbox")
                    || gate_lower.contains("budget")
                    || gate_lower.contains("secret")
                    || detail_lower.contains("outside allowed paths")
                {
                    saw_gate_policy = true;
                } else if gate_lower.contains("audit") {
                    saw_auditor_gate = true;
                }
            }
            SignalKind::OwnerRejection { comment, .. } => {
                saw_owner_rejection = true;
                if mentions_policy_rule(comment) {
                    saw_owner_policy_hint = true;
                }
            }
        }
    }

    if saw_gate_policy || saw_owner_policy_hint {
        ProposalKind::PolicyRule
    } else if saw_owner_rejection || saw_auditor_gate {
        ProposalKind::Skill
    } else {
        ProposalKind::Test
    }
}

/// Draft an isolated proposal artifact (test, policy rule, or skill) with linked
/// evidence. Raw bytes never contain BiDi rendering aids.
pub fn draft_proposal(
    proposal_id: &str,
    kind: ProposalKind,
    signature: &NormalizedSignature,
    records: &[&CompoundingRecord],
    evidence: &[EvidenceLink],
) -> ProposalDraft {
    let slug = ascii_slug(&signature.error_class, signature.short_id());
    let target_path = match kind {
        ProposalKind::Test => {
            if signature.file_kind == "rs" {
                format!("tests/compound_{slug}.rs")
            } else {
                format!("tests/compound_{slug}.md")
            }
        }
        ProposalKind::PolicyRule => format!("policies/compound-{slug}.yaml"),
        ProposalKind::Skill => format!("skills/compound-{slug}/SKILL.md"),
    };
    let isolated_worktree_hint = format!("worktrees/proposal-{proposal_id}");
    let touches_sensitive_guard = kind == ProposalKind::PolicyRule
        || touches_sensitive_area(&signature.error_class)
        || touches_sensitive_area(&target_path);

    let artifact_content = match kind {
        ProposalKind::Test => render_test_draft(proposal_id, signature, records, evidence),
        ProposalKind::PolicyRule => {
            render_policy_rule_draft(proposal_id, signature, records, evidence)
        }
        ProposalKind::Skill => render_skill_draft(proposal_id, &slug, signature, records, evidence),
    };

    ProposalDraft {
        target_path,
        isolated_worktree_hint,
        artifact_content,
        touches_sensitive_guard,
    }
}

/// Build the Hebrew approval-center summary for a proposal.
pub fn format_hebrew_summary(
    proposal_id: &str,
    kind: ProposalKind,
    signature: &NormalizedSignature,
    draft: &ProposalDraft,
    records: &[&CompoundingRecord],
    evidence: &[EvidenceLink],
) -> HebrewProposalSummary {
    let count = records.len();
    let kind_label = match kind {
        ProposalKind::Test => "בדיקת רגרסיה (regression test)",
        ProposalKind::PolicyRule => "כלל מדיניות (policy rule)",
        ProposalKind::Skill => "מיומנות (skill)",
    };

    let sig_iso = isolate_ltr(signature.short_id());
    let err_iso = isolate_ltr(&signature.error_class);
    let file_iso = isolate_ltr(&signature.file_kind);
    let step_iso = isolate_ltr(&signature.step_type);
    let target_iso = isolate_ltr(&draft.target_path);
    let worktree_iso = isolate_ltr(&draft.isolated_worktree_hint);
    let count_iso = isolate_ltr(&count.to_string());
    let evidence_iso = isolate_ltr(&evidence.len().to_string());
    let proposal_iso = isolate_ltr(proposal_id);

    let title = format!("הצעה לשיפור ({kind_label}) לחתימה {sig_iso}");

    let what_failed = match records.last().map(|record| &record.signal) {
        Some(SignalKind::GateFailure { gate, .. }) => {
            let gate_iso = isolate_ltr(gate);
            format!(
                "שער אימות (gate) {gate_iso} נכשל {count_iso} פעמים באותה חתימה מנורמלת (normalized signature): סיווג {err_iso}, סוג קובץ {file_iso}, שלב {step_iso}."
            )
        }
        Some(SignalKind::OwnerRejection {
            rejection: RejectionKind::PlanRevisionAsked { plan_id, .. },
            ..
        }) => {
            let plan_iso = isolate_ltr(plan_id);
            format!(
                "התבקש תיקון תוכנית (plan revision) {count_iso} פעמים (למשל בתוכנית {plan_iso}) באותה חתימה מנורמלת (normalized signature): סיווג {err_iso}, סוג קובץ {file_iso}, שלב {step_iso}."
            )
        }
        Some(SignalKind::OwnerRejection {
            rejection: RejectionKind::HunkRejected { file_path, .. },
            ..
        }) => {
            let path_iso = isolate_ltr(file_path);
            format!(
                "מקטע שינוי (diff hunk) נדחה עם הערת בעלים {count_iso} פעמים (למשל בקובץ {path_iso}) באותה חתימה מנורמלת (normalized signature): סיווג {err_iso}, סוג קובץ {file_iso}, שלב {step_iso}."
            )
        }
        None => format!(
            "זוהתה חזרה של {count_iso} אירועים באותה חתימה מנורמלת (normalized signature): סיווג {err_iso}."
        ),
    };

    let guard_note = if draft.touches_sensitive_guard {
        " הצעה זו נוגעת בגבולות מדיניות או אבטחה ומחייבת אישור בעלים מפורש."
    } else {
        ""
    };
    let what_is_proposed = format!(
        "מוצע ליצור {kind_label} בנתיב {target_iso} בתוך עץ עבודה מבודד (isolated worktree) {worktree_iso}.{guard_note}"
    );

    let seqs: Vec<String> = records
        .iter()
        .map(|record| record.journal_seq.to_string())
        .collect();
    let seqs_iso = isolate_ltr(&seqs.join(", "));
    let how_it_was_checked = format!(
        "הצעה {proposal_iso} הוכנה כטיוטה מבודדת על סמך {count_iso} רשומות תואמות ביומן (journal seqs: {seqs_iso}) ו-{evidence_iso} קישורי ראיות מאומתים; השינוי טרם הופעל וממתין לאישור בעלים ולבדיקת הערכה (eval)."
    );

    HebrewProposalSummary {
        title,
        what_failed,
        what_is_proposed,
        how_it_was_checked,
    }
}

fn render_test_draft(
    proposal_id: &str,
    signature: &NormalizedSignature,
    records: &[&CompoundingRecord],
    evidence: &[EvidenceLink],
) -> String {
    let mut out = String::new();
    if signature.file_kind == "rs" {
        let fn_name = format!("regression_{}", signature.short_id());
        let _ = writeln!(out, "// Draft regression test proposal: {proposal_id}");
        let _ = writeln!(out, "// Signature: {}", signature.canonical_key());
        let _ = writeln!(out, "// Occurrences: {}", records.len());
        write_evidence_comments(&mut out, "// ", evidence);
        let _ = writeln!(out);
        let _ = writeln!(out, "#[test]");
        let _ = writeln!(
            out,
            "#[ignore = \"draft compounding proposal awaiting owner approval and fixture wiring\"]"
        );
        let _ = writeln!(out, "fn {fn_name}() {{");
        let _ = writeln!(
            out,
            "    // Reproduce error_class=`{}` on file_kind=`{}` during step_type=`{}`.",
            signature.error_class, signature.file_kind, signature.step_type
        );
        let _ = writeln!(
            out,
            "    // Verify the failing gate no longer regresses before activating."
        );
        let _ = writeln!(out, "}}");
    } else {
        let _ = writeln!(out, "# Draft regression test proposal: {proposal_id}");
        let _ = writeln!(out);
        let _ = writeln!(out, "- Signature: `{}`", signature.canonical_key());
        let _ = writeln!(out, "- File kind: `{}`", signature.file_kind);
        let _ = writeln!(out, "- Step type: `{}`", signature.step_type);
        let _ = writeln!(out, "- Occurrences: {}", records.len());
        let _ = writeln!(out);
        let _ = writeln!(out, "## Linked evidence");
        write_evidence_markdown(&mut out, evidence);
    }
    out
}

fn render_policy_rule_draft(
    proposal_id: &str,
    signature: &NormalizedSignature,
    records: &[&CompoundingRecord],
    evidence: &[EvidenceLink],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Draft policy rule proposal: {proposal_id}");
    let _ = writeln!(out, "id: {proposal_id}");
    let _ = writeln!(out, "status: draft");
    let _ = writeln!(out, "requires_owner_approval: true");
    let _ = writeln!(out, "signature:");
    let _ = writeln!(out, "  id: \"{}\"", signature.signature_id);
    let _ = writeln!(out, "  error_class: \"{}\"", yaml_escape(&signature.error_class));
    let _ = writeln!(out, "  file_kind: \"{}\"", yaml_escape(&signature.file_kind));
    let _ = writeln!(out, "  step_type: \"{}\"", yaml_escape(&signature.step_type));
    let _ = writeln!(out, "occurrences: {}", records.len());
    let _ = writeln!(out, "action: ask");
    let _ = writeln!(out, "evidence:");
    for item in evidence {
        let _ = writeln!(out, "  - kind: \"{}\"", item.kind.as_str());
        let _ = writeln!(out, "    reference: \"{}\"", yaml_escape(&item.reference));
        if let Some(digest) = &item.digest {
            let _ = writeln!(out, "    digest: \"{}\"", yaml_escape(digest));
        }
        let _ = writeln!(out, "    summary: \"{}\"", yaml_escape(&item.summary));
    }
    out
}

fn render_skill_draft(
    proposal_id: &str,
    slug: &str,
    signature: &NormalizedSignature,
    records: &[&CompoundingRecord],
    evidence: &[EvidenceLink],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "---");
    let _ = writeln!(out, "name: compound-{slug}");
    let _ = writeln!(
        out,
        "description: \"Draft skill from repeated signature {} ({} occurrences)\"",
        signature.short_id(),
        records.len()
    );
    let _ = writeln!(out, "---");
    let _ = writeln!(out);
    let _ = writeln!(out, "# Compounding skill proposal `{proposal_id}`");
    let _ = writeln!(out);
    let _ = writeln!(out, "## Triggering signature");
    let _ = writeln!(out, "- Canonical key: `{}`", signature.canonical_key());
    let _ = writeln!(out, "- Signature ID: `{}`", signature.signature_id);
    let _ = writeln!(out, "- Occurrences: {}", records.len());
    let _ = writeln!(out);
    let _ = writeln!(out, "## Guidance");
    for (index, record) in records.iter().enumerate() {
        let num = index + 1;
        match &record.signal {
            SignalKind::GateFailure { gate, detail } => {
                let _ = writeln!(
                    out,
                    "- Occurrence {num} (gate `{gate}`, provider `{}`): {}",
                    record.provider,
                    strip_newlines(detail)
                );
            }
            SignalKind::OwnerRejection { rejection, comment } => {
                let _ = writeln!(
                    out,
                    "- Occurrence {num} ({}, provider `{}`): {}",
                    rejection.tag(),
                    record.provider,
                    strip_newlines(comment)
                );
            }
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "## Linked evidence");
    write_evidence_markdown(&mut out, evidence);
    out
}

fn write_evidence_comments(out: &mut String, prefix: &str, evidence: &[EvidenceLink]) {
    for item in evidence {
        let digest = item.digest.as_deref().unwrap_or("none");
        let _ = writeln!(
            out,
            "{prefix}Evidence [{}] {} (digest: {}) — {}",
            item.kind.as_str(),
            strip_newlines(&item.reference),
            strip_newlines(digest),
            strip_newlines(&item.summary)
        );
    }
}

fn write_evidence_markdown(out: &mut String, evidence: &[EvidenceLink]) {
    for item in evidence {
        let digest = item.digest.as_deref().unwrap_or("none");
        let _ = writeln!(
            out,
            "- [{}] `{}` (digest: `{}`): {}",
            item.kind.as_str(),
            strip_newlines(&item.reference),
            strip_newlines(digest),
            strip_newlines(&item.summary)
        );
    }
}

fn ascii_slug(error_class: &str, short_id: &str) -> String {
    let mut prefix = String::new();
    let mut prev_sep = true;
    for ch in error_class.chars() {
        if ch.is_ascii_alphanumeric() {
            prefix.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            prefix.push('_');
            prev_sep = true;
        }
        if prefix.len() >= 28 {
            break;
        }
    }
    let prefix = prefix.trim_matches('_');
    if prefix.is_empty() {
        format!("sig_{short_id}")
    } else {
        format!("{prefix}_{short_id}")
    }
}

fn is_policy_error_class(error_class: &str) -> bool {
    let lower = error_class.to_lowercase();
    [
        "scope",
        "policy",
        "budget",
        "sandbox",
        "secret",
        "forbidden",
        "unauthorized",
        "permission",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn mentions_policy_rule(comment: &str) -> bool {
    let lower = comment.to_lowercase();
    [
        "policy",
        "scope",
        "budget",
        "secret",
        "permission",
        "allowlist",
        "מדיניות",
        "הרשאה",
        "היקף",
        "תקציב",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn touches_sensitive_area(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "policy",
        "policies/",
        "gate",
        "budget",
        "pairing",
        "sandbox",
        "guard",
        "secret",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn yaml_escape(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

fn strip_newlines(input: &str) -> String {
    input.replace(['\r', '\n'], " ")
}

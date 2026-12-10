//! Token comparison of recorded sessions: the files a session read in full
//! without a pack against the pack built for the same step.
//!
//! Both sides use [`crate::tokens::estimate`]. Completion fields are supplied
//! by the caller and are not authenticated evidence; they are diagnostic only.

use crate::decisions::Decision;
use crate::index::RepoIndex;
use crate::pack::{Budget, Evidence, PackError, StepSpec, build_pack};
use crate::tokens::estimate;

/// Caller-supplied label for a session's verdicts. This is diagnostic metadata,
/// not authenticated provenance: callers can construct either value. The
/// feature decision therefore does not trust this label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionSource {
    /// Verdicts recorded from the gate runner (or its recorded replay).
    Recorded,
    /// Verdicts synthesized for a test or a dry run: not evidence.
    #[default]
    Synthetic,
}

/// One session, recorded or synthesized, used for a token comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub step: StepSpec,
    pub evidence: Vec<Evidence>,
    pub decisions: Vec<Decision>,
    /// Repository paths the session read in full.
    pub files_read: Vec<String>,
    /// Caller-supplied verdict fields, counted only for diagnostics. These
    /// values are not proof that the gate runner recorded the outcomes.
    pub verified_baseline: bool,
    pub verified_with_pack: bool,
    /// Where the verdicts came from.
    pub source: SessionSource,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// Sessions compared, in total (recorded and synthetic).
    pub sessions: usize,
    /// Sessions labeled as recorded by the caller. Informational only and not
    /// evidence that can enable the feature.
    pub recorded_sessions: usize,
    pub baseline_tokens: u64,
    pub pack_tokens: u64,
    /// Verified completions among recorded sessions only.
    pub verified_baseline: usize,
    pub verified_with_pack: usize,
}

impl Comparison {
    /// Pack tokens as a share of baseline tokens, in per mille.
    pub fn ratio_permille(&self) -> u64 {
        (self.pack_tokens * 1000)
            .checked_div(self.baseline_tokens)
            .unwrap_or(0)
    }
}

pub fn compare(
    index: &RepoIndex,
    sessions: &[Recorded],
    budget: &Budget,
) -> Result<Comparison, PackError> {
    let mut c = Comparison {
        sessions: sessions.len(),
        ..Comparison::default()
    };
    for s in sessions {
        let mut base = estimate(&s.step.goal) + estimate(&s.step.title);
        for e in &s.evidence {
            base += estimate(&e.text);
        }
        for path in &s.files_read {
            if let Some(pos) = index.position(path) {
                if let Ok(text) = index.read_verified(pos) {
                    base += estimate(&text);
                }
            }
        }
        c.baseline_tokens += u64::from(base);
        c.pack_tokens += u64::from(
            build_pack(index, &s.step, &s.decisions, &s.evidence, budget)?
                .receipt
                .tokens,
        );
        if s.source == SessionSource::Recorded {
            c.recorded_sessions += 1;
            c.verified_baseline += usize::from(s.verified_baseline);
            c.verified_with_pack += usize::from(s.verified_with_pack);
        }
    }
    Ok(c)
}

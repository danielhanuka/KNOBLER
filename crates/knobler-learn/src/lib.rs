//! Learning and self-improvement subsystems for KNOBLER.
//!
//! - [`compound`] is the LRN-01 compounding loop: failed gates and owner
//!   rejections become owner-reviewable proposals on the second occurrence.
//! - [`routines`] is ORC-08 / PRJ-04: standing objectives schedule crash
//!   fuzzing, duplicate unification, dead-code removal and dependency watch.
//!   Crash reports, test failures and CI failures link build → commit and
//!   reproduce in a git worktree. Fixes are filed only after the gates pass.
//!   Exploration spends USD 0.
//!
//! Implements the LRN-01 compounding loop in [`compound`] and the LRN-02
//! zero-cost eval harness and guarded skill lifecycle in [`evals`].
//! Implements the LRN-01 compounding loop in [`compound`], the LRN-02
//! zero-cost eval harness and guarded skill lifecycle in [`evals`], and the
//! LRN-04 technology watch in [`intel`].

pub mod compound;
pub mod routines;

/// Academy concepts, lessons, mastery and disposable exercises.
pub mod academy;

/// Golden/holdout evaluation and rollback-safe skill promotion.
pub mod evals;

/// Pinned-upstream technology intelligence.
pub mod intel;

/// LRN-03 learned router: verified outcomes, zero-cost exploration, baseline fallback.
pub mod router;

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-learn";

#[cfg(test)]
mod tests {
    #[test]
    fn crate_links() {
        assert_eq!(super::NAME, "knobler-learn");
    }
}

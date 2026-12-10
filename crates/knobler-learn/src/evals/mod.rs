//! Eval harness and guarded skill lifecycle (LRN-02, T81).
//!
//! Proposals are evaluated in isolation with golden and private holdout suites.
//! Every forward transition consumes a fresh comparison and independent review;
//! promotion requires a strict holdout win. Sensitive paths additionally need
//! explicit owner approval. Rollback restores the prior artifact in one command.

pub mod corpus;
pub mod guard;
pub mod harness;
pub mod lifecycle;
mod state;
pub mod types;

pub use corpus::{EvalCorpus, EvalWorkItem};
pub use guard::proposal_requires_owner_approval;
pub use harness::{EvalAdapter, EvalHarness, ReplayAdapter, artifact_digest};
pub use lifecycle::{
    BaselineInput, OwnerApprovalInput, ProposalInput, ReviewInput, SkillLifecycle,
};
pub use state::{LifecycleState, Skill};
pub use types::{
    AdapterAttestation, AdapterKind, EvalComparison, EvalError, Identity, IndependentReview,
    MAX_CANARY_BASIS_POINTS, OwnerApproval, Result, RollbackDrill, RollbackRecord, Score,
    SkillStage, SkillVersion, TransitionRecord,
};

//! Compounding loop (LRN-01, T80).
//!
//! Records every failed verification gate and every owner rejection (plan
//! revision requested or diff hunk rejected with a comment) with a normalized
//! signature `(error_class, file_kind, step_type)` in the hash-chained journal.
//! On the second occurrence of a signature, drafts an owner-reviewable proposal
//! (regression test, policy rule, or skill) with linked evidence and Hebrew
//! approval-center text.

pub mod draft;
pub mod gate_evidence;
pub mod signature;
pub mod store;
pub mod types;

pub use draft::{LRI, PDI, contains_bidi_control, isolate_ltr, select_proposal_kind};
pub use gate_evidence::{ParsedGateFailure, evidence_link_from_gate_file, parse_gate_evidence};
pub use signature::{
    NormalizedSignature, compute_signature_id, normalize_error_class, normalize_file_kind,
    normalize_gate_error_class, normalize_gate_name, normalize_rejection_error_class,
    normalize_step_type,
};
pub use store::{
    CompoundingLoop, EVENT_GATE_FAILURE, EVENT_OWNER_REJECTION, EVENT_PROPOSAL_DECIDED,
    EVENT_PROPOSAL_DRAFTED, EVENT_PROPOSAL_UPDATED, GateEvidenceBatchInput,
    ProjectCompoundingState,
};
pub use types::{
    CompoundError, CompoundingRecord, EvidenceKind, EvidenceLink, GateFailureInput,
    HebrewProposalSummary, OwnerDecision, OwnerDecisionKind, OwnerRejectionInput, Proposal,
    ProposalAction, ProposalDraft, ProposalKind, ProposalStatus, RecordOutcome, RejectionKind,
    SignalKind,
};

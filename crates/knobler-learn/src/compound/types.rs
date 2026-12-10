//! Domain types, validation errors, and dependency-free JSON codecs for the
//! LRN-01 compounding loop.

use std::fmt;
use std::io;

use knobler_proto::{Object, Value, Wire};
use sha2::{Digest, Sha256};

use super::signature::NormalizedSignature;

/// Errors produced by the compounding loop.
#[derive(Debug)]
pub enum CompoundError {
    Store(knobler_store::Error),
    Io(io::Error),
    Validation(&'static str),
    Codec(String),
    ProposalNotFound(String),
    InvalidTransition(&'static str),
    OperationConflict(&'static str),
}

impl fmt::Display for CompoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => write!(f, "store error: {error}"),
            Self::Io(error) => write!(f, "io error: {error}"),
            Self::Validation(detail) => write!(f, "validation error: {detail}"),
            Self::Codec(detail) => write!(f, "codec error: {detail}"),
            Self::ProposalNotFound(id) => write!(f, "proposal not found: {id}"),
            Self::InvalidTransition(detail) => write!(f, "invalid proposal transition: {detail}"),
            Self::OperationConflict(detail) => write!(f, "operation conflict: {detail}"),
        }
    }
}

impl std::error::Error for CompoundError {}

impl From<knobler_store::Error> for CompoundError {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

impl From<io::Error> for CompoundError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Kind of evidence attached to a compounding record or proposal.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum EvidenceKind {
    GateLog,
    JournalEvent,
    Receipt,
    PlanRevision,
    DiffHunk,
    Attachment,
}

impl EvidenceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GateLog => "gate_log",
            Self::JournalEvent => "journal_event",
            Self::Receipt => "receipt",
            Self::PlanRevision => "plan_revision",
            Self::DiffHunk => "diff_hunk",
            Self::Attachment => "attachment",
        }
    }
}

impl Wire for EvidenceKind {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "gate_log" => Ok(Self::GateLog),
            "journal_event" => Ok(Self::JournalEvent),
            "receipt" => Ok(Self::Receipt),
            "plan_revision" => Ok(Self::PlanRevision),
            "diff_hunk" => Ok(Self::DiffHunk),
            "attachment" => Ok(Self::Attachment),
            _ => Err("unknown EvidenceKind".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// Verifiable pointer to evidence that backs a failure, rejection, or proposal.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EvidenceLink {
    pub kind: EvidenceKind,
    /// Stable path, journal sequence, receipt ID, or hunk reference.
    pub reference: String,
    /// Optional content digest (e.g. `sha256:<hex>`).
    pub digest: Option<String>,
    /// Short factual description of what this evidence shows.
    pub summary: String,
}

impl EvidenceLink {
    /// Deterministic fingerprint used to deduplicate evidence and detect new
    /// evidence after a proposal has been declined.
    pub fn fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"KNOBLER compound evidence v1\0");
        let kind = self.kind.as_str();
        hasher.update((kind.len() as u64).to_be_bytes());
        hasher.update(kind.as_bytes());
        hasher.update((self.reference.len() as u64).to_be_bytes());
        hasher.update(self.reference.as_bytes());
        match &self.digest {
            None => hasher.update([0]),
            Some(digest) => {
                hasher.update([1]);
                hasher.update((digest.len() as u64).to_be_bytes());
                hasher.update(digest.as_bytes());
            }
        }
        hasher.update((self.summary.len() as u64).to_be_bytes());
        hasher.update(self.summary.as_bytes());
        hex(&hasher.finalize())
    }
}

impl Wire for EvidenceLink {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            kind: required_field(object, "kind")?,
            reference: required_field(object, "reference")?,
            digest: optional_field(object, "digest")?,
            summary: required_field(object, "summary")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind".into(), self.kind.encode());
        object.insert("reference".into(), self.reference.encode());
        if let Some(digest) = &self.digest {
            object.insert("digest".into(), digest.encode());
        }
        object.insert("summary".into(), self.summary.encode());
        Value::Object(object)
    }
}

/// The two owner-rejection signals defined in LRN-01 and `docs/LEARNING_SYSTEM.md`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RejectionKind {
    PlanRevisionAsked {
        plan_id: String,
        plan_revision: u64,
    },
    HunkRejected {
        file_path: String,
        hunk_ref: String,
        step_id: Option<String>,
    },
}

impl RejectionKind {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::PlanRevisionAsked { .. } => "plan_revision",
            Self::HunkRejected { .. } => "hunk_rejected",
        }
    }
}

impl Wire for RejectionKind {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        let kind: String = required_field(object, "type")?;
        match kind.as_str() {
            "plan_revision_asked" => Ok(Self::PlanRevisionAsked {
                plan_id: required_field(object, "plan_id")?,
                plan_revision: required_field(object, "plan_revision")?,
            }),
            "hunk_rejected" => Ok(Self::HunkRejected {
                file_path: required_field(object, "file_path")?,
                hunk_ref: required_field(object, "hunk_ref")?,
                step_id: optional_field(object, "step_id")?,
            }),
            _ => Err("unknown RejectionKind".into()),
        }
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        match self {
            Self::PlanRevisionAsked {
                plan_id,
                plan_revision,
            } => {
                object.insert("type".into(), Value::String("plan_revision_asked".into()));
                object.insert("plan_id".into(), plan_id.encode());
                object.insert("plan_revision".into(), plan_revision.encode());
            }
            Self::HunkRejected {
                file_path,
                hunk_ref,
                step_id,
            } => {
                object.insert("type".into(), Value::String("hunk_rejected".into()));
                object.insert("file_path".into(), file_path.encode());
                object.insert("hunk_ref".into(), hunk_ref.encode());
                if let Some(step_id) = step_id {
                    object.insert("step_id".into(), step_id.encode());
                }
            }
        }
        Value::Object(object)
    }
}

/// Whether a compounding record originated from a failed gate or an owner rejection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SignalKind {
    GateFailure {
        gate: String,
        detail: String,
    },
    OwnerRejection {
        rejection: RejectionKind,
        comment: String,
    },
}

impl Wire for SignalKind {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        let kind: String = required_field(object, "signal")?;
        match kind.as_str() {
            "gate_failure" => Ok(Self::GateFailure {
                gate: required_field(object, "gate")?,
                detail: required_field(object, "detail")?,
            }),
            "owner_rejection" => Ok(Self::OwnerRejection {
                rejection: required_field(object, "rejection")?,
                comment: required_field(object, "comment")?,
            }),
            _ => Err("unknown SignalKind".into()),
        }
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        match self {
            Self::GateFailure { gate, detail } => {
                object.insert("signal".into(), Value::String("gate_failure".into()));
                object.insert("gate".into(), gate.encode());
                object.insert("detail".into(), detail.encode());
            }
            Self::OwnerRejection { rejection, comment } => {
                object.insert("signal".into(), Value::String("owner_rejection".into()));
                object.insert("rejection".into(), rejection.encode());
                object.insert("comment".into(), comment.encode());
            }
        }
        Value::Object(object)
    }
}

/// Durable failure or owner-rejection record stored in the hash-chained journal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompoundingRecord {
    pub record_id: String,
    pub project_id: String,
    pub op_id: String,
    pub journal_seq: i64,
    pub recorded_at: String,
    pub task_family: String,
    pub provider: String,
    pub harness_digest: String,
    pub context_pack_digest: String,
    pub signal: SignalKind,
    pub signature: NormalizedSignature,
    pub evidence_links: Vec<EvidenceLink>,
}

impl Wire for CompoundingRecord {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            record_id: required_field(object, "record_id")?,
            project_id: required_field(object, "project_id")?,
            op_id: required_field(object, "op_id")?,
            journal_seq: optional_field(object, "journal_seq")?.unwrap_or(0),
            recorded_at: required_field(object, "recorded_at")?,
            task_family: required_field(object, "task_family")?,
            provider: required_field(object, "provider")?,
            harness_digest: required_field(object, "harness_digest")?,
            context_pack_digest: required_field(object, "context_pack_digest")?,
            signal: required_field(object, "signal")?,
            signature: required_field(object, "signature")?,
            evidence_links: required_field(object, "evidence_links")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("record_id".into(), self.record_id.encode());
        object.insert("project_id".into(), self.project_id.encode());
        object.insert("op_id".into(), self.op_id.encode());
        object.insert("journal_seq".into(), self.journal_seq.encode());
        object.insert("recorded_at".into(), self.recorded_at.encode());
        object.insert("task_family".into(), self.task_family.encode());
        object.insert("provider".into(), self.provider.encode());
        object.insert("harness_digest".into(), self.harness_digest.encode());
        object.insert(
            "context_pack_digest".into(),
            self.context_pack_digest.encode(),
        );
        object.insert("signal".into(), self.signal.encode());
        object.insert("signature".into(), self.signature.encode());
        object.insert("evidence_links".into(), self.evidence_links.encode());
        Value::Object(object)
    }
}

/// Input for recording a failed verification gate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GateFailureInput {
    pub project_id: String,
    pub op_id: String,
    pub recorded_at: String,
    pub task_family: String,
    pub provider: String,
    pub harness_digest: String,
    pub context_pack_digest: String,
    pub gate: String,
    pub detail: String,
    /// Optional explicit error class; when `None`, derived deterministically
    /// from `gate` and `detail`.
    pub error_class: Option<String>,
    /// File path or kind associated with the failing step.
    pub file_kind_or_path: Option<String>,
    pub step_type: String,
    pub evidence_links: Vec<EvidenceLink>,
}

/// Input for recording an owner rejection (plan revision asked or hunk rejected
/// with a comment).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnerRejectionInput {
    pub project_id: String,
    pub op_id: String,
    pub recorded_at: String,
    pub task_family: String,
    pub provider: String,
    pub harness_digest: String,
    pub context_pack_digest: String,
    pub rejection: RejectionKind,
    pub comment: String,
    /// Optional explicit error class; when `None`, derived deterministically
    /// from the rejection kind and owner comment.
    pub error_class: Option<String>,
    /// Optional explicit file kind; defaults to the rejected hunk path or `"plan"`.
    pub file_kind_or_path: Option<String>,
    pub step_type: String,
    pub evidence_links: Vec<EvidenceLink>,
}

/// Kind of artifact drafted by a compounding proposal.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ProposalKind {
    Test,
    PolicyRule,
    Skill,
}

impl ProposalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::PolicyRule => "policy_rule",
            Self::Skill => "skill",
        }
    }
}

impl Wire for ProposalKind {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "test" => Ok(Self::Test),
            "policy_rule" => Ok(Self::PolicyRule),
            "skill" => Ok(Self::Skill),
            _ => Err("unknown ProposalKind".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// Review status of an owner-reviewable compounding proposal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProposalStatus {
    PendingReview,
    Approved,
    EditedAndApproved,
    Declined,
}

impl ProposalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PendingReview => "pending_review",
            Self::Approved => "approved",
            Self::EditedAndApproved => "edited_and_approved",
            Self::Declined => "declined",
        }
    }
}

impl Wire for ProposalStatus {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "pending_review" => Ok(Self::PendingReview),
            "approved" => Ok(Self::Approved),
            "edited_and_approved" => Ok(Self::EditedAndApproved),
            "declined" => Ok(Self::Declined),
            _ => Err("unknown ProposalStatus".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// Draft artifact prepared for an isolated worktree; never written directly to
/// the live repository or active harness.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposalDraft {
    /// Repository- or harness-relative target path (no directional isolates).
    pub target_path: String,
    /// Suggested isolated worktree path/branch hint for materialization.
    pub isolated_worktree_hint: String,
    /// Draft content (regression test, YAML policy rule, or `SKILL.md`).
    pub artifact_content: String,
    /// True when the change touches policy, gates, budget, pairing, or the
    /// learning guard (always requires explicit owner approval under LRN-02).
    pub touches_sensitive_guard: bool,
}

impl Wire for ProposalDraft {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            target_path: required_field(object, "target_path")?,
            isolated_worktree_hint: required_field(object, "isolated_worktree_hint")?,
            artifact_content: required_field(object, "artifact_content")?,
            touches_sensitive_guard: required_field(object, "touches_sensitive_guard")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("target_path".into(), self.target_path.encode());
        object.insert(
            "isolated_worktree_hint".into(),
            self.isolated_worktree_hint.encode(),
        );
        object.insert("artifact_content".into(), self.artifact_content.encode());
        object.insert(
            "touches_sensitive_guard".into(),
            self.touches_sensitive_guard.encode(),
        );
        Value::Object(object)
    }
}

/// Hebrew approval-center summary following `docs/LEARNING_SYSTEM.md` and
/// `docs/HEBREW_UX.md` (with BiDi-isolated technical values).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HebrewProposalSummary {
    pub title: String,
    pub what_failed: String,
    pub what_is_proposed: String,
    pub how_it_was_checked: String,
}

impl Wire for HebrewProposalSummary {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            title: required_field(object, "title")?,
            what_failed: required_field(object, "what_failed")?,
            what_is_proposed: required_field(object, "what_is_proposed")?,
            how_it_was_checked: required_field(object, "how_it_was_checked")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("title".into(), self.title.encode());
        object.insert("what_failed".into(), self.what_failed.encode());
        object.insert("what_is_proposed".into(), self.what_is_proposed.encode());
        object.insert(
            "how_it_was_checked".into(),
            self.how_it_was_checked.encode(),
        );
        Value::Object(object)
    }
}

/// Owner decision action on a proposal in the approvals center.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnerDecisionKind {
    Approve,
    EditAndApprove,
    Decline,
}

impl OwnerDecisionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::EditAndApprove => "edit_and_approve",
            Self::Decline => "decline",
        }
    }
}

impl Wire for OwnerDecisionKind {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "approve" => Ok(Self::Approve),
            "edit_and_approve" => Ok(Self::EditAndApprove),
            "decline" => Ok(Self::Decline),
            _ => Err("unknown OwnerDecisionKind".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// Recorded owner review decision for a proposal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnerDecision {
    pub op_id: String,
    pub action: OwnerDecisionKind,
    pub decided_at: String,
    pub decided_seq: i64,
    pub comment: Option<String>,
    pub edited_content: Option<String>,
}

impl Wire for OwnerDecision {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            op_id: required_field(object, "op_id")?,
            action: required_field(object, "action")?,
            decided_at: required_field(object, "decided_at")?,
            decided_seq: optional_field(object, "decided_seq")?.unwrap_or(0),
            comment: optional_field(object, "comment")?,
            edited_content: optional_field(object, "edited_content")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("op_id".into(), self.op_id.encode());
        object.insert("action".into(), self.action.encode());
        object.insert("decided_at".into(), self.decided_at.encode());
        object.insert("decided_seq".into(), self.decided_seq.encode());
        if let Some(comment) = &self.comment {
            object.insert("comment".into(), comment.encode());
        }
        if let Some(edited_content) = &self.edited_content {
            object.insert("edited_content".into(), edited_content.encode());
        }
        Value::Object(object)
    }
}

/// Owner-reviewable proposal drafted on the second occurrence of a normalized
/// failure or owner-rejection signature.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub proposal_id: String,
    pub project_id: String,
    pub rev: i64,
    pub generation: u64,
    pub signature: NormalizedSignature,
    pub kind: ProposalKind,
    pub status: ProposalStatus,
    pub draft: ProposalDraft,
    pub hebrew_review: HebrewProposalSummary,
    pub evidence: Vec<EvidenceLink>,
    pub source_record_ids: Vec<String>,
    pub source_journal_seqs: Vec<i64>,
    pub occurrence_count: u64,
    pub created_at: String,
    pub updated_at: String,
    pub owner_decision: Option<OwnerDecision>,
    /// Evidence fingerprints already seen when the owner declined this proposal.
    pub declined_evidence_fingerprints: Vec<String>,
}

impl Wire for Proposal {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            proposal_id: required_field(object, "proposal_id")?,
            project_id: required_field(object, "project_id")?,
            rev: optional_field(object, "rev")?.unwrap_or(0),
            generation: required_field(object, "generation")?,
            signature: required_field(object, "signature")?,
            kind: required_field(object, "kind")?,
            status: required_field(object, "status")?,
            draft: required_field(object, "draft")?,
            hebrew_review: required_field(object, "hebrew_review")?,
            evidence: required_field(object, "evidence")?,
            source_record_ids: required_field(object, "source_record_ids")?,
            source_journal_seqs: required_field(object, "source_journal_seqs")?,
            occurrence_count: required_field(object, "occurrence_count")?,
            created_at: required_field(object, "created_at")?,
            updated_at: required_field(object, "updated_at")?,
            owner_decision: optional_field(object, "owner_decision")?,
            declined_evidence_fingerprints: optional_field(
                object,
                "declined_evidence_fingerprints",
            )?
            .unwrap_or_default(),
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("proposal_id".into(), self.proposal_id.encode());
        object.insert("project_id".into(), self.project_id.encode());
        object.insert("rev".into(), self.rev.encode());
        object.insert("generation".into(), self.generation.encode());
        object.insert("signature".into(), self.signature.encode());
        object.insert("kind".into(), self.kind.encode());
        object.insert("status".into(), self.status.encode());
        object.insert("draft".into(), self.draft.encode());
        object.insert("hebrew_review".into(), self.hebrew_review.encode());
        object.insert("evidence".into(), self.evidence.encode());
        object.insert(
            "source_record_ids".into(),
            self.source_record_ids.encode(),
        );
        object.insert(
            "source_journal_seqs".into(),
            self.source_journal_seqs.encode(),
        );
        object.insert("occurrence_count".into(), self.occurrence_count.encode());
        object.insert("created_at".into(), self.created_at.encode());
        object.insert("updated_at".into(), self.updated_at.encode());
        if let Some(decision) = &self.owner_decision {
            object.insert("owner_decision".into(), decision.encode());
        }
        object.insert(
            "declined_evidence_fingerprints".into(),
            self.declined_evidence_fingerprints.encode(),
        );
        Value::Object(object)
    }
}

/// Effect of recording a failure or owner rejection on proposals.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProposalAction {
    /// First occurrence (or first post-approval occurrence): recorded only.
    None,
    /// Second occurrence (or new evidence after decline): drafted a new proposal.
    Drafted,
    /// Additional occurrence linked into an already-pending proposal.
    UpdatedPending,
    /// Signature was declined by the owner and no new evidence was supplied.
    SuppressedDeclined,
    /// Idempotent retry of an already-recorded operation ID.
    IdempotentReplay,
}

/// Result returned when recording a gate failure or owner rejection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordOutcome {
    pub record: CompoundingRecord,
    pub occurrence_count: u64,
    pub proposal: Option<Proposal>,
    pub proposal_action: ProposalAction,
}

pub(crate) fn required_field<T: Wire>(object: &Object, key: &str) -> Result<T, String> {
    optional_field(object, key)?.ok_or_else(|| format!("missing {key}"))
}

pub(crate) fn optional_field<T: Wire>(object: &Object, key: &str) -> Result<Option<T>, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => T::decode(value)
            .map(Some)
            .map_err(|error| format!("{key}: {error}")),
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

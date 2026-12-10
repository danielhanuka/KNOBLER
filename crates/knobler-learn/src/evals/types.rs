//! Shared types for deterministic evaluation and the guarded skill lifecycle.

use std::fmt;
use std::io;

use knobler_proto::{Object, Value, Wire};

/// Maximum canary share: ten percent of eligible tasks.
pub const MAX_CANARY_BASIS_POINTS: u16 = 1_000;

/// Errors produced by the eval harness or lifecycle guard.
#[derive(Debug)]
pub enum EvalError {
    Io(io::Error),
    Store(knobler_store::Error),
    Codec(String),
    Validation(String),
    Adapter(String),
    NotFound(String),
    Conflict(String),
    InvalidTransition(String),
    OwnerApprovalRequired(String),
    IndependentReviewRequired(String),
    RollbackDrillRequired(String),
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "eval I/O error: {error}"),
            Self::Store(error) => write!(f, "eval store error: {error}"),
            Self::Codec(detail) => write!(f, "eval codec error: {detail}"),
            Self::Validation(detail) => write!(f, "eval validation error: {detail}"),
            Self::Adapter(detail) => write!(f, "eval adapter error: {detail}"),
            Self::NotFound(detail) => write!(f, "eval object not found: {detail}"),
            Self::Conflict(detail) => write!(f, "eval operation conflict: {detail}"),
            Self::InvalidTransition(detail) => write!(f, "invalid skill transition: {detail}"),
            Self::OwnerApprovalRequired(detail) => write!(f, "owner approval required: {detail}"),
            Self::IndependentReviewRequired(detail) => {
                write!(f, "independent review required: {detail}")
            }
            Self::RollbackDrillRequired(detail) => write!(f, "rollback drill required: {detail}"),
        }
    }
}

impl std::error::Error for EvalError {}

impl From<io::Error> for EvalError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<knobler_store::Error> for EvalError {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

pub type Result<T> = std::result::Result<T, EvalError>;

/// Executor/provider identity used to enforce reviewer independence.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Identity {
    pub executor: String,
    pub provider: String,
}

impl Identity {
    pub fn new(executor: &str, provider: &str) -> Self {
        Self {
            executor: executor.into(),
            provider: provider.into(),
        }
    }

    pub(crate) fn validate(&self) -> Result<()> {
        non_empty(&self.executor, "identity executor")?;
        non_empty(&self.provider, "identity provider")
    }
}

impl Wire for Identity {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            executor: required(object, "executor")?,
            provider: required(object, "provider")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("executor", self.executor.encode()),
            ("provider", self.provider.encode()),
        ])
    }
}

/// Adapter classes accepted at the eval execution boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdapterKind {
    Sim,
    ZeroCostEligible,
    Metered,
    Unknown,
}

impl AdapterKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sim => "sim",
            Self::ZeroCostEligible => "zero_cost_eligible",
            Self::Metered => "metered",
            Self::Unknown => "unknown",
        }
    }
}

impl Wire for AdapterKind {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        match String::decode(value)?.as_str() {
            "sim" => Ok(Self::Sim),
            "zero_cost_eligible" => Ok(Self::ZeroCostEligible),
            "metered" => Ok(Self::Metered),
            "unknown" => Ok(Self::Unknown),
            _ => Err("unknown AdapterKind".into()),
        }
    }

    fn encode(&self) -> Value {
        self.as_str().to_owned().encode()
    }
}

/// Cost declaration checked before an adapter is called. Nonzero, metered and
/// unknown billing paths fail closed and therefore cannot spend during evals.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdapterAttestation {
    pub name: String,
    pub kind: AdapterKind,
    pub max_cost_usd_micros: u64,
}

impl AdapterAttestation {
    pub fn sim(name: &str) -> Self {
        Self {
            name: name.into(),
            kind: AdapterKind::Sim,
            max_cost_usd_micros: 0,
        }
    }

    pub fn zero_cost(name: &str) -> Self {
        Self {
            name: name.into(),
            kind: AdapterKind::ZeroCostEligible,
            max_cost_usd_micros: 0,
        }
    }

    pub(crate) fn validate_zero_cost(&self) -> Result<()> {
        non_empty(&self.name, "adapter name")?;
        if self.max_cost_usd_micros != 0
            || !matches!(self.kind, AdapterKind::Sim | AdapterKind::ZeroCostEligible)
        {
            return Err(EvalError::Adapter(format!(
                "adapter `{}` is not a sim or declared zero-cost eligible adapter",
                self.name
            )));
        }
        Ok(())
    }
}

impl Wire for AdapterAttestation {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            name: required(object, "name")?,
            kind: required(object, "kind")?,
            max_cost_usd_micros: required(object, "max_cost_usd_micros")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("name", self.name.encode()),
            ("kind", self.kind.encode()),
            ("max_cost_usd_micros", self.max_cost_usd_micros.encode()),
        ])
    }
}

/// Aggregate score only: hidden task contents and per-task holdout outcomes are
/// deliberately not exposed in comparison results.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Score {
    pub passed: u32,
    pub total: u32,
}

impl Score {
    pub fn millionths(self) -> u64 {
        if self.total == 0 {
            0
        } else {
            u64::from(self.passed) * 1_000_000 / u64::from(self.total)
        }
    }
}

impl Wire for Score {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            passed: u32::try_from(required::<u64>(object, "passed")?)
                .map_err(|_| "passed exceeds u32".to_owned())?,
            total: u32::try_from(required::<u64>(object, "total")?)
                .map_err(|_| "total exceeds u32".to_owned())?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("passed", u64::from(self.passed).encode()),
            ("total", u64::from(self.total).encode()),
        ])
    }
}

/// Stages in the LRN-02 lifecycle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkillStage {
    Draft,
    Shadow,
    Canary,
    Active,
    Retired,
}

impl SkillStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Shadow => "shadow",
            Self::Canary => "canary",
            Self::Active => "active",
            Self::Retired => "retired",
        }
    }
}

impl Wire for SkillStage {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        match String::decode(value)?.as_str() {
            "draft" => Ok(Self::Draft),
            "shadow" => Ok(Self::Shadow),
            "canary" => Ok(Self::Canary),
            "active" => Ok(Self::Active),
            "retired" => Ok(Self::Retired),
            _ => Err("unknown SkillStage".into()),
        }
    }

    fn encode(&self) -> Value {
        self.as_str().to_owned().encode()
    }
}

/// Immutable artifact and proposal provenance plus its mutable lifecycle stage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkillVersion {
    pub skill_id: String,
    pub version: String,
    pub proposal_id: Option<String>,
    pub artifact: String,
    pub artifact_sha256: String,
    pub touched_paths: Vec<String>,
    pub sensitive: bool,
    pub author: Option<Identity>,
    pub isolated_worktree: Option<String>,
    pub base_revision: Option<String>,
    pub stage: SkillStage,
    pub canary_basis_points: Option<u16>,
    pub previous_active: Option<String>,
    pub created_at: String,
}

impl Wire for SkillVersion {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            skill_id: required(object, "skill_id")?,
            version: required(object, "version")?,
            proposal_id: optional(object, "proposal_id")?,
            artifact: required(object, "artifact")?,
            artifact_sha256: required(object, "artifact_sha256")?,
            touched_paths: required(object, "touched_paths")?,
            sensitive: required(object, "sensitive")?,
            author: optional(object, "author")?,
            isolated_worktree: optional(object, "isolated_worktree")?,
            base_revision: optional(object, "base_revision")?,
            stage: required(object, "stage")?,
            canary_basis_points: optional_u16(object, "canary_basis_points")?,
            previous_active: optional(object, "previous_active")?,
            created_at: required(object, "created_at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("skill_id", self.skill_id.encode()),
            ("version", self.version.encode()),
            ("proposal_id", encode_option(&self.proposal_id)),
            ("artifact", self.artifact.encode()),
            ("artifact_sha256", self.artifact_sha256.encode()),
            ("touched_paths", self.touched_paths.encode()),
            ("sensitive", self.sensitive.encode()),
            ("author", encode_option(&self.author)),
            ("isolated_worktree", encode_option(&self.isolated_worktree)),
            ("base_revision", encode_option(&self.base_revision)),
            ("stage", self.stage.encode()),
            (
                "canary_basis_points",
                encode_option(&self.canary_basis_points.map(u64::from)),
            ),
            ("previous_active", encode_option(&self.previous_active)),
            ("created_at", self.created_at.encode()),
        ])
    }
}

/// One baseline/candidate eval comparison, bound to exact artifact digests and
/// one corpus digest. Constructed by the harness, not by proposal code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvalComparison {
    pub comparison_id: String,
    pub skill_id: String,
    pub candidate_version: String,
    pub candidate_sha256: String,
    pub baseline_version: String,
    pub baseline_sha256: String,
    pub corpus_sha256: String,
    pub golden_candidate: Score,
    pub golden_baseline: Score,
    pub holdout_candidate: Score,
    pub holdout_baseline: Score,
    pub candidate_adapter: AdapterAttestation,
    pub baseline_adapter: AdapterAttestation,
    pub order: u64,
    pub recorded_at: String,
}

impl EvalComparison {
    /// Golden must not regress and holdout must improve strictly. Since both
    /// runs use the same validated corpus, comparing pass counts is exact.
    pub fn beats_baseline(&self) -> bool {
        self.golden_candidate.total == self.golden_baseline.total
            && self.holdout_candidate.total == self.holdout_baseline.total
            && self.golden_candidate.passed >= self.golden_baseline.passed
            && self.holdout_candidate.passed > self.holdout_baseline.passed
    }
}

impl Wire for EvalComparison {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            comparison_id: required(object, "comparison_id")?,
            skill_id: required(object, "skill_id")?,
            candidate_version: required(object, "candidate_version")?,
            candidate_sha256: required(object, "candidate_sha256")?,
            baseline_version: required(object, "baseline_version")?,
            baseline_sha256: required(object, "baseline_sha256")?,
            corpus_sha256: required(object, "corpus_sha256")?,
            golden_candidate: required(object, "golden_candidate")?,
            golden_baseline: required(object, "golden_baseline")?,
            holdout_candidate: required(object, "holdout_candidate")?,
            holdout_baseline: required(object, "holdout_baseline")?,
            candidate_adapter: required(object, "candidate_adapter")?,
            baseline_adapter: required(object, "baseline_adapter")?,
            order: required(object, "order")?,
            recorded_at: required(object, "recorded_at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("comparison_id", self.comparison_id.encode()),
            ("skill_id", self.skill_id.encode()),
            ("candidate_version", self.candidate_version.encode()),
            ("candidate_sha256", self.candidate_sha256.encode()),
            ("baseline_version", self.baseline_version.encode()),
            ("baseline_sha256", self.baseline_sha256.encode()),
            ("corpus_sha256", self.corpus_sha256.encode()),
            ("golden_candidate", self.golden_candidate.encode()),
            ("golden_baseline", self.golden_baseline.encode()),
            ("holdout_candidate", self.holdout_candidate.encode()),
            ("holdout_baseline", self.holdout_baseline.encode()),
            ("candidate_adapter", self.candidate_adapter.encode()),
            ("baseline_adapter", self.baseline_adapter.encode()),
            ("order", self.order.encode()),
            ("recorded_at", self.recorded_at.encode()),
        ])
    }
}

/// Independent review of one exact comparison and one intended transition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndependentReview {
    pub review_id: String,
    pub skill_id: String,
    pub candidate_version: String,
    pub candidate_sha256: String,
    pub comparison_id: String,
    pub target: SkillStage,
    pub reviewer: Identity,
    pub passed: bool,
    pub evidence: String,
    pub order: u64,
    pub reviewed_at: String,
}

impl Wire for IndependentReview {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            review_id: required(object, "review_id")?,
            skill_id: required(object, "skill_id")?,
            candidate_version: required(object, "candidate_version")?,
            candidate_sha256: required(object, "candidate_sha256")?,
            comparison_id: required(object, "comparison_id")?,
            target: required(object, "target")?,
            reviewer: required(object, "reviewer")?,
            passed: required(object, "passed")?,
            evidence: required(object, "evidence")?,
            order: required(object, "order")?,
            reviewed_at: required(object, "reviewed_at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("review_id", self.review_id.encode()),
            ("skill_id", self.skill_id.encode()),
            ("candidate_version", self.candidate_version.encode()),
            ("candidate_sha256", self.candidate_sha256.encode()),
            ("comparison_id", self.comparison_id.encode()),
            ("target", self.target.encode()),
            ("reviewer", self.reviewer.encode()),
            ("passed", self.passed.encode()),
            ("evidence", self.evidence.encode()),
            ("order", self.order.encode()),
            ("reviewed_at", self.reviewed_at.encode()),
        ])
    }
}

/// Explicit owner decision bound to the proposal and exact artifact digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnerApproval {
    pub approval_id: String,
    pub skill_id: String,
    pub candidate_version: String,
    pub proposal_id: String,
    pub candidate_sha256: String,
    pub owner_id: String,
    pub decision_reference: String,
    pub approved_at: String,
}

impl Wire for OwnerApproval {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            approval_id: required(object, "approval_id")?,
            skill_id: required(object, "skill_id")?,
            candidate_version: required(object, "candidate_version")?,
            proposal_id: required(object, "proposal_id")?,
            candidate_sha256: required(object, "candidate_sha256")?,
            owner_id: required(object, "owner_id")?,
            decision_reference: required(object, "decision_reference")?,
            approved_at: required(object, "approved_at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("approval_id", self.approval_id.encode()),
            ("skill_id", self.skill_id.encode()),
            ("candidate_version", self.candidate_version.encode()),
            ("proposal_id", self.proposal_id.encode()),
            ("candidate_sha256", self.candidate_sha256.encode()),
            ("owner_id", self.owner_id.encode()),
            ("decision_reference", self.decision_reference.encode()),
            ("approved_at", self.approved_at.encode()),
        ])
    }
}

/// Proof that the production rollback command restored the prior artifact in
/// an isolated store before the candidate's first forward transition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollbackDrill {
    pub drill_id: String,
    pub skill_id: String,
    pub candidate_version: String,
    pub candidate_sha256: String,
    pub baseline_version: String,
    pub baseline_sha256: String,
    pub restored_version: String,
    pub restored_sha256: String,
    pub rollback_order: u64,
    pub verified: bool,
    pub order: u64,
    pub drilled_at: String,
}

impl Wire for RollbackDrill {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            drill_id: required(object, "drill_id")?,
            skill_id: required(object, "skill_id")?,
            candidate_version: required(object, "candidate_version")?,
            candidate_sha256: required(object, "candidate_sha256")?,
            baseline_version: required(object, "baseline_version")?,
            baseline_sha256: required(object, "baseline_sha256")?,
            restored_version: required(object, "restored_version")?,
            restored_sha256: required(object, "restored_sha256")?,
            rollback_order: required(object, "rollback_order")?,
            verified: required(object, "verified")?,
            order: required(object, "order")?,
            drilled_at: required(object, "drilled_at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("drill_id", self.drill_id.encode()),
            ("skill_id", self.skill_id.encode()),
            ("candidate_version", self.candidate_version.encode()),
            ("candidate_sha256", self.candidate_sha256.encode()),
            ("baseline_version", self.baseline_version.encode()),
            ("baseline_sha256", self.baseline_sha256.encode()),
            ("restored_version", self.restored_version.encode()),
            ("restored_sha256", self.restored_sha256.encode()),
            ("rollback_order", self.rollback_order.encode()),
            ("verified", self.verified.encode()),
            ("order", self.order.encode()),
            ("drilled_at", self.drilled_at.encode()),
        ])
    }
}

/// Durable lifecycle transition receipt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransitionRecord {
    pub skill_id: String,
    pub version: String,
    pub from: SkillStage,
    pub to: SkillStage,
    pub comparison_id: String,
    pub review_id: String,
    pub canary_basis_points: Option<u16>,
    pub order: u64,
    pub at: String,
}

impl Wire for TransitionRecord {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            skill_id: required(object, "skill_id")?,
            version: required(object, "version")?,
            from: required(object, "from")?,
            to: required(object, "to")?,
            comparison_id: required(object, "comparison_id")?,
            review_id: required(object, "review_id")?,
            canary_basis_points: optional_u16(object, "canary_basis_points")?,
            order: required(object, "order")?,
            at: required(object, "at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("skill_id", self.skill_id.encode()),
            ("version", self.version.encode()),
            ("from", self.from.encode()),
            ("to", self.to.encode()),
            ("comparison_id", self.comparison_id.encode()),
            ("review_id", self.review_id.encode()),
            (
                "canary_basis_points",
                encode_option(&self.canary_basis_points.map(u64::from)),
            ),
            ("order", self.order.encode()),
            ("at", self.at.encode()),
        ])
    }
}

/// Durable rollback receipt. `restored_sha256` makes artifact restoration
/// independently checkable rather than trusting a stage label.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollbackRecord {
    pub skill_id: String,
    pub rolled_back_version: String,
    pub restored_version: String,
    pub restored_sha256: String,
    pub reason: String,
    pub order: u64,
    pub at: String,
}

impl Wire for RollbackRecord {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            skill_id: required(object, "skill_id")?,
            rolled_back_version: required(object, "rolled_back_version")?,
            restored_version: required(object, "restored_version")?,
            restored_sha256: required(object, "restored_sha256")?,
            reason: required(object, "reason")?,
            order: required(object, "order")?,
            at: required(object, "at")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("skill_id", self.skill_id.encode()),
            ("rolled_back_version", self.rolled_back_version.encode()),
            ("restored_version", self.restored_version.encode()),
            ("restored_sha256", self.restored_sha256.encode()),
            ("reason", self.reason.encode()),
            ("order", self.order.encode()),
            ("at", self.at.encode()),
        ])
    }
}

pub(crate) fn non_empty(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 4096 {
        Err(EvalError::Validation(format!(
            "{field} must be non-empty and at most 4096 bytes"
        )))
    } else {
        Ok(())
    }
}

pub(crate) fn required<T: Wire>(object: &Object, key: &str) -> std::result::Result<T, String> {
    optional(object, key)?.ok_or_else(|| format!("missing {key}"))
}

pub(crate) fn optional<T: Wire>(
    object: &Object,
    key: &str,
) -> std::result::Result<Option<T>, String> {
    match object.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => T::decode(value)
            .map(Some)
            .map_err(|error| format!("{key}: {error}")),
    }
}

pub(crate) fn optional_u16(object: &Object, key: &str) -> std::result::Result<Option<u16>, String> {
    optional::<u64>(object, key)?
        .map(|value| u16::try_from(value).map_err(|_| format!("{key}: value exceeds u16")))
        .transpose()
}

pub(crate) fn encode_option<T: Wire>(value: &Option<T>) -> Value {
    value.as_ref().map_or(Value::Null, Wire::encode)
}

pub(crate) fn object<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Object(
        fields
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

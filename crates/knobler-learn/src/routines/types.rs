//! Domain types for standing objectives, diagnostics linkage and gated proposals.
//!
//! Persisted records use the dependency-free JSON codec. Caller-supplied inputs
//! are plain structs: the clock, the checkout and the advisory snapshot are
//! injected, so a test can replay a minute without touching the network.

use std::fmt;
use std::io;
use std::path::PathBuf;

use knobler_proto::{Object, Value, Wire};

use crate::compound::{EvidenceLink, HebrewProposalSummary};

/// Errors from the routine scheduler, linkage and git reproduction.
#[derive(Debug)]
pub enum RoutineError {
    Store(knobler_store::Error),
    Io(io::Error),
    Validation(&'static str),
    Codec(String),
    Git(String),
    /// A metered or paid exploration was requested. Routines never spend.
    SpendBlocked,
    NotFound(String),
    GateFailed(String),
    OperationConflict(&'static str),
}

impl fmt::Display for RoutineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => write!(f, "store error: {error}"),
            Self::Io(error) => write!(f, "io error: {error}"),
            Self::Validation(detail) => write!(f, "validation error: {detail}"),
            Self::Codec(detail) => write!(f, "codec error: {detail}"),
            Self::Git(detail) => write!(f, "git error: {detail}"),
            Self::SpendBlocked => write!(
                f,
                "exploration is metered; routines spend USD 0 and will not run"
            ),
            Self::NotFound(detail) => write!(f, "not found: {detail}"),
            Self::GateFailed(detail) => write!(f, "gates failed: {detail}"),
            Self::OperationConflict(detail) => write!(f, "operation conflict: {detail}"),
        }
    }
}

impl std::error::Error for RoutineError {}

impl From<knobler_store::Error> for RoutineError {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

impl From<io::Error> for RoutineError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Maintenance routine bound to a standing objective.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RoutineKind {
    CrashFuzz,
    DuplicateUnification,
    DeadCodeRemoval,
    DependencyWatch,
}

impl RoutineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CrashFuzz => "crash_fuzz",
            Self::DuplicateUnification => "duplicate_unification",
            Self::DeadCodeRemoval => "dead_code",
            Self::DependencyWatch => "dependency_watch",
        }
    }

    /// Stable order used when several objectives schedule the same minute.
    pub fn canonical() -> [Self; 4] {
        [
            Self::CrashFuzz,
            Self::DuplicateUnification,
            Self::DeadCodeRemoval,
            Self::DependencyWatch,
        ]
    }
}

impl Wire for RoutineKind {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "crash_fuzz" => Ok(Self::CrashFuzz),
            "duplicate_unification" => Ok(Self::DuplicateUnification),
            "dead_code" => Ok(Self::DeadCodeRemoval),
            "dependency_watch" => Ok(Self::DependencyWatch),
            _ => Err("unknown RoutineKind".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// Why a scheduled routine did or did not run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScheduleAction {
    Ran,
    DeferredQuietHours,
    DeferredBudget,
    ProposalWithheld,
    SkippedNoInput,
    NotModified,
    AlreadyProposed,
    /// A candidate change was rejected; nothing was filed for it.
    GatesFailed,
    /// The routine could not run. Other routines continue.
    Failed,
}

impl ScheduleAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ran => "ran",
            Self::DeferredQuietHours => "deferred_quiet_hours",
            Self::DeferredBudget => "deferred_budget",
            Self::ProposalWithheld => "proposal_withheld",
            Self::SkippedNoInput => "skipped_no_input",
            Self::NotModified => "not_modified",
            Self::AlreadyProposed => "already_proposed",
            Self::GatesFailed => "gates_failed",
            Self::Failed => "failed",
        }
    }

    pub fn consumes_run(self) -> bool {
        matches!(
            self,
            Self::Ran
                | Self::ProposalWithheld
                | Self::AlreadyProposed
                | Self::GatesFailed
                | Self::Failed
        )
    }
}

impl Wire for ScheduleAction {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "ran" => Ok(Self::Ran),
            "deferred_quiet_hours" => Ok(Self::DeferredQuietHours),
            "deferred_budget" => Ok(Self::DeferredBudget),
            "proposal_withheld" => Ok(Self::ProposalWithheld),
            "skipped_no_input" => Ok(Self::SkippedNoInput),
            "not_modified" => Ok(Self::NotModified),
            "already_proposed" => Ok(Self::AlreadyProposed),
            "gates_failed" => Ok(Self::GatesFailed),
            "failed" => Ok(Self::Failed),
            _ => Err("unknown ScheduleAction".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// Crash report, test failure or CI failure. All three link through a build.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticKind {
    Crash,
    TestFailure,
    CiFailure,
}

impl DiagnosticKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crash => "crash",
            Self::TestFailure => "test_failure",
            Self::CiFailure => "ci_failure",
        }
    }
}

impl Wire for DiagnosticKind {
    fn decode(value: &Value) -> Result<Self, String> {
        match String::decode(value)?.as_str() {
            "crash" => Ok(Self::Crash),
            "test_failure" => Ok(Self::TestFailure),
            "ci_failure" => Ok(Self::CiFailure),
            _ => Err("unknown DiagnosticKind".into()),
        }
    }

    fn encode(&self) -> Value {
        Value::String(self.as_str().into())
    }
}

/// How many routine runs and proposals an objective may file in one window.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Budget {
    pub max_runs: u64,
    pub max_proposals: u64,
    /// Length of the budget window in local minutes. Must be at least 1.
    pub window_minutes: u64,
}

impl Budget {
    pub fn per_day(max_runs: u64, max_proposals: u64) -> Self {
        Self {
            max_runs,
            max_proposals,
            window_minutes: 24 * 60,
        }
    }
}

impl Wire for Budget {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            max_runs: required_field(object, "max_runs")?,
            max_proposals: required_field(object, "max_proposals")?,
            window_minutes: required_field(object, "window_minutes")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("max_runs".into(), self.max_runs.encode());
        object.insert("max_proposals".into(), self.max_proposals.encode());
        object.insert("window_minutes".into(), self.window_minutes.encode());
        Value::Object(object)
    }
}

/// Local quiet hours. Minutes are 0..1440 from local midnight.
///
/// `start_minute == end_minute` means quiet hours are off.
/// When `start_minute > end_minute` the window wraps past midnight (22:00–07:00).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuietHours {
    pub start_minute: u64,
    pub end_minute: u64,
}

impl QuietHours {
    /// 22:00 inclusive through 07:00 exclusive, local time.
    pub fn night() -> Self {
        Self {
            start_minute: 22 * 60,
            end_minute: 7 * 60,
        }
    }
}

impl Wire for QuietHours {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            start_minute: required_field(object, "start_minute")?,
            end_minute: required_field(object, "end_minute")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("start_minute".into(), self.start_minute.encode());
        object.insert("end_minute".into(), self.end_minute.encode());
        Value::Object(object)
    }
}

/// Owner-stated outcome and the routines KNOBLER scheduled for it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StandingObjective {
    pub objective_id: String,
    pub project_id: String,
    pub op_id: String,
    pub statement: String,
    pub routines: Vec<RoutineKind>,
    pub budget: Budget,
    pub quiet: QuietHours,
    pub stated_at: String,
    pub rev: i64,
}

impl Wire for StandingObjective {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            objective_id: required_field(object, "objective_id")?,
            project_id: required_field(object, "project_id")?,
            op_id: required_field(object, "op_id")?,
            statement: required_field(object, "statement")?,
            routines: required_field(object, "routines")?,
            budget: required_field(object, "budget")?,
            quiet: required_field(object, "quiet")?,
            stated_at: required_field(object, "stated_at")?,
            rev: optional_field(object, "rev")?.unwrap_or(0),
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("objective_id".into(), self.objective_id.encode());
        object.insert("project_id".into(), self.project_id.encode());
        object.insert("op_id".into(), self.op_id.encode());
        object.insert("statement".into(), self.statement.encode());
        object.insert("routines".into(), self.routines.encode());
        object.insert("budget".into(), self.budget.encode());
        object.insert("quiet".into(), self.quiet.encode());
        object.insert("stated_at".into(), self.stated_at.encode());
        object.insert("rev".into(), self.rev.encode());
        Value::Object(object)
    }
}

/// One CI or local build, mapped to the commit that produced it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuildRecord {
    pub build_id: String,
    pub project_id: String,
    pub op_id: String,
    pub commit: String,
    pub recorded_at: String,
    pub rev: i64,
}

impl Wire for BuildRecord {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            build_id: required_field(object, "build_id")?,
            project_id: required_field(object, "project_id")?,
            op_id: required_field(object, "op_id")?,
            commit: required_field(object, "commit")?,
            recorded_at: required_field(object, "recorded_at")?,
            rev: optional_field(object, "rev")?.unwrap_or(0),
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("build_id".into(), self.build_id.encode());
        object.insert("project_id".into(), self.project_id.encode());
        object.insert("op_id".into(), self.op_id.encode());
        object.insert("commit".into(), self.commit.encode());
        object.insert("recorded_at".into(), self.recorded_at.encode());
        object.insert("rev".into(), self.rev.encode());
        Value::Object(object)
    }
}

/// A crash, test failure or CI failure that can be replayed at its build commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiagnosticReport {
    pub report_id: String,
    pub project_id: String,
    pub op_id: String,
    pub kind: DiagnosticKind,
    pub build_id: String,
    pub signature: String,
    pub detail: String,
    /// Repository-relative program. Executed as `sh <program> <args>` in the worktree.
    pub program: String,
    pub args: Vec<String>,
    pub seed: Option<u64>,
    pub recorded_at: String,
    pub rev: i64,
}

impl Wire for DiagnosticReport {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            report_id: required_field(object, "report_id")?,
            project_id: required_field(object, "project_id")?,
            op_id: required_field(object, "op_id")?,
            kind: required_field(object, "kind")?,
            build_id: required_field(object, "build_id")?,
            signature: required_field(object, "signature")?,
            detail: required_field(object, "detail")?,
            program: required_field(object, "program")?,
            args: required_field(object, "args")?,
            seed: match object.get("seed") {
                None | Some(Value::Null) => None,
                Some(value) => Some(u64::decode(value).map_err(|error| format!("seed: {error}"))?),
            },
            recorded_at: required_field(object, "recorded_at")?,
            rev: optional_field(object, "rev")?.unwrap_or(0),
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("report_id".into(), self.report_id.encode());
        object.insert("project_id".into(), self.project_id.encode());
        object.insert("op_id".into(), self.op_id.encode());
        object.insert("kind".into(), self.kind.encode());
        object.insert("build_id".into(), self.build_id.encode());
        object.insert("signature".into(), self.signature.encode());
        object.insert("detail".into(), self.detail.encode());
        object.insert("program".into(), self.program.encode());
        object.insert("args".into(), self.args.encode());
        if let Some(seed) = self.seed {
            object.insert("seed".into(), seed.encode());
        }
        object.insert("recorded_at".into(), self.recorded_at.encode());
        object.insert("rev".into(), self.rev.encode());
        Value::Object(object)
    }
}

/// build → commit link for one diagnostic report.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiagnosticLink {
    pub report_id: String,
    pub build_id: String,
    pub commit: String,
    pub kind: DiagnosticKind,
}

/// Result of replaying a report in a fresh git worktree at the linked commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reproduction {
    pub report_id: String,
    pub build_id: String,
    pub commit: String,
    pub worktree: PathBuf,
    pub exit_code: i32,
    pub stderr: String,
    pub reproduced: bool,
}

/// A proposal for the owner. When `gates_passed` is true, `artifact` is the
/// patch that `knobler-gates` verified; otherwise it is a note, `gate_runner`
/// is "none" and nothing may be applied from it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GatedProposal {
    pub proposal_id: String,
    pub project_id: String,
    pub routine: RoutineKind,
    pub dedup_key: String,
    pub created_at: String,
    pub hebrew: HebrewProposalSummary,
    pub artifact_path: String,
    /// Suggested change. Never contains bidirectional rendering controls.
    pub artifact: String,
    pub commit: String,
    pub build_id: String,
    pub report_id: String,
    pub repro_worktree: String,
    pub fix_worktree: String,
    pub gate_runner: String,
    pub gate_evidence_path: String,
    pub gate_evidence_digest: String,
    pub gates_passed: bool,
    /// Always 0. Routines have no paid exploration path.
    pub spend_usd: u64,
    pub evidence: Vec<EvidenceLink>,
    pub rev: i64,
}

impl Wire for GatedProposal {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            proposal_id: required_field(object, "proposal_id")?,
            project_id: required_field(object, "project_id")?,
            routine: required_field(object, "routine")?,
            dedup_key: required_field(object, "dedup_key")?,
            created_at: required_field(object, "created_at")?,
            hebrew: required_field(object, "hebrew")?,
            artifact_path: required_field(object, "artifact_path")?,
            artifact: required_field(object, "artifact")?,
            commit: required_field(object, "commit")?,
            build_id: required_field(object, "build_id")?,
            report_id: required_field(object, "report_id")?,
            repro_worktree: required_field(object, "repro_worktree")?,
            fix_worktree: required_field(object, "fix_worktree")?,
            gate_runner: required_field(object, "gate_runner")?,
            gate_evidence_path: required_field(object, "gate_evidence_path")?,
            gate_evidence_digest: required_field(object, "gate_evidence_digest")?,
            gates_passed: required_field(object, "gates_passed")?,
            spend_usd: required_field(object, "spend_usd")?,
            evidence: required_field(object, "evidence")?,
            rev: optional_field(object, "rev")?.unwrap_or(0),
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("proposal_id".into(), self.proposal_id.encode());
        object.insert("project_id".into(), self.project_id.encode());
        object.insert("routine".into(), self.routine.encode());
        object.insert("dedup_key".into(), self.dedup_key.encode());
        object.insert("created_at".into(), self.created_at.encode());
        object.insert("hebrew".into(), self.hebrew.encode());
        object.insert("artifact_path".into(), self.artifact_path.encode());
        object.insert("artifact".into(), self.artifact.encode());
        object.insert("commit".into(), self.commit.encode());
        object.insert("build_id".into(), self.build_id.encode());
        object.insert("report_id".into(), self.report_id.encode());
        object.insert("repro_worktree".into(), self.repro_worktree.encode());
        object.insert("fix_worktree".into(), self.fix_worktree.encode());
        object.insert("gate_runner".into(), self.gate_runner.encode());
        object.insert(
            "gate_evidence_path".into(),
            self.gate_evidence_path.encode(),
        );
        object.insert(
            "gate_evidence_digest".into(),
            self.gate_evidence_digest.encode(),
        );
        object.insert("gates_passed".into(), self.gates_passed.encode());
        object.insert("spend_usd".into(), self.spend_usd.encode());
        object.insert("evidence".into(), self.evidence.encode());
        object.insert("rev".into(), self.rev.encode());
        Value::Object(object)
    }
}

/// One routine's decision for a tick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoutineDecision {
    pub routine: RoutineKind,
    pub action: ScheduleAction,
    pub detail: String,
}

impl Wire for RoutineDecision {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            routine: required_field(object, "routine")?,
            action: required_field(object, "action")?,
            detail: required_field(object, "detail")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("routine".into(), self.routine.encode());
        object.insert("action".into(), self.action.encode());
        object.insert("detail".into(), self.detail.encode());
        Value::Object(object)
    }
}

/// Something a routine noticed. `proposal_id` is empty when nothing was filed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    pub routine: RoutineKind,
    pub summary: String,
    pub dedup_key: String,
    pub proposal_id: String,
}

impl Wire for Finding {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            routine: required_field(object, "routine")?,
            summary: required_field(object, "summary")?,
            dedup_key: required_field(object, "dedup_key")?,
            proposal_id: required_field(object, "proposal_id")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("routine".into(), self.routine.encode());
        object.insert("summary".into(), self.summary.encode());
        object.insert("dedup_key".into(), self.dedup_key.encode());
        object.insert("proposal_id".into(), self.proposal_id.encode());
        Value::Object(object)
    }
}

/// What one scheduler tick did. `spend_usd` is always 0.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TickOutcome {
    pub op_id: String,
    pub at: String,
    pub abs_minute: u64,
    pub decisions: Vec<RoutineDecision>,
    pub findings: Vec<Finding>,
    pub proposals: Vec<GatedProposal>,
    pub diagnostics: Vec<DiagnosticReport>,
    pub spend_usd: u64,
    pub runs_consumed: u64,
    pub proposals_filed: u64,
    pub idempotent_replay: bool,
}

impl Wire for TickOutcome {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            op_id: required_field(object, "op_id")?,
            at: required_field(object, "at")?,
            abs_minute: required_field(object, "abs_minute")?,
            decisions: required_field(object, "decisions")?,
            findings: required_field(object, "findings")?,
            proposals: required_field(object, "proposals")?,
            diagnostics: required_field(object, "diagnostics")?,
            spend_usd: required_field(object, "spend_usd")?,
            runs_consumed: required_field(object, "runs_consumed")?,
            proposals_filed: required_field(object, "proposals_filed")?,
            idempotent_replay: optional_field(object, "idempotent_replay")?.unwrap_or(false),
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("op_id".into(), self.op_id.encode());
        object.insert("at".into(), self.at.encode());
        object.insert("abs_minute".into(), self.abs_minute.encode());
        object.insert("decisions".into(), self.decisions.encode());
        object.insert("findings".into(), self.findings.encode());
        object.insert("proposals".into(), self.proposals.encode());
        object.insert("diagnostics".into(), self.diagnostics.encode());
        object.insert("spend_usd".into(), self.spend_usd.encode());
        object.insert("runs_consumed".into(), self.runs_consumed.encode());
        object.insert("proposals_filed".into(), self.proposals_filed.encode());
        object.insert("idempotent_replay".into(), self.idempotent_replay.encode());
        Value::Object(object)
    }
}

/// Run and proposal charges against one objective in one budget window.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetCharge {
    pub objective_id: String,
    pub window: u64,
    pub runs: u64,
    pub proposals: u64,
}

impl Wire for BudgetCharge {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            objective_id: required_field(object, "objective_id")?,
            window: required_field(object, "window")?,
            runs: required_field(object, "runs")?,
            proposals: required_field(object, "proposals")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("objective_id".into(), self.objective_id.encode());
        object.insert("window".into(), self.window.encode());
        object.insert("runs".into(), self.runs.encode());
        object.insert("proposals".into(), self.proposals.encode());
        Value::Object(object)
    }
}

/// Journal form of a tick, including budget charges and the dependency cursor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredTick {
    pub outcome: TickOutcome,
    pub charges: Vec<BudgetCharge>,
    pub cursor_updated: bool,
    /// Empty when the evaluated snapshot had no advisory feed.
    pub etag: String,
    pub etag_present: bool,
    pub local_digest: String,
}

impl Wire for StoredTick {
    fn decode(value: &Value) -> Result<Self, String> {
        let object = value.as_object()?;
        Ok(Self {
            outcome: required_field(object, "outcome")?,
            charges: required_field(object, "charges")?,
            cursor_updated: required_field(object, "cursor_updated")?,
            etag: required_field(object, "etag")?,
            etag_present: required_field(object, "etag_present")?,
            local_digest: required_field(object, "local_digest")?,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("outcome".into(), self.outcome.encode());
        object.insert("charges".into(), self.charges.encode());
        object.insert("cursor_updated".into(), self.cursor_updated.encode());
        object.insert("etag".into(), self.etag.encode());
        object.insert("etag_present".into(), self.etag_present.encode());
        object.insert("local_digest".into(), self.local_digest.encode());
        Value::Object(object)
    }
}

/// Rebuilt view of one project's objectives, builds, reports and proposals.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectRoutineState {
    pub project_id: String,
    pub objectives: Vec<StandingObjective>,
    pub builds: Vec<BuildRecord>,
    pub diagnostics: Vec<DiagnosticReport>,
    pub proposals: Vec<GatedProposal>,
    pub ticks: Vec<StoredTick>,
    pub watch_etag: Option<String>,
    pub watch_digest: Option<String>,
}

impl ProjectRoutineState {
    pub(crate) fn empty(project_id: String) -> Self {
        Self {
            project_id,
            objectives: Vec::new(),
            builds: Vec::new(),
            diagnostics: Vec::new(),
            proposals: Vec::new(),
            ticks: Vec::new(),
            watch_etag: None,
            watch_digest: None,
        }
    }

    pub fn build(&self, build_id: &str) -> Option<&BuildRecord> {
        self.builds.iter().find(|build| build.build_id == build_id)
    }

    pub fn build_for_commit(&self, commit: &str) -> Option<&BuildRecord> {
        let commit = commit.to_ascii_lowercase();
        self.builds
            .iter()
            .filter(|build| build.commit == commit)
            .min_by(|left, right| left.build_id.cmp(&right.build_id))
    }

    pub fn diagnostic(&self, report_id: &str) -> Option<&DiagnosticReport> {
        self.diagnostics
            .iter()
            .find(|report| report.report_id == report_id)
    }

    pub(crate) fn op_owner(&self, op_id: &str) -> OpOwner {
        if self.objectives.iter().any(|item| item.op_id == op_id) {
            return OpOwner::Objective;
        }
        if self.builds.iter().any(|item| item.op_id == op_id) {
            return OpOwner::Build;
        }
        if self.diagnostics.iter().any(|item| item.op_id == op_id) {
            return OpOwner::Diagnostic;
        }
        if self.ticks.iter().any(|item| item.outcome.op_id == op_id) {
            return OpOwner::Tick;
        }
        OpOwner::None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OpOwner {
    None,
    Objective,
    Build,
    Diagnostic,
    Tick,
}

/// Inputs that are not journaled as their own records.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObjectiveInput {
    pub project_id: String,
    pub op_id: String,
    pub at: String,
    pub statement: String,
    pub budget: Budget,
    pub quiet: QuietHours,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuildInput {
    pub project_id: String,
    pub op_id: String,
    pub at: String,
    pub build_id: String,
    pub commit: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiagnosticInput {
    pub project_id: String,
    pub op_id: String,
    pub at: String,
    pub report_id: String,
    pub kind: DiagnosticKind,
    pub build_id: String,
    pub signature: String,
    pub detail: String,
    pub program: String,
    pub args: Vec<String>,
    pub seed: Option<u64>,
}

/// The checkout routines work from. Only worktrees under `work_root` are
/// written to or executed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectTarget {
    pub repo: PathBuf,
    pub work_root: PathBuf,
}

/// What crash fuzzing runs: `sh <program> <input>` at the HEAD commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrashPlan {
    pub program: String,
    /// Inputs tried before the generated ones.
    pub corpus: Vec<String>,
    pub seed: u64,
    /// Number of inputs, 1..=256.
    pub rounds: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceFile {
    pub path: String,
    pub content: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackagePin {
    pub name: String,
    pub version: String,
    pub license: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Advisory {
    pub id: String,
    pub package: String,
    pub affected: String,
    pub fixed: String,
    pub summary: String,
}

/// Local advisory snapshot. The etag is the conditional-request validator.
/// This routine does not fetch; the caller supplies the snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeedSnapshot {
    pub etag: String,
    pub advisories: Vec<Advisory>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TickInput {
    pub project_id: String,
    pub op_id: String,
    pub at: String,
    /// Local minutes since an arbitrary epoch whose minute 0 is local midnight.
    /// Quiet hours use `abs_minute % 1440`. Budget windows use integer division.
    pub abs_minute: u64,
    /// When true, the tick is refused. Exploration is never metered.
    pub metered: bool,
    pub project: Option<ProjectTarget>,
    pub crash: Option<CrashPlan>,
    pub sources: Vec<SourceFile>,
    pub pins: Vec<PackagePin>,
    pub previous_pins: Vec<PackagePin>,
    pub feed: Option<FeedSnapshot>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SeededApp {
    pub repo: PathBuf,
    pub commit: String,
    pub seed: u64,
    pub crash_input: String,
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

pub(crate) fn validate_line(value: &str, empty_message: &'static str) -> Result<(), RoutineError> {
    if value.is_empty() || value.len() > 512 || value.chars().any(|ch| ch.is_control()) {
        return Err(RoutineError::Validation(empty_message));
    }
    Ok(())
}

pub(crate) fn validate_budget(budget: &Budget) -> Result<(), RoutineError> {
    if budget.window_minutes == 0 {
        return Err(RoutineError::Validation(
            "budget window_minutes must be at least 1",
        ));
    }
    Ok(())
}

pub(crate) fn validate_quiet(quiet: &QuietHours) -> Result<(), RoutineError> {
    if quiet.start_minute >= 1440 || quiet.end_minute >= 1440 {
        return Err(RoutineError::Validation(
            "quiet hours must be minutes in 0..1440",
        ));
    }
    Ok(())
}

pub(crate) fn validate_commit(commit: &str) -> Result<(), RoutineError> {
    if !matches!(commit.len(), 40 | 64)
        || !commit.bytes().all(|byte| byte.is_ascii_hexdigit())
        || commit.bytes().any(|byte| byte.is_ascii_uppercase())
    {
        return Err(RoutineError::Validation(
            "commit must be a lowercase full git object id",
        ));
    }
    Ok(())
}

pub(crate) fn validate_program(program: &str) -> Result<(), RoutineError> {
    let path = std::path::Path::new(program);
    if program.is_empty()
        || program.len() > 512
        || path.is_absolute()
        || program.chars().any(|ch| ch.is_control())
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(RoutineError::Validation(
            "program must be a relative path without parent components",
        ));
    }
    Ok(())
}

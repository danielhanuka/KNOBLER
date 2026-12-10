//! Scoped parallel specialists, the merge queue, and mid-task provider handoff
//! (ORC-03, ORC-04).
//!
//! Policy releases a worker only with the step's own write paths. Overlapping scopes
//! wait. A result lands only after the merge queue replays it onto the current
//! integration revision and the gate runner passes. The specialist does not set DONE.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;

use crate::confine::{self, ConfineError, Worktree};
use crate::handoff::{self, Artifact, HandoffPackage, Receipt, TranscriptEntry};
use crate::manager::Dispatch;
use crate::plan::{self, Plan, PlanError, Step};
use crate::queue::{self, Finished, GatePhase, GateRunner, IntegrationBranch, MergeQueue};
use crate::sha256;
use crate::tree::{self, FileTree};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub step: String,
    pub provider: String,
    pub executor: String,
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub harness_manifest_digest: String,
    pub eligible_providers: Vec<String>,
    pub assignments: Vec<Assignment>,
    pub work_root: PathBuf,
    pub base: FileTree,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopedGrant {
    pub step: String,
    pub write_paths: Vec<String>,
    /// Copied from the approved plan boundary. A step grant never widens it.
    pub network: bool,
    pub provider: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    Plan(PlanError),
    DigestMismatch,
    BadHarnessDigest,
    IneligibleProvider(String),
    UnknownStep(String),
    DuplicateAssignment(String),
    BadStepId(String),
    MissingSpecialist(String),
    OutsideBoundary(String),
    SameProvider,
    Confine(ConfineError),
    Worker(String),
    NotProgressing,
}

impl RunError {
    pub fn hebrew(&self) -> String {
        match self {
            RunError::Plan(_) => "התוכנית אינה תקינה.".to_string(),
            RunError::DigestMismatch => "חתימת התוכנית אינה תואמת לאישור.".to_string(),
            RunError::BadHarnessDigest => "חתימת המניפסט של הרתמה אינה תקינה.".to_string(),
            RunError::IneligibleProvider(provider) => {
                format!("המתאם \"{provider}\" אינו כשיר להרצה.")
            }
            RunError::UnknownStep(id) => format!("הצעד \"{id}\" אינו בתוכנית."),
            RunError::DuplicateAssignment(id) => format!("לצעד \"{id}\" יש יותר מהקצאה אחת."),
            RunError::BadStepId(id) => format!("מזהה הצעד \"{id}\" אינו בטוח לנתיב."),
            RunError::MissingSpecialist(provider) => {
                format!("אין מומחה רשום למתאם \"{provider}\".")
            }
            RunError::OutsideBoundary(path) => format!("הנתיב \"{path}\" מחוץ לגבול התוכנית."),
            RunError::SameProvider => "אי אפשר להעביר צעד לאותו מתאם.".to_string(),
            RunError::Confine(error) => error.hebrew(),
            RunError::Worker(text) => text.clone(),
            RunError::NotProgressing => "הריצה נעצרה בלי להתקדם.".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Pending,
    Done,
    Rejected,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub seq: u64,
    pub wave: u32,
    pub step: String,
    pub provider: String,
    pub event: String,
    pub detail: String,
}

impl LogLine {
    pub fn render(&self) -> String {
        format!(
            "seq={} wave={} step={} provider={} event={} detail={}",
            self.seq, self.wave, self.step, self.provider, self.event, self.detail
        )
    }
}

#[derive(Clone, Debug)]
pub struct StepRecord {
    pub status: StepStatus,
    pub grant: Option<ScopedGrant>,
    pub work_root: Option<PathBuf>,
    pub handoffs: Vec<HandoffPackage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEvent {
    pub provider: String,
    pub event: String,
    pub detail: String,
    pub diff: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub log: Vec<LogLine>,
    pub steps: BTreeMap<String, StepRecord>,
    pub integration: FileTree,
    pub integration_rev: u64,
    pub integration_dir: PathBuf,
    pub max_in_flight: usize,
}

impl Report {
    pub fn log_text(&self) -> String {
        self.log
            .iter()
            .map(LogLine::render)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Execution history of one step. A handoff event carries the package diff.
    pub fn history(&self, step: &str) -> Vec<HistoryEvent> {
        let packages = self
            .steps
            .get(step)
            .map(|record| record.handoffs.as_slice())
            .unwrap_or(&[]);
        let mut handoff_at = 0;
        let mut events = vec![];
        for line in self.log.iter().filter(|line| line.step == step) {
            let diff = if line.event == "handoff" {
                let found = packages.get(handoff_at).map(|package| package.diff.clone());
                handoff_at += 1;
                found
            } else {
                None
            };
            events.push(HistoryEvent {
                provider: line.provider.clone(),
                event: line.event.clone(),
                detail: line.detail.clone(),
                diff,
            });
        }
        events
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerDone {
    pub transfer_to: Option<String>,
}

pub struct ExecCtx<'a> {
    provider: &'a str,
    grant: &'a ScopedGrant,
    tree: &'a mut Worktree,
    transcript: &'a mut Vec<TranscriptEntry>,
    questions: &'a mut Vec<String>,
    handoff: Option<&'a HandoffPackage>,
    notes: &'a mut Vec<(String, String)>,
}

impl<'a> ExecCtx<'a> {
    pub fn provider(&self) -> &str {
        self.provider
    }

    pub fn grant(&self) -> &'a ScopedGrant {
        self.grant
    }

    pub fn work_root(&self) -> &Path {
        self.tree.root()
    }

    pub fn handoff(&self) -> Option<&'a HandoffPackage> {
        self.handoff
    }

    pub fn read(&self, path: &str) -> Result<String, RunError> {
        self.tree
            .read(path)
            .map(str::to_string)
            .map_err(RunError::Confine)
    }

    pub fn write(&mut self, path: &str, content: &str) -> Result<(), RunError> {
        match self.tree.write(path, content) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.notes.push(("confine-deny".into(), error.hebrew()));
                Err(RunError::Confine(error))
            }
        }
    }

    pub fn say(&mut self, text: &str) -> Result<(), RunError> {
        if text.trim().is_empty() || text.contains('\0') || text.contains('\n') {
            return Err(RunError::Worker("שורת התמליל אינה תקינה.".into()));
        }
        self.transcript.push(TranscriptEntry {
            provider: self.provider.to_string(),
            text: handoff::public_line(text),
        });
        Ok(())
    }

    pub fn ask(&mut self, question: &str) -> Result<(), RunError> {
        if question.trim().is_empty() || question.contains('\0') || question.contains('\n') {
            return Err(RunError::Worker("השאלה הפתוחה אינה תקינה.".into()));
        }
        self.questions.push(question.to_string());
        Ok(())
    }
}

pub trait Specialist: Send {
    fn provider(&self) -> &str;
    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError>;
}

/// Release a worker only when the provider is eligible and the grant is the step's paths.
pub fn authorize(
    plan: &Plan,
    step: &Step,
    provider: &str,
    eligible: &[String],
) -> Result<ScopedGrant, RunError> {
    if provider.is_empty() || !eligible.iter().any(|candidate| candidate == provider) {
        return Err(RunError::IneligibleProvider(provider.to_string()));
    }
    if plan.budget.usd_cents != 0 {
        return Err(RunError::Plan(PlanError::NonZeroBudget(
            plan.budget.usd_cents,
        )));
    }
    for path in &step.paths {
        if !plan
            .boundary
            .write_paths
            .iter()
            .any(|boundary| plan::grant_covers(boundary, path))
        {
            return Err(RunError::OutsideBoundary(path.clone()));
        }
    }
    Ok(ScopedGrant {
        step: step.id.clone(),
        write_paths: step.paths.clone(),
        network: plan.boundary.network,
        provider: provider.to_string(),
    })
}

struct LogBuf {
    seq: u64,
    lines: Vec<LogLine>,
}

impl LogBuf {
    fn add(
        &mut self,
        wave: u32,
        step: &str,
        provider: &str,
        event: &str,
        detail: impl Into<String>,
    ) {
        self.seq += 1;
        self.lines.push(LogLine {
            seq: self.seq,
            wave,
            step: step.to_string(),
            provider: provider.to_string(),
            event: event.to_string(),
            detail: detail.into().replace(['\n', '\r'], " "),
        });
    }
}

struct Trace {
    work_root: Option<PathBuf>,
    handoffs: Vec<HandoffPackage>,
}

struct Granted {
    grant: ScopedGrant,
    executor: String,
}

struct BatchItem {
    step: Step,
    provider: String,
    executor: String,
    grant: ScopedGrant,
}

struct LocalLog {
    provider: String,
    event: String,
    detail: String,
}

struct JobOut {
    specialist: Option<Box<dyn Specialist>>,
    specialist_key: String,
    step: Step,
    provider: String,
    executor: String,
    base_rev: u64,
    base_files: FileTree,
    files: FileTree,
    root: PathBuf,
    grant: ScopedGrant,
    transcript: Vec<TranscriptEntry>,
    questions: Vec<String>,
    transfer_to: Option<String>,
    logs: Vec<LocalLog>,
    handoffs: Vec<HandoffPackage>,
    error: Option<RunError>,
}

struct Job {
    step: Step,
    provider: String,
    executor: String,
    grant: ScopedGrant,
    worktree: Worktree,
    base_rev: u64,
    base_files: FileTree,
    specialist: Box<dyn Specialist>,
}

pub struct Orchestrator {
    plan: Plan,
    spec: Spec,
    specialists: BTreeMap<String, Box<dyn Specialist>>,
}

impl Orchestrator {
    /// `dispatch` is the approval token from [`crate::manager::Manager::dispatch`].
    pub fn start(dispatch: &Dispatch, plan: &Plan, spec: Spec) -> Result<Self, RunError> {
        if plan.digest() != dispatch.digest || plan.revision != dispatch.revision {
            return Err(RunError::DigestMismatch);
        }
        plan.validate().map_err(RunError::Plan)?;
        if !handoff::is_hex64(&spec.harness_manifest_digest) {
            return Err(RunError::BadHarnessDigest);
        }
        for path in spec.base.keys() {
            if !plan::is_rel_path(path) {
                return Err(RunError::Confine(ConfineError::EscapesRoot {
                    path: path.clone(),
                }));
            }
        }
        let mut seen = BTreeSet::new();
        for assignment in &spec.assignments {
            if !plan.steps.iter().any(|step| step.id == assignment.step) {
                return Err(RunError::UnknownStep(assignment.step.clone()));
            }
            if !seen.insert(assignment.step.clone()) {
                return Err(RunError::DuplicateAssignment(assignment.step.clone()));
            }
        }
        for step in &plan.steps {
            if !safe_step_id(&step.id) {
                return Err(RunError::BadStepId(step.id.clone()));
            }
        }
        Ok(Self {
            plan: plan.clone(),
            spec,
            specialists: BTreeMap::new(),
        })
    }

    pub fn bind(&mut self, specialist: Box<dyn Specialist>) {
        let id = specialist.provider().to_string();
        self.specialists.insert(id, specialist);
    }

    pub fn run(&mut self, runner: &dyn GateRunner) -> Result<Report, RunError> {
        let mut log = LogBuf {
            seq: 0,
            lines: vec![],
        };
        let mut status: BTreeMap<String, StepStatus> = self
            .plan
            .steps
            .iter()
            .map(|step| (step.id.clone(), StepStatus::Pending))
            .collect();
        let mut granted: BTreeMap<String, Granted> = BTreeMap::new();
        for step in &self.plan.steps {
            let (provider, executor) = self.provider_for(&step.id)?;
            match authorize(&self.plan, step, &provider, &self.spec.eligible_providers) {
                Ok(grant) => {
                    granted.insert(step.id.clone(), Granted { grant, executor });
                }
                Err(error) => {
                    log.add(0, &step.id, &provider, "denied", error.hebrew());
                    status.insert(step.id.clone(), StepStatus::Rejected);
                }
            }
        }

        std::fs::create_dir_all(&self.spec.work_root)
            .map_err(|error| RunError::Confine(ConfineError::Io(error.to_string())))?;
        let integration_dir = self.spec.work_root.join("integration");
        let mut branch = IntegrationBranch {
            rev: 1,
            files: self.spec.base.clone(),
            landed: vec![],
        };
        confine::materialize(&integration_dir, &branch.files).map_err(RunError::Confine)?;

        let max_in_flight = Arc::new(AtomicUsize::new(0));
        let mut traces: BTreeMap<String, Trace> = BTreeMap::new();
        let mut wave = 0u32;
        let mut spins = 0u32;
        loop {
            if status.values().all(|state| *state != StepStatus::Pending) {
                break;
            }
            spins += 1;
            if spins > self.plan.steps.len() as u32 * 4 + 2 {
                return Err(RunError::NotProgressing);
            }
            wave += 1;
            block_failed_deps(&self.plan, wave, &mut status, &granted, &mut log);
            let batch = select_batch(&self.plan, wave, &status, &granted, &mut log);
            if batch.is_empty() {
                if status.values().any(|state| *state == StepStatus::Pending) {
                    return Err(RunError::NotProgressing);
                }
                break;
            }
            let runnable = self.keep_bound(wave, batch, &mut status, &mut log);
            if runnable.is_empty() {
                continue;
            }
            let outputs = self.spawn_batch(runnable, &branch, &max_in_flight)?;
            let mut queue = MergeQueue::default();
            for mut out in outputs {
                let step_id = out.step.id.clone();
                for entry in &out.logs {
                    log.add(
                        wave,
                        &step_id,
                        &entry.provider,
                        &entry.event,
                        entry.detail.clone(),
                    );
                }
                note_trace(&mut traces, &out);
                if let Some(error) = out.error.take() {
                    log.add(wave, &step_id, &out.provider, "rejected", error.hebrew());
                    status.insert(step_id, StepStatus::Rejected);
                    continue;
                }
                if let Err(error) = self.handoff_chain(wave, &mut out, &mut log) {
                    note_trace(&mut traces, &out);
                    log.add(wave, &step_id, &out.provider, "rejected", error.hebrew());
                    status.insert(step_id, StepStatus::Rejected);
                    continue;
                }
                note_trace(&mut traces, &out);
                let diff = tree::changes(&out.base_files, &out.files);
                if let Some(path) = queue::diff_scope_violation(&out.step, &diff) {
                    let reason = format!("הנתיב {path} מחוץ להרשאת הצעד");
                    log.add(
                        wave,
                        &step_id,
                        &out.provider,
                        "gate-fail",
                        format!("phase=alone {reason}"),
                    );
                    log.add(wave, &step_id, &out.provider, "rejected", reason);
                    status.insert(step_id, StepStatus::Rejected);
                    continue;
                }
                match runner.rerun(GatePhase::Alone, &out.step, &out.files) {
                    Ok(()) => {
                        log.add(wave, &step_id, &out.provider, "gate-pass", "phase=alone");
                        queue.push(Finished {
                            step: out.step.clone(),
                            provider: out.provider.clone(),
                            base_rev: out.base_rev,
                            base: out.base_files.clone(),
                            diff,
                        });
                    }
                    Err(reason) => {
                        log.add(
                            wave,
                            &step_id,
                            &out.provider,
                            "gate-fail",
                            format!("phase=alone {reason}"),
                        );
                        log.add(wave, &step_id, &out.provider, "rejected", reason);
                        status.insert(step_id, StepStatus::Rejected);
                    }
                }
            }
            for decision in queue.drain(&mut branch, runner) {
                log_decision(wave, &decision, &mut log);
                if decision.landed {
                    // DONE is written only here, after the queue reruns the gates.
                    status.insert(decision.step.clone(), StepStatus::Done);
                    confine::materialize(&integration_dir, &branch.files)
                        .map_err(RunError::Confine)?;
                } else {
                    status.insert(decision.step.clone(), StepStatus::Rejected);
                }
            }
        }

        let mut steps = BTreeMap::new();
        for step in &self.plan.steps {
            let trace = traces.remove(&step.id);
            steps.insert(
                step.id.clone(),
                StepRecord {
                    status: status[&step.id],
                    grant: granted.get(&step.id).map(|item| item.grant.clone()),
                    work_root: trace.as_ref().and_then(|item| item.work_root.clone()),
                    handoffs: trace.map(|item| item.handoffs).unwrap_or_default(),
                },
            );
        }
        Ok(Report {
            log: log.lines,
            steps,
            integration: branch.files,
            integration_rev: branch.rev,
            integration_dir,
            max_in_flight: max_in_flight.load(Ordering::SeqCst),
        })
    }

    fn provider_for(&self, step: &str) -> Result<(String, String), RunError> {
        if let Some(assignment) = self.spec.assignments.iter().find(|item| item.step == step) {
            if assignment.provider.is_empty() {
                return Err(RunError::IneligibleProvider(assignment.provider.clone()));
            }
            let executor = if assignment.executor.is_empty() {
                format!("{}:default", assignment.provider)
            } else {
                assignment.executor.clone()
            };
            return Ok((assignment.provider.clone(), executor));
        }
        let executor = self.plan.executor.clone();
        let provider = executor.split(':').next().unwrap_or("").trim().to_string();
        if provider.is_empty() {
            return Err(RunError::IneligibleProvider(executor));
        }
        Ok((provider, executor))
    }

    fn keep_bound(
        &self,
        wave: u32,
        batch: Vec<BatchItem>,
        status: &mut BTreeMap<String, StepStatus>,
        log: &mut LogBuf,
    ) -> Vec<BatchItem> {
        let mut runnable = vec![];
        for item in batch {
            if self.specialists.contains_key(&item.provider) {
                runnable.push(item);
            } else {
                let error = RunError::MissingSpecialist(item.provider.clone());
                log.add(
                    wave,
                    &item.step.id,
                    &item.provider,
                    "rejected",
                    error.hebrew(),
                );
                status.insert(item.step.id.clone(), StepStatus::Rejected);
            }
        }
        runnable
    }

    fn spawn_batch(
        &mut self,
        batch: Vec<BatchItem>,
        branch: &IntegrationBranch,
        max_in_flight: &Arc<AtomicUsize>,
    ) -> Result<Vec<JobOut>, RunError> {
        let mut jobs = Vec::new();
        for item in batch {
            let specialist = match self.specialists.remove(&item.provider) {
                Some(specialist) => specialist,
                None => {
                    restore_jobs(&mut self.specialists, jobs);
                    return Err(RunError::MissingSpecialist(item.provider));
                }
            };
            let root = self.spec.work_root.join(format!("wt-{}", item.step.id));
            let mut worktree = match Worktree::create(root, item.grant.write_paths.clone()) {
                Ok(worktree) => worktree,
                Err(error) => {
                    self.specialists.insert(item.provider.clone(), specialist);
                    restore_jobs(&mut self.specialists, jobs);
                    return Err(RunError::Confine(error));
                }
            };
            if let Err(error) = worktree.seed(&branch.files) {
                self.specialists.insert(item.provider, specialist);
                restore_jobs(&mut self.specialists, jobs);
                return Err(RunError::Confine(error));
            }
            jobs.push(Job {
                step: item.step,
                provider: item.provider,
                executor: item.executor,
                grant: item.grant,
                worktree,
                base_rev: branch.rev,
                base_files: branch.files.clone(),
                specialist,
            });
        }
        let barrier = Arc::new(Barrier::new(jobs.len()));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let max = Arc::clone(max_in_flight);
        let mut outs = thread::scope(|scope| {
            let mut handles = Vec::new();
            for job in jobs {
                let barrier = Arc::clone(&barrier);
                let in_flight = Arc::clone(&in_flight);
                let max = Arc::clone(&max);
                handles.push(scope.spawn(move || run_job(job, barrier, in_flight, max)));
            }
            handles
                .into_iter()
                .map(|handle| handle.join())
                .collect::<Vec<_>>()
        });
        let mut done = Vec::new();
        let mut panicked = false;
        for result in outs.drain(..) {
            match result {
                Ok(out) => done.push(out),
                Err(_) => panicked = true,
            }
        }
        for out in &mut done {
            if let Some(specialist) = out.specialist.take() {
                self.specialists
                    .insert(out.specialist_key.clone(), specialist);
            }
        }
        if panicked {
            return Err(RunError::Worker("המומחה נכשל.".into()));
        }
        // Back in the map before handoff, including when another job panicked.
        done.sort_by(|a, b| a.step.id.cmp(&b.step.id));
        Ok(done)
    }

    fn handoff_chain(
        &mut self,
        wave: u32,
        out: &mut JobOut,
        log: &mut LogBuf,
    ) -> Result<(), RunError> {
        let mut hops = 0;
        while let Some(target) = out.transfer_to.take() {
            hops += 1;
            if hops > 4 {
                return Err(RunError::Worker("יותר מדי העברות של אותו צעד.".into()));
            }
            if target == out.provider {
                return Err(RunError::SameProvider);
            }
            authorize(
                &self.plan,
                &out.step,
                &target,
                &self.spec.eligible_providers,
            )?;
            let mut specialist = self
                .specialists
                .remove(&target)
                .ok_or_else(|| RunError::MissingSpecialist(target.clone()))?;
            out.transcript.push(TranscriptEntry {
                provider: out.provider.clone(),
                text: format!("העברה אל {target}"),
            });
            let diff = tree::unified_diff(&out.base_files, &out.files);
            let package = HandoffPackage {
                approved_plan: self.plan.clone(),
                plan_digest: self.plan.digest(),
                artifacts: artifacts_of(&out.base_files, &out.files),
                receipts: vec![Receipt {
                    step: out.step.id.clone(),
                    provider: out.provider.clone(),
                    executor: out.executor.clone(),
                    plan_digest: self.plan.digest(),
                    harness_manifest_digest: self.spec.harness_manifest_digest.clone(),
                    diff_digest: sha256::hex(diff.as_bytes()),
                }],
                transcript: out.transcript.clone(),
                open_questions: out.questions.clone(),
                harness_manifest_digest: self.spec.harness_manifest_digest.clone(),
                diff,
            };
            log.add(
                wave,
                &out.step.id,
                &out.provider,
                "handoff",
                format!("to={target}"),
            );
            out.handoffs.push(package.clone());
            log.add(
                wave,
                &out.step.id,
                &target,
                "authorized",
                format!("resumed-from={}", out.provider),
            );
            log.add(
                wave,
                &out.step.id,
                &target,
                "started",
                format!("worktree={}", out.root.display()),
            );
            let mut worktree = Worktree::adopt(
                out.root.clone(),
                out.grant.write_paths.clone(),
                out.files.clone(),
            )
            .map_err(RunError::Confine)?;
            let mut notes = vec![];
            let from = out.provider.clone();
            let result = {
                let mut ctx = ExecCtx {
                    provider: &target,
                    grant: &out.grant,
                    tree: &mut worktree,
                    transcript: &mut out.transcript,
                    questions: &mut out.questions,
                    handoff: Some(&package),
                    notes: &mut notes,
                };
                specialist.execute(&mut ctx)
            };
            for (event, detail) in notes {
                log.add(wave, &out.step.id, &target, &event, detail);
            }
            self.specialists.insert(target.clone(), specialist);
            out.files = worktree.files().clone();
            out.provider = target;
            out.executor = format!("{}:handoff", out.provider);
            match result {
                Ok(done) => {
                    log.add(
                        wave,
                        &out.step.id,
                        &out.provider,
                        "finished",
                        format!("from={from}"),
                    );
                    out.transfer_to = done.transfer_to;
                }
                Err(error) => {
                    log.add(
                        wave,
                        &out.step.id,
                        &out.provider,
                        "finished",
                        error.hebrew(),
                    );
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}

fn run_job(
    mut job: Job,
    barrier: Arc<Barrier>,
    in_flight: Arc<AtomicUsize>,
    max_in_flight: Arc<AtomicUsize>,
) -> JobOut {
    let mut logs = vec![
        LocalLog {
            provider: job.provider.clone(),
            event: "authorized".into(),
            detail: format!("write={}", job.grant.write_paths.join(",")),
        },
        LocalLog {
            provider: job.provider.clone(),
            event: "started".into(),
            detail: format!("worktree={}", job.worktree.root().display()),
        },
    ];
    in_flight.fetch_add(1, Ordering::SeqCst);
    barrier.wait();
    max_in_flight.fetch_max(in_flight.load(Ordering::SeqCst), Ordering::SeqCst);
    let mut transcript = vec![];
    let mut questions = vec![];
    let mut notes = vec![];
    let outcome = {
        let mut ctx = ExecCtx {
            provider: &job.provider,
            grant: &job.grant,
            tree: &mut job.worktree,
            transcript: &mut transcript,
            questions: &mut questions,
            handoff: None,
            notes: &mut notes,
        };
        job.specialist.execute(&mut ctx)
    };
    in_flight.fetch_sub(1, Ordering::SeqCst);
    for (event, detail) in notes {
        logs.push(LocalLog {
            provider: job.provider.clone(),
            event,
            detail,
        });
    }
    let (transfer_to, error) = match outcome {
        Ok(done) => {
            logs.push(LocalLog {
                provider: job.provider.clone(),
                event: "finished".into(),
                detail: String::new(),
            });
            (done.transfer_to, None)
        }
        Err(error) => {
            logs.push(LocalLog {
                provider: job.provider.clone(),
                event: "finished".into(),
                detail: error.hebrew(),
            });
            (None, Some(error))
        }
    };
    JobOut {
        specialist: Some(job.specialist),
        specialist_key: job.provider.clone(),
        step: job.step,
        provider: job.provider,
        executor: job.executor,
        base_rev: job.base_rev,
        base_files: job.base_files,
        files: job.worktree.files().clone(),
        root: job.worktree.root().to_path_buf(),
        grant: job.grant,
        transcript,
        questions,
        transfer_to,
        logs,
        handoffs: vec![],
        error,
    }
}

fn restore_jobs(slots: &mut BTreeMap<String, Box<dyn Specialist>>, jobs: Vec<Job>) {
    for job in jobs {
        slots.insert(job.provider, job.specialist);
    }
}

fn note_trace(traces: &mut BTreeMap<String, Trace>, out: &JobOut) {
    let trace = traces.entry(out.step.id.clone()).or_insert(Trace {
        work_root: None,
        handoffs: vec![],
    });
    trace.work_root = Some(out.root.clone());
    if trace.handoffs.len() < out.handoffs.len() {
        trace.handoffs = out.handoffs.clone();
    }
}

fn block_failed_deps(
    plan: &Plan,
    wave: u32,
    status: &mut BTreeMap<String, StepStatus>,
    granted: &BTreeMap<String, Granted>,
    log: &mut LogBuf,
) {
    let ids: Vec<String> = plan.steps.iter().map(|step| step.id.clone()).collect();
    for id in ids {
        if status.get(&id) != Some(&StepStatus::Pending) {
            continue;
        }
        let step = plan.steps.iter().find(|step| step.id == id).unwrap();
        let failed = step.depends_on.iter().any(|dep| {
            matches!(
                status.get(dep),
                Some(StepStatus::Rejected | StepStatus::Blocked)
            )
        });
        if failed {
            let provider = granted
                .get(&id)
                .map(|item| item.grant.provider.clone())
                .unwrap_or_default();
            log.add(wave, &id, &provider, "blocked", "dependency");
            status.insert(id, StepStatus::Blocked);
        }
    }
}

fn select_batch(
    plan: &Plan,
    wave: u32,
    status: &BTreeMap<String, StepStatus>,
    granted: &BTreeMap<String, Granted>,
    log: &mut LogBuf,
) -> Vec<BatchItem> {
    let mut batch: Vec<BatchItem> = vec![];
    for step in &plan.steps {
        if status.get(&step.id) != Some(&StepStatus::Pending) {
            continue;
        }
        if !step
            .depends_on
            .iter()
            .all(|dep| status.get(dep) == Some(&StepStatus::Done))
        {
            continue;
        }
        let Some(item) = granted.get(&step.id) else {
            continue;
        };
        let mut reasons = vec![];
        for other in &batch {
            if plan::scopes_overlap(&other.step.paths, &step.paths) {
                reasons.push(format!("overlaps {}", other.step.id));
            }
            if other.provider == item.grant.provider {
                reasons.push(format!("provider-busy {}", item.grant.provider));
            }
        }
        if reasons.is_empty() {
            batch.push(BatchItem {
                step: step.clone(),
                provider: item.grant.provider.clone(),
                executor: item.executor.clone(),
                grant: item.grant.clone(),
            });
        } else {
            log.add(
                wave,
                &step.id,
                &item.grant.provider,
                "serialized",
                reasons.join("; "),
            );
        }
    }
    batch
}

fn log_decision(wave: u32, decision: &queue::QueueDecision, log: &mut LogBuf) {
    log.add(
        wave,
        &decision.step,
        &decision.provider,
        "rebased",
        format!("from={} onto={}", decision.from_rev, decision.onto_rev),
    );
    if decision.landed {
        log.add(
            wave,
            &decision.step,
            &decision.provider,
            "gate-pass",
            "phase=queue",
        );
        log.add(
            wave,
            &decision.step,
            &decision.provider,
            "landed",
            format!("rev={}", decision.onto_rev + 1),
        );
    } else {
        let phase = if decision.gate_passed.is_some() {
            "phase=queue"
        } else {
            "phase=queue-conflict"
        };
        log.add(
            wave,
            &decision.step,
            &decision.provider,
            "gate-fail",
            format!("{phase} {}", decision.reason),
        );
        log.add(
            wave,
            &decision.step,
            &decision.provider,
            "rejected",
            decision.reason.clone(),
        );
    }
}

fn artifacts_of(base: &FileTree, current: &FileTree) -> Vec<Artifact> {
    tree::changes(base, current)
        .into_iter()
        .filter_map(|(path, op)| match op {
            tree::DiffOp::Write(content) => Some(Artifact {
                sha256: sha256::hex(content.as_bytes()),
                path,
            }),
            tree::DiffOp::Delete => None,
        })
        .collect()
}

fn safe_step_id(id: &str) -> bool {
    !id.is_empty()
        && id != "."
        && id != ".."
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains('\0')
}

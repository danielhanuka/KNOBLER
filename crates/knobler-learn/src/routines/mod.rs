//! Standing objectives and routines (ORC-08, PRJ-04).
//!
//! The owner states an outcome. KNOBLER schedules crash fuzzing, duplicate
//! unification, dead-code removal and dependency watch. Crash reports, test
//! failures and CI failures map build → commit and reproduce in a git worktree.
//! A change is made by a caller-supplied fixer and counts as gated only after
//! `knobler-gates` accepts it with caller-supplied probe and auditor.
//!
//! Quiet hours belong to the owner: while any objective of the project is in
//! quiet hours, every routine of the project defers. Budgets are per objective
//! and window. Exploration spends USD 0: a metered tick, or a fixer or auditor
//! whose billing is not free, is refused. Dependency watch never fetches.

mod analyze;
mod drive;
mod exec;
mod fuzz;
mod gittool;
mod propose;
mod schedule;
mod store;
mod types;

use std::path::Path;

use knobler_store::Store;
use sha2::{Digest, Sha256};

pub use exec::{ExecResult, RunLimits};
pub use fuzz::{
    APP_PROGRAM, APP_TEST_PROGRAM, CI_PROGRAM, CI_SIGNATURE, CRASH_SIGNATURE, SEEDED_LIMIT,
    TEST_PROGRAM, TEST_SIGNATURE,
};
pub use knobler_gates::{
    Auditor, Config as GateConfig, Identity, Metric, PerformanceProbe, Phase, Verdict,
};
pub use propose::{Billing, ChangeTools, CrashContext, FixRequest, Fixer, GateSpec, Toolbox};
pub use schedule::{in_quiet_hours, routines_for_statement};
pub use types::*;

/// Coordinator. All durable state goes through the daemon journal.
pub struct Routines;

impl Routines {
    pub fn state_objective(
        store: &mut Store,
        input: ObjectiveInput,
    ) -> Result<StandingObjective, RoutineError> {
        validate_line(&input.project_id, "project_id must be a short single line")?;
        validate_line(&input.op_id, "op_id must be a short single line")?;
        validate_line(&input.at, "at must be a short single line")?;
        validate_budget(&input.budget)?;
        validate_quiet(&input.quiet)?;
        if input.statement.trim().is_empty() || input.statement.chars().any(|ch| ch.is_control()) {
            return Err(RoutineError::Validation(
                "statement must be non-empty and single-line",
            ));
        }
        let routines = routines_for_statement(&input.statement);
        if routines.is_empty() {
            return Err(RoutineError::Validation(
                "statement did not schedule a known routine",
            ));
        }
        let objective_id = stable_id(
            "obj",
            &[
                &input.project_id,
                &schedule::normalize_statement(&input.statement),
            ],
        );
        let state = store::load(store, &input.project_id)?;
        if let Some(existing) = state
            .objectives
            .iter()
            .find(|item| item.op_id == input.op_id)
        {
            if existing.statement == input.statement
                && existing.budget == input.budget
                && existing.quiet == input.quiet
            {
                return Ok(existing.clone());
            }
            return Err(RoutineError::OperationConflict(
                "objective op_id reused with a different statement",
            ));
        }
        if !matches!(state.op_owner(&input.op_id), OpOwner::None) {
            return Err(RoutineError::OperationConflict(
                "op_id already belongs to another routine record",
            ));
        }
        let expected_rev = state
            .objectives
            .iter()
            .find(|item| item.objective_id == objective_id)
            .map(|item| item.rev)
            .unwrap_or(0);
        let mut objective = StandingObjective {
            objective_id: objective_id.clone(),
            project_id: input.project_id.clone(),
            op_id: input.op_id.clone(),
            statement: input.statement.clone(),
            routines,
            budget: input.budget,
            quiet: input.quiet,
            stated_at: input.at.clone(),
            rev: 0,
        };
        let rev = store::append_record(
            store,
            &input.project_id,
            &format!("routine:objective:{objective_id}"),
            expected_rev,
            store::EVENT_OBJECTIVE,
            &input.at,
            &input.op_id,
            &objective,
            &objective.statement,
        )?;
        objective.rev = rev;
        Ok(objective)
    }

    pub fn register_build(
        store: &mut Store,
        input: BuildInput,
    ) -> Result<BuildRecord, RoutineError> {
        validate_line(&input.project_id, "project_id must be a short single line")?;
        validate_line(&input.op_id, "op_id must be a short single line")?;
        validate_line(&input.at, "at must be a short single line")?;
        validate_line(&input.build_id, "build_id must be a short single line")?;
        let commit = input.commit.to_ascii_lowercase();
        validate_commit(&commit)?;
        let state = store::load(store, &input.project_id)?;
        if let Some(existing) = state.builds.iter().find(|item| item.op_id == input.op_id) {
            if existing.build_id == input.build_id && existing.commit == commit {
                return Ok(existing.clone());
            }
            return Err(RoutineError::OperationConflict(
                "build op_id reused with a different build",
            ));
        }
        if let Some(existing) = state
            .builds
            .iter()
            .find(|item| item.build_id == input.build_id)
        {
            if existing.commit == commit {
                return Ok(existing.clone());
            }
            return Err(RoutineError::OperationConflict(
                "build_id already maps to a different commit",
            ));
        }
        if !matches!(state.op_owner(&input.op_id), OpOwner::None) {
            return Err(RoutineError::OperationConflict(
                "op_id already belongs to another routine record",
            ));
        }
        let build = BuildRecord {
            build_id: input.build_id.clone(),
            project_id: input.project_id.clone(),
            op_id: input.op_id.clone(),
            commit,
            recorded_at: input.at.clone(),
            rev: 0,
        };
        let rev = store::append_record(
            store,
            &input.project_id,
            &format!("routine:build:{}", input.build_id),
            0,
            store::EVENT_BUILD,
            &input.at,
            &input.op_id,
            &build,
            &format!("{} {}", build.build_id, build.commit),
        )?;
        let mut build = build;
        build.rev = rev;
        Ok(build)
    }

    pub fn record_diagnostic(
        store: &mut Store,
        input: DiagnosticInput,
    ) -> Result<DiagnosticReport, RoutineError> {
        validate_line(&input.project_id, "project_id must be a short single line")?;
        validate_line(&input.op_id, "op_id must be a short single line")?;
        validate_line(&input.at, "at must be a short single line")?;
        validate_line(&input.report_id, "report_id must be a short single line")?;
        validate_line(&input.build_id, "build_id must be a short single line")?;
        validate_program(&input.program)?;
        if input.signature.trim().is_empty() || input.signature.chars().any(|ch| ch == '\n') {
            return Err(RoutineError::Validation(
                "signature must be a non-empty single line",
            ));
        }
        for arg in &input.args {
            if arg.chars().any(|ch| ch.is_control()) {
                return Err(RoutineError::Validation(
                    "diagnostic args must be single line",
                ));
            }
        }
        let state = store::load(store, &input.project_id)?;
        if state.build(&input.build_id).is_none() {
            return Err(RoutineError::Validation(
                "diagnostic build_id is not registered",
            ));
        }
        if let Some(existing) = state
            .diagnostics
            .iter()
            .find(|item| item.op_id == input.op_id || item.report_id == input.report_id)
        {
            if existing.report_id == input.report_id
                && existing.build_id == input.build_id
                && existing.signature == input.signature
                && existing.program == input.program
                && existing.args == input.args
                && existing.kind == input.kind
            {
                return Ok(existing.clone());
            }
            return Err(RoutineError::OperationConflict(
                "diagnostic id reused with a different report",
            ));
        }
        if !matches!(state.op_owner(&input.op_id), OpOwner::None) {
            return Err(RoutineError::OperationConflict(
                "op_id already belongs to another routine record",
            ));
        }
        let report = DiagnosticReport {
            report_id: input.report_id.clone(),
            project_id: input.project_id.clone(),
            op_id: input.op_id.clone(),
            kind: input.kind,
            build_id: input.build_id.clone(),
            signature: input.signature.clone(),
            detail: input.detail.clone(),
            program: input.program.clone(),
            args: input.args.clone(),
            seed: input.seed,
            recorded_at: input.at.clone(),
            rev: 0,
        };
        let rev = store::append_record(
            store,
            &input.project_id,
            &format!("routine:diagnostic:{}", input.report_id),
            0,
            store::EVENT_DIAGNOSTIC,
            &input.at,
            &input.op_id,
            &report,
            &format!("{} {}", report.kind.as_str(), report.signature),
        )?;
        let mut report = report;
        report.rev = rev;
        Ok(report)
    }

    pub fn load(store: &Store, project_id: &str) -> Result<ProjectRoutineState, RoutineError> {
        validate_line(project_id, "project_id must be a short single line")?;
        store::load(store, project_id)
    }

    pub fn linkage(
        store: &Store,
        project_id: &str,
        report_id: &str,
    ) -> Result<DiagnosticLink, RoutineError> {
        let state = Self::load(store, project_id)?;
        link_of(&state, report_id)
    }

    /// Check out the report's build commit in a new git worktree and replay it.
    pub fn reproduce(
        store: &Store,
        project_id: &str,
        report_id: &str,
        repo: &Path,
        work_root: &Path,
    ) -> Result<Reproduction, RoutineError> {
        let state = Self::load(store, project_id)?;
        let link = link_of(&state, report_id)?;
        let report = state
            .diagnostic(report_id)
            .ok_or_else(|| RoutineError::NotFound(report_id.to_owned()))?
            .clone();
        let name = stable_id("repro", &[project_id, report_id]);
        let dest = gittool::fresh_worktree(repo, work_root, &name, &link.commit)?;
        let exec = exec::run_program(&RunLimits::default(), &dest, &report.program, &report.args)?;
        let reproduced = fuzz::reproduces(&exec, &report.signature);
        Ok(Reproduction {
            report_id: report.report_id,
            build_id: link.build_id,
            commit: link.commit,
            worktree: dest,
            exit_code: exec.exit_code,
            stderr: exec.stderr,
            reproduced,
        })
    }

    pub fn materialize_seeded_app(root: &Path, seed: u64) -> Result<SeededApp, RoutineError> {
        fuzz::materialize_seeded_app(root, seed)
    }

    /// Run the scheduled routines once. `tools` lends the workers for changes.
    pub fn tick(
        store: &mut Store,
        input: TickInput,
        tools: &mut Toolbox<'_>,
    ) -> Result<TickOutcome, RoutineError> {
        validate_line(&input.project_id, "project_id must be a short single line")?;
        validate_line(&input.op_id, "op_id must be a short single line")?;
        validate_line(&input.at, "at must be a short single line")?;
        if input.sources.len() > 32 {
            return Err(RoutineError::Validation("at most 32 source files"));
        }
        if input.pins.len() > 64 || input.previous_pins.len() > 64 {
            return Err(RoutineError::Validation("at most 64 package pins"));
        }
        let state = store::load(store, &input.project_id)?;
        if let Some(existing) = state
            .ticks
            .iter()
            .find(|tick| tick.outcome.op_id == input.op_id)
        {
            let mut outcome = existing.outcome.clone();
            outcome.idempotent_replay = true;
            return Ok(outcome);
        }
        if !matches!(state.op_owner(&input.op_id), OpOwner::None) {
            return Err(RoutineError::OperationConflict(
                "op_id already belongs to another routine record",
            ));
        }
        if input.metered {
            return Err(RoutineError::SpendBlocked);
        }
        tools.check_billing()?;
        if let Some(plan) = &input.crash {
            validate_program(&plan.program)?;
            fuzz::validate_corpus(&plan.corpus)?;
            if plan.rounds == 0 || plan.rounds > 256 {
                return Err(RoutineError::Validation("fuzz rounds must be in 1..=256"));
            }
        }
        let driven = drive::drive(&state, &input, tools)?;
        let stored = StoredTick {
            outcome: driven.outcome.clone(),
            charges: driven.charges,
            cursor_updated: driven.cursor.is_some(),
            etag: driven
                .cursor
                .as_ref()
                .and_then(|cursor| cursor.etag.clone())
                .unwrap_or_default(),
            etag_present: driven
                .cursor
                .as_ref()
                .and_then(|cursor| cursor.etag.as_ref())
                .is_some(),
            local_digest: driven
                .cursor
                .as_ref()
                .map(|cursor| cursor.local_digest.clone())
                .unwrap_or_default(),
        };
        store::append_record(
            store,
            &input.project_id,
            &format!("routine:tick:{}", input.op_id),
            0,
            store::EVENT_TICK,
            &input.at,
            &input.op_id,
            &stored,
            &search_tick(&stored.outcome),
        )?;
        Ok(driven.outcome)
    }
}

fn link_of(state: &ProjectRoutineState, report_id: &str) -> Result<DiagnosticLink, RoutineError> {
    let report = state
        .diagnostic(report_id)
        .ok_or_else(|| RoutineError::NotFound(format!("report {report_id}")))?;
    let build = state.build(&report.build_id).ok_or_else(|| {
        RoutineError::NotFound(format!("build {} for report {report_id}", report.build_id))
    })?;
    Ok(DiagnosticLink {
        report_id: report.report_id.clone(),
        build_id: build.build_id.clone(),
        commit: build.commit.clone(),
        kind: report.kind,
    })
}

fn crash_dedup(commit: &str, signature: &str) -> String {
    format!("crash:{commit}:{signature}")
}

fn stable_id(prefix: &str, parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER routine id v1\0");
    hasher.update(prefix.as_bytes());
    for part in parts {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    format!("{prefix}-{}", &types::hex(&hasher.finalize())[..20])
}

fn search_tick(outcome: &TickOutcome) -> String {
    let mut text = String::from("routine tick ");
    for decision in &outcome.decisions {
        text.push_str(decision.routine.as_str());
        text.push(' ');
        text.push_str(decision.action.as_str());
        text.push(' ');
    }
    text
}

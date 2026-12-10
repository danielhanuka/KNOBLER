//! One scheduler tick: decide, detect, then file through a single path.

use std::collections::BTreeMap;

use crate::compound::{EvidenceKind, EvidenceLink};

use super::analyze::{self, AnalysisFinding, WatchCursor, WatchOutcome};
use super::exec;
use super::fuzz::{self, CrashHit};
use super::gittool;
use super::propose::{
    CrashContext, FixRequest, Toolbox, hebrew_crash, hebrew_maintenance, make_and_gate,
};
use super::schedule;
use super::types::*;
use super::{crash_dedup, in_quiet_hours, stable_id};

pub(super) struct Driven {
    pub outcome: TickOutcome,
    pub charges: Vec<BudgetCharge>,
    pub cursor: Option<WatchCursor>,
}

/// Something a routine noticed that may become a proposal.
struct Candidate {
    finding: AnalysisFinding,
    crash: Option<Crash>,
}

struct Crash {
    context: CrashContext,
    exit_code: i32,
    commit: String,
    build_id: String,
    report_id: String,
    repro: std::path::PathBuf,
}

struct Detected {
    candidates: Vec<Candidate>,
    findings: Vec<Finding>,
    detail: String,
    cursor: Option<WatchCursor>,
    not_modified: bool,
}

impl Detected {
    fn quiet(detail: impl Into<String>) -> Self {
        Self {
            candidates: Vec::new(),
            findings: Vec::new(),
            detail: detail.into(),
            cursor: None,
            not_modified: false,
        }
    }
}

struct Tick<'s> {
    state: &'s ProjectRoutineState,
    input: &'s TickInput,
    charges: BTreeMap<(String, u64), BudgetCharge>,
    findings: Vec<Finding>,
    proposals: Vec<GatedProposal>,
    diagnostics: Vec<DiagnosticReport>,
}

pub(super) fn drive(
    state: &ProjectRoutineState,
    input: &TickInput,
    tools: &mut Toolbox<'_>,
) -> Result<Driven, RoutineError> {
    let quiet = state
        .objectives
        .iter()
        .any(|objective| in_quiet_hours(input.abs_minute, &objective.quiet));
    let mut tick = Tick {
        state,
        input,
        charges: BTreeMap::new(),
        findings: Vec::new(),
        proposals: Vec::new(),
        diagnostics: Vec::new(),
    };
    let mut decisions = Vec::new();
    let mut cursor = None;

    // Start after the routine that last consumed a run. A budget of one run
    // per window then rotates, instead of giving every window to whichever
    // routine is first and still has input.
    for routine in routine_order(state) {
        let sponsors: Vec<&StandingObjective> = state
            .objectives
            .iter()
            .filter(|objective| objective.routines.contains(&routine))
            .collect();
        if sponsors.is_empty() {
            continue;
        }
        let mut decide = |action, detail: String| {
            decisions.push(RoutineDecision {
                routine,
                action,
                detail,
            });
        };
        if quiet {
            decide(ScheduleAction::DeferredQuietHours, "quiet hours".into());
            continue;
        }
        let fundable: Vec<&StandingObjective> = sponsors
            .into_iter()
            .filter(|objective| tick.used(objective).0 < objective.budget.max_runs)
            .collect();
        if fundable.is_empty() {
            decide(
                ScheduleAction::DeferredBudget,
                "run budget exhausted".into(),
            );
            continue;
        }
        if !has_input(routine, input) {
            decide(
                ScheduleAction::SkippedNoInput,
                "no input for this routine".into(),
            );
            continue;
        }
        // A broken checkout or program must not stop the other routines.
        let result = tick.detect(routine, tools).and_then(|mut detected| {
            let (action, detail) = tick.file(routine, &fundable, &mut detected, tools)?;
            Ok((action, detail, detected))
        });
        match result {
            Ok((_, _, detected)) if detected.not_modified => {
                decide(ScheduleAction::NotModified, detected.detail);
                continue;
            }
            Ok((action, detail, detected)) => {
                // An advanced cursor would hide findings that were not filed.
                if matches!(
                    action,
                    ScheduleAction::Ran | ScheduleAction::AlreadyProposed
                ) {
                    if let Some(update) = detected.cursor {
                        cursor = Some(update);
                    }
                }
                decide(action, detail);
            }
            Err(RoutineError::SpendBlocked) => return Err(RoutineError::SpendBlocked),
            Err(error) => decide(ScheduleAction::Failed, error.to_string()),
        }
        for objective in &fundable {
            tick.charge(objective).runs += 1;
        }
    }

    let runs_consumed = decisions
        .iter()
        .filter(|decision| decision.action.consumes_run())
        .count() as u64;
    let outcome = TickOutcome {
        op_id: input.op_id.clone(),
        at: input.at.clone(),
        abs_minute: input.abs_minute,
        decisions,
        findings: tick.findings,
        proposals_filed: tick.proposals.len() as u64,
        proposals: tick.proposals,
        diagnostics: tick.diagnostics,
        spend_usd: 0,
        runs_consumed,
        idempotent_replay: false,
    };
    Ok(Driven {
        outcome,
        charges: tick.charges.into_values().collect(),
        cursor,
    })
}

impl Tick<'_> {
    fn window(&self, objective: &StandingObjective) -> u64 {
        schedule::window_index(self.input.abs_minute, objective.budget.window_minutes)
    }

    /// Runs and proposals already spent in the objective's current window.
    fn used(&self, objective: &StandingObjective) -> (u64, u64) {
        let window = self.window(objective);
        self.state
            .ticks
            .iter()
            .flat_map(|tick| &tick.charges)
            .chain(self.charges.values())
            .filter(|charge| {
                charge.objective_id == objective.objective_id && charge.window == window
            })
            .fold((0, 0), |(runs, proposals), charge| {
                (runs + charge.runs, proposals + charge.proposals)
            })
    }

    fn charge(&mut self, objective: &StandingObjective) -> &mut BudgetCharge {
        let window = self.window(objective);
        self.charges
            .entry((objective.objective_id.clone(), window))
            .or_insert(BudgetCharge {
                objective_id: objective.objective_id.clone(),
                window,
                runs: 0,
                proposals: 0,
            })
    }

    fn existing(&self, dedup_key: &str) -> Option<&GatedProposal> {
        self.proposals
            .iter()
            .chain(&self.state.proposals)
            .find(|proposal| proposal.dedup_key == dedup_key)
    }

    /// Filed already, and nothing this tick could add to it.
    fn settled(&self, dedup_key: &str, tools: &Toolbox<'_>) -> bool {
        self.existing(dedup_key).is_some_and(|proposal| {
            proposal.gates_passed || tools.change.is_none() || self.input.project.is_none()
        })
    }

    fn detect(
        &mut self,
        routine: RoutineKind,
        tools: &Toolbox<'_>,
    ) -> Result<Detected, RoutineError> {
        let analysis = |found: Vec<AnalysisFinding>| {
            let detail = if found.is_empty() {
                "nothing to propose".to_owned()
            } else {
                found
                    .iter()
                    .map(|item| item.summary.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            let mut detected = Detected::quiet(detail);
            detected.candidates = found
                .into_iter()
                .map(|finding| Candidate {
                    finding,
                    crash: None,
                })
                .collect();
            detected
        };
        Ok(match routine {
            RoutineKind::CrashFuzz => self.detect_crashes(tools)?,
            RoutineKind::DuplicateUnification => {
                analysis(analyze::duplicate_findings(&self.input.sources))
            }
            RoutineKind::DeadCodeRemoval => {
                analysis(analyze::dead_code_findings(&self.input.sources))
            }
            RoutineKind::DependencyWatch => {
                let seen = self.state.watch_digest.as_ref().map(|digest| WatchCursor {
                    etag: self.state.watch_etag.clone(),
                    local_digest: digest.clone(),
                });
                match analyze::dependency_watch(
                    &self.input.pins,
                    &self.input.previous_pins,
                    self.input.feed.as_ref(),
                    seen.as_ref(),
                )
                .map_err(|_| {
                    RoutineError::Validation("feed etag must be a non-empty single line")
                })? {
                    WatchOutcome::NotModified => {
                        let mut detected =
                            Detected::quiet("conditional poll: etag and pins unchanged");
                        detected.not_modified = true;
                        detected
                    }
                    WatchOutcome::Evaluated { findings, cursor } => {
                        let mut detected = analysis(findings);
                        detected.cursor = Some(cursor);
                        detected
                    }
                }
            }
        })
    }

    /// Fuzz a throwaway checkout of HEAD, then replay each crash in a clean one.
    fn detect_crashes(&mut self, tools: &Toolbox<'_>) -> Result<Detected, RoutineError> {
        let (Some(project), Some(plan)) = (&self.input.project, &self.input.crash) else {
            return Ok(Detected::quiet("no checkout"));
        };
        let head = gittool::head(&project.repo)?;
        let scratch = gittool::fresh_worktree(&project.repo, &project.work_root, "fuzz", &head)?;
        let inputs = fuzz::candidates(&plan.corpus, plan.seed, plan.rounds);
        let report = fuzz::fuzz(&tools.limits, &scratch, &plan.program, &inputs);
        gittool::discard_worktree(&project.repo, &scratch)?;
        let report = report?;
        let mut detected = Detected::quiet(format!(
            "fuzzed {} inputs at {head}: {} crash signatures, {} hangs",
            inputs.len(),
            report.crashes.len(),
            report.hangs
        ));
        for hit in report.crashes {
            self.link_crash(tools, project, plan, &head, hit, &mut detected)?;
        }
        Ok(detected)
    }

    fn link_crash(
        &mut self,
        tools: &Toolbox<'_>,
        project: &ProjectTarget,
        plan: &CrashPlan,
        head: &str,
        hit: CrashHit,
        detected: &mut Detected,
    ) -> Result<(), RoutineError> {
        let dedup = crash_dedup(head, &hit.signature);
        let note = |summary: String| Finding {
            routine: RoutineKind::CrashFuzz,
            summary,
            dedup_key: dedup.clone(),
            proposal_id: String::new(),
        };
        let Some(build) = self.state.build_for_commit(head) else {
            detected.detail = format!("crash found but no build is registered for {head}");
            detected
                .findings
                .push(note(format!("unlinked crash {}", hit.signature)));
            return Ok(());
        };
        if self.settled(&dedup, tools) {
            detected.candidates.push(Candidate {
                finding: AnalysisFinding {
                    dedup_key: dedup.clone(),
                    summary: hit.signature,
                    artifact_path: plan.program.clone(),
                    note: String::new(),
                    suggested: None,
                },
                crash: None,
            });
            return Ok(());
        }
        let report_id = stable_id("crash", &[&self.input.project_id, head, &hit.signature]);
        let repro = gittool::fresh_worktree(&project.repo, &project.work_root, &report_id, head)?;
        let replay = exec::run_program(
            &tools.limits,
            &repro,
            &plan.program,
            std::slice::from_ref(&hit.input),
        )?;
        if !fuzz::reproduces(&replay, &hit.signature) {
            gittool::discard_worktree(&project.repo, &repro)?;
            detected
                .findings
                .push(note(format!("not reproduced: {}", hit.signature)));
            return Ok(());
        }
        self.diagnostics.push(DiagnosticReport {
            report_id: report_id.clone(),
            project_id: self.input.project_id.clone(),
            op_id: format!("{}.{report_id}", self.input.op_id),
            kind: DiagnosticKind::Crash,
            build_id: build.build_id.clone(),
            signature: hit.signature.clone(),
            detail: format!(
                "seed {} probes {} exit {}",
                plan.seed, hit.probes, hit.exit_code
            ),
            program: plan.program.clone(),
            args: vec![hit.input.clone()],
            seed: Some(plan.seed),
            recorded_at: self.input.at.clone(),
            rev: 0,
        });
        detected.candidates.push(Candidate {
            finding: AnalysisFinding {
                dedup_key: dedup,
                summary: hit.signature.clone(),
                artifact_path: plan.program.clone(),
                note: format!(
                    "routine: crash_fuzz\nprogram: {}\nsignature: {}\ncommit: {head}\n",
                    plan.program, hit.signature
                ),
                suggested: None,
            },
            crash: Some(Crash {
                context: CrashContext {
                    program: plan.program.clone(),
                    input: hit.input,
                    signature: hit.signature,
                },
                exit_code: hit.exit_code,
                commit: head.to_owned(),
                build_id: build.build_id.clone(),
                report_id,
                repro,
            }),
        });
        Ok(())
    }

    /// Dedup, check the proposal budget, make and gate the change, and file.
    fn file(
        &mut self,
        routine: RoutineKind,
        fundable: &[&StandingObjective],
        detected: &mut Detected,
        tools: &mut Toolbox<'_>,
    ) -> Result<(ScheduleAction, String), RoutineError> {
        self.findings.append(&mut detected.findings);
        let (mut filed, mut known, mut withheld) = (0, 0, 0);
        let mut rejected = Vec::new();
        for candidate in detected.candidates.drain(..) {
            let key = candidate.finding.dedup_key.clone();
            let mut finding = Finding {
                routine,
                summary: candidate.finding.summary.clone(),
                dedup_key: key.clone(),
                proposal_id: String::new(),
            };
            let previous = self.existing(&key).map(|item| item.proposal_id.clone());
            if self.settled(&key, tools) {
                known += 1;
                finding.proposal_id = previous.unwrap_or_default();
                self.findings.push(finding);
                continue;
            }
            // Gating an already filed note costs no new proposal.
            let affordable = previous.is_some()
                || fundable
                    .iter()
                    .any(|objective| self.used(objective).1 < objective.budget.max_proposals);
            if !affordable {
                withheld += 1;
                self.discard_repro(&candidate)?;
                self.findings.push(finding);
                continue;
            }
            let proposal_id = previous.clone().unwrap_or_else(|| {
                stable_id("rprop", &[&self.input.project_id, &self.input.op_id, &key])
            });
            match self.propose(routine, &proposal_id, &candidate, tools) {
                Ok(proposal) => {
                    if previous.is_none() {
                        for objective in fundable {
                            if self.used(objective).1 < objective.budget.max_proposals {
                                self.charge(objective).proposals += 1;
                            }
                        }
                    }
                    finding.proposal_id = proposal_id;
                    filed += 1;
                    self.proposals.push(proposal);
                }
                Err(RoutineError::GateFailed(message)) => {
                    self.discard_repro(&candidate)?;
                    finding.summary = format!("gates failed for {}: {message}", finding.summary);
                    rejected.push(message);
                }
                Err(error) => return Err(error),
            }
            self.findings.push(finding);
        }
        let detail = detected.detail.clone();
        Ok(if !rejected.is_empty() {
            (ScheduleAction::GatesFailed, rejected.join("; "))
        } else if withheld > 0 {
            (
                ScheduleAction::ProposalWithheld,
                format!("{detail}; proposal budget exhausted"),
            )
        } else if filed == 0 && known > 0 {
            (ScheduleAction::AlreadyProposed, detail)
        } else {
            (ScheduleAction::Ran, detail)
        })
    }

    fn discard_repro(&self, candidate: &Candidate) -> Result<(), RoutineError> {
        match (&candidate.crash, &self.input.project) {
            (Some(crash), Some(project)) => gittool::discard_worktree(&project.repo, &crash.repro),
            _ => Ok(()),
        }
    }

    fn propose(
        &self,
        routine: RoutineKind,
        proposal_id: &str,
        candidate: &Candidate,
        tools: &mut Toolbox<'_>,
    ) -> Result<GatedProposal, RoutineError> {
        let finding = &candidate.finding;
        let crash = candidate.crash.as_ref();
        let verified = match (tools.change.as_mut(), &self.input.project) {
            (Some(change), Some(project)) => {
                let commit = match crash {
                    Some(crash) => crash.commit.clone(),
                    None => gittool::head(&project.repo)?,
                };
                // Analysis ran on caller snapshots; they must match the commit.
                let expected: Vec<(String, String)> = match routine {
                    RoutineKind::DuplicateUnification | RoutineKind::DeadCodeRemoval => self
                        .input
                        .sources
                        .iter()
                        .map(|source| (source.path.clone(), source.content.clone()))
                        .collect(),
                    _ => Vec::new(),
                };
                for (path, _) in &expected {
                    validate_program(path)?;
                }
                let request = FixRequest {
                    routine,
                    checkout: Default::default(),
                    commit: commit.clone(),
                    summary: finding.summary.clone(),
                    note: finding.note.clone(),
                    crash: crash.map(|crash| crash.context.clone()),
                    suggested: finding.suggested.clone(),
                };
                Some((
                    commit,
                    make_and_gate(
                        change,
                        &tools.limits,
                        &project.repo,
                        &project.work_root,
                        request,
                        &expected,
                    )?,
                ))
            }
            _ => None,
        };
        let gated = verified.is_some();
        let mut evidence = vec![EvidenceLink {
            kind: EvidenceKind::Attachment,
            reference: finding.dedup_key.clone(),
            digest: None,
            summary: finding.summary.clone(),
        }];
        if let Some(crash) = crash {
            evidence.push(EvidenceLink {
                kind: EvidenceKind::Receipt,
                reference: crash.build_id.clone(),
                digest: None,
                summary: format!("build {} commit {}", crash.build_id, crash.commit),
            });
            evidence.push(EvidenceLink {
                kind: EvidenceKind::Attachment,
                reference: crash.repro.display().to_string(),
                digest: None,
                summary: format!(
                    "reproduced exit {} signature {}",
                    crash.exit_code, crash.context.signature
                ),
            });
        }
        let hebrew = match crash {
            Some(crash) => hebrew_crash(
                &crash.context,
                &crash.commit,
                &crash.build_id,
                crash.exit_code,
                gated,
            ),
            None => hebrew_maintenance(routine, &finding.summary, &finding.artifact_path, gated),
        };
        let mut proposal = GatedProposal {
            proposal_id: proposal_id.to_owned(),
            project_id: self.input.project_id.clone(),
            routine,
            dedup_key: finding.dedup_key.clone(),
            created_at: self.input.at.clone(),
            hebrew,
            artifact_path: finding.artifact_path.clone(),
            artifact: finding.note.clone(),
            commit: crash.map(|crash| crash.commit.clone()).unwrap_or_default(),
            build_id: crash
                .map(|crash| crash.build_id.clone())
                .unwrap_or_default(),
            report_id: crash
                .map(|crash| crash.report_id.clone())
                .unwrap_or_default(),
            repro_worktree: crash
                .map(|crash| crash.repro.display().to_string())
                .unwrap_or_default(),
            fix_worktree: String::new(),
            gate_runner: "none".into(),
            gate_evidence_path: String::new(),
            gate_evidence_digest: String::new(),
            gates_passed: false,
            spend_usd: 0,
            evidence: Vec::new(),
            rev: 0,
        };
        if let Some((commit, verified)) = verified {
            proposal.commit = commit;
            proposal.artifact_path = verified.paths.join(", ");
            proposal.artifact = verified.patch;
            proposal.fix_worktree = verified.worktree.display().to_string();
            proposal.gate_runner = "knobler-gates".into();
            proposal.gate_evidence_path = verified.evidence.display().to_string();
            proposal.gate_evidence_digest = verified.digest.clone();
            proposal.gates_passed = true;
            evidence.push(EvidenceLink {
                kind: EvidenceKind::GateLog,
                reference: verified.evidence.display().to_string(),
                digest: Some(verified.digest),
                summary: "completion gates passed".into(),
            });
        }
        proposal.evidence = evidence;
        Ok(proposal)
    }
}

fn routine_order(state: &ProjectRoutineState) -> [RoutineKind; 4] {
    let mut order = RoutineKind::canonical();
    let Some(last) = state.ticks.iter().rev().find_map(|tick| {
        tick.outcome
            .decisions
            .iter()
            .rev()
            .find(|decision| decision.action.consumes_run())
            .map(|decision| decision.routine)
    }) else {
        return order;
    };
    let Some(index) = order.iter().position(|routine| *routine == last) else {
        return order;
    };
    order.rotate_left(index + 1);
    order
}

fn has_input(routine: RoutineKind, input: &TickInput) -> bool {
    match routine {
        RoutineKind::CrashFuzz => input.crash.is_some() && input.project.is_some(),
        RoutineKind::DuplicateUnification | RoutineKind::DeadCodeRemoval => {
            !input.sources.is_empty()
        }
        RoutineKind::DependencyWatch => !input.pins.is_empty() || input.feed.is_some(),
    }
}

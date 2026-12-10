//! Rule-based routing, cascade, race, utility calls and outcome statistics
//! (ORC-04, ORC-10, LRN-03).
//!
//! Everything here chooses only among adapters that pass the zero-cost dispatch gate
//! (`models::select`). An unknown or metered adapter never appears in a ladder, a race or a
//! switch. A quota error is never retried; it moves on to the next eligible adapter or pauses.
//! DONE is not set here: a cascade or race hands a result to the gate runner and the merge
//! queue, and only a landed gate pass counts.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use knobler_proto::QuotaStatus;
use knobler_providers::manifest::Manifest;
use knobler_providers::policy::{self, QuotaDecision};

use crate::confine::{ConfineError, Worktree};
use crate::handoff::HandoffPackage;
use crate::models::{self, Selection};
use crate::orchestrate::{Report, StepStatus};
use crate::plan::{Plan, Step};
use crate::queue::{Finished, GatePhase, GateRunner, IntegrationBranch, MergeQueue};
use crate::tree::{self, FileTree};

/// One rung of a ladder: an adapter and the quota units one attempt on it uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub adapter: String,
    pub model: Option<String>,
    pub cost: u32,
}

/// Routing rules per task family (the step's specialist). Each order runs cheap to strong.
#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub by_family: BTreeMap<String, Vec<Tier>>,
    pub default: Vec<Tier>,
}

/// An eligible rung with the selection that will be recorded for the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rung {
    pub selection: Selection,
    pub cost: u32,
}

impl Rules {
    /// The ladder for a task family. Rungs that fail the dispatch gate or the model gate are
    /// dropped, never replaced.
    pub fn ladder(&self, manifests: &[Manifest], family: &str) -> Vec<Rung> {
        let tiers = self.by_family.get(family).unwrap_or(&self.default);
        tiers
            .iter()
            .filter_map(|tier| {
                let selection =
                    models::select(manifests, &tier.adapter, tier.model.as_deref()).ok()?;
                let manifest = manifests.iter().find(|m| m.id == tier.adapter)?;
                policy::model_gate(manifest, tier.model.as_deref()).ok()?;
                Some(Rung {
                    selection,
                    cost: tier.cost,
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttemptError {
    /// The adapter's quota is exhausted. The same adapter is never asked again.
    Quota,
    Failed(String),
}

/// Runs one attempt of a step on one selected adapter and returns the resulting tree.
pub trait Attempter {
    fn attempt(
        &mut self,
        selection: &Selection,
        step: &Step,
        base: &FileTree,
    ) -> Result<FileTree, AttemptError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    GatePass,
    GateFail(String),
    Quota,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptRecord {
    pub adapter: String,
    pub cost: u32,
    pub outcome: Outcome,
}

#[derive(Clone, Debug)]
pub struct CascadeResult {
    pub winner: Option<(Selection, FileTree)>,
    pub attempts: Vec<AttemptRecord>,
}

impl CascadeResult {
    /// Quota units spent. A quota-refused attempt spent nothing.
    pub fn quota_units(&self) -> u32 {
        self.attempts
            .iter()
            .filter(|a| a.outcome != Outcome::Quota)
            .map(|a| a.cost)
            .sum()
    }
}

/// Cheap draft, deterministic gate, escalation: walk the ladder from the cheapest rung and stop
/// at the first result that passes the gate runner.
pub fn cascade(
    ladder: &[Rung],
    step: &Step,
    base: &FileTree,
    attempter: &mut dyn Attempter,
    gate: &dyn GateRunner,
) -> CascadeResult {
    let mut attempts = vec![];
    for rung in ladder {
        let adapter = rung.selection.adapter.clone();
        let outcome = match attempter.attempt(&rung.selection, step, base) {
            Err(AttemptError::Quota) => Outcome::Quota,
            Err(AttemptError::Failed(reason)) => Outcome::Failed(reason),
            Ok(tree) => match gate.rerun(GatePhase::Alone, step, &tree) {
                Ok(()) => {
                    attempts.push(AttemptRecord {
                        adapter,
                        cost: rung.cost,
                        outcome: Outcome::GatePass,
                    });
                    return CascadeResult {
                        winner: Some((rung.selection.clone(), tree)),
                        attempts,
                    };
                }
                Err(reason) => Outcome::GateFail(reason),
            },
        };
        attempts.push(AttemptRecord {
            adapter,
            cost: rung.cost,
            outcome,
        });
    }
    CascadeResult {
        winner: None,
        attempts,
    }
}

/// Cross-family review: the reviewer is the first eligible adapter whose family differs from
/// the author's.
pub fn reviewer_for(manifests: &[Manifest], author_family: &models::Family) -> Option<Selection> {
    models::cascade_other_family(manifests, author_family)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchDecision {
    Switch {
        to: String,
        executor: String,
    },
    Pause {
        window: Option<String>,
        reset_at: Option<String>,
    },
}

/// What to do when `from` runs out of quota mid-task: move to an eligible adapter the owner
/// allowed, or pause until the window resets. Never retries `from`, never picks a paid adapter.
pub fn switch_on_quota(
    manifests: &[Manifest],
    from: &str,
    allowed: &[String],
    status: &QuotaStatus,
) -> Option<SwitchDecision> {
    let exhausted = manifests.iter().find(|m| m.id == from)?;
    let candidates: Vec<(&Manifest, bool)> = manifests
        .iter()
        .map(|m| (m, allowed.iter().any(|a| a == &m.id)))
        .collect();
    Some(match policy::on_quota(exhausted, status, &candidates) {
        QuotaDecision::Fallback(to) => {
            let manifest = manifests.iter().find(|m| m.id == to)?;
            SwitchDecision::Switch {
                executor: policy::executor_label(manifest, None),
                to,
            }
        }
        QuotaDecision::Pause { window, reset_at } => SwitchDecision::Pause { window, reset_at },
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchError {
    Incomplete(Vec<&'static str>),
    /// The package was compiled against a different harness than the target will run under.
    HarnessMismatch,
    PlanMismatch,
}

/// A package may be handed to the next provider only when it is complete, carries the approved
/// plan and was built under the compiled harness the target runs under.
pub fn verify_switch(
    package: &HandoffPackage,
    approved: &Plan,
    compiled_harness_digest: &str,
) -> Result<(), SwitchError> {
    let gaps = package.incomplete();
    if !gaps.is_empty() {
        return Err(SwitchError::Incomplete(gaps));
    }
    if package.plan_digest != approved.digest() {
        return Err(SwitchError::PlanMismatch);
    }
    if package.harness_manifest_digest != compiled_harness_digest {
        return Err(SwitchError::HarnessMismatch);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Race

/// A contender in a race: runs the step in its own worktree.
pub trait Racer: Send {
    fn selection(&self) -> &Selection;
    fn run(&mut self, worktree: &mut Worktree, step: &Step) -> Result<(), AttemptError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RaceError {
    /// A race needs at least two contenders on different adapters.
    TooFewContenders,
    DuplicateAdapter(String),
    /// The contender is not an eligible, zero-cost adapter.
    Ineligible(String),
    Confine(ConfineError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlternativeState {
    /// Passed the gates but finished after the winner.
    LatePass,
    GateFail(String),
    Quota,
    Failed(String),
    /// Passed alone, but the merge queue refused it.
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alternative {
    pub adapter: String,
    pub diff: String,
    pub state: AlternativeState,
}

#[derive(Clone, Debug)]
pub struct RaceResult {
    /// The single result that passed every gate and landed. `None` means no DONE.
    pub done: Option<Winner>,
    pub alternatives: Vec<Alternative>,
    pub branch: IntegrationBranch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Winner {
    pub adapter: String,
    pub executor: String,
    pub rev: u64,
}

/// Finish order, contender index and result of one racer.
type Finish = (usize, usize, Result<FileTree, AttemptError>);

/// Race one step on several eligible adapters in separate worktrees. The gate runner keeps the
/// first finisher that passes every gate; the others are stored as alternatives.
pub fn race(
    manifests: &[Manifest],
    work_root: &std::path::Path,
    step: &Step,
    base: &FileTree,
    mut contenders: Vec<Box<dyn Racer>>,
    gate: &dyn GateRunner,
) -> Result<RaceResult, RaceError> {
    if contenders.len() < 2 {
        return Err(RaceError::TooFewContenders);
    }
    let mut seen = vec![];
    for contender in &contenders {
        let selection = contender.selection();
        let adapter = selection.adapter.clone();
        if seen.contains(&adapter) {
            return Err(RaceError::DuplicateAdapter(adapter));
        }
        let eligible = manifests.iter().find(|m| m.id == adapter).is_some_and(|m| {
            policy::dispatch_gate(m).is_ok()
                && policy::model_gate(m, selection.model.as_deref()).is_ok()
        });
        if !eligible {
            return Err(RaceError::Ineligible(adapter));
        }
        seen.push(adapter);
    }
    let mut trees = vec![];
    for contender in &contenders {
        let root: PathBuf = work_root.join(format!(
            "race-{}-{}",
            step.id,
            contender.selection().adapter
        ));
        let mut tree = Worktree::create(root, step.paths.clone()).map_err(RaceError::Confine)?;
        tree.seed(base).map_err(RaceError::Confine)?;
        trees.push(tree);
    }

    let order = AtomicUsize::new(0);
    let finished: Mutex<Vec<Finish>> = Mutex::new(vec![]);
    thread::scope(|scope| {
        for (index, (contender, tree)) in contenders.iter_mut().zip(trees.iter_mut()).enumerate() {
            let order = &order;
            let finished = &finished;
            scope.spawn(move || {
                let result = contender.run(tree, step).map(|()| tree.files().clone());
                let at = order.fetch_add(1, Ordering::SeqCst);
                finished
                    .lock()
                    .expect("race results lock")
                    .push((at, index, result));
            });
        }
    });
    let mut finished = finished.into_inner().expect("race results lock");
    finished.sort_by_key(|(at, _, _)| *at);

    let mut branch = IntegrationBranch {
        rev: 1,
        files: base.clone(),
        landed: vec![],
    };
    let mut alternatives = vec![];
    let mut done: Option<Winner> = None;
    for (_, index, result) in finished {
        let selection = contenders[index].selection().clone();
        let adapter = selection.adapter.clone();
        let tree = match result {
            Ok(tree) => tree,
            Err(AttemptError::Quota) => {
                alternatives.push(Alternative {
                    adapter,
                    diff: String::new(),
                    state: AlternativeState::Quota,
                });
                continue;
            }
            Err(AttemptError::Failed(reason)) => {
                alternatives.push(Alternative {
                    adapter,
                    diff: String::new(),
                    state: AlternativeState::Failed(reason),
                });
                continue;
            }
        };
        let diff = tree::unified_diff(base, &tree);
        if done.is_some() {
            // The first passing result is already kept; later ones are stored, not gated into DONE.
            let state = match gate.rerun(GatePhase::Alone, step, &tree) {
                Ok(()) => AlternativeState::LatePass,
                Err(reason) => AlternativeState::GateFail(reason),
            };
            alternatives.push(Alternative {
                adapter,
                diff,
                state,
            });
            continue;
        }
        if let Err(reason) = gate.rerun(GatePhase::Alone, step, &tree) {
            alternatives.push(Alternative {
                adapter,
                diff,
                state: AlternativeState::GateFail(reason),
            });
            continue;
        }
        let mut queue = MergeQueue::default();
        queue.push(Finished {
            step: step.clone(),
            provider: adapter.clone(),
            base_rev: branch.rev,
            base: base.clone(),
            diff: tree::changes(base, &tree),
        });
        let decisions = queue.drain(&mut branch, gate);
        match decisions.first() {
            Some(decision) if decision.landed => {
                done = Some(Winner {
                    adapter,
                    executor: selection.executor,
                    rev: branch.rev,
                });
            }
            Some(decision) => alternatives.push(Alternative {
                adapter,
                diff,
                state: AlternativeState::Refused(decision.reason.clone()),
            }),
            None => alternatives.push(Alternative {
                adapter,
                diff,
                state: AlternativeState::Refused(String::new()),
            }),
        }
    }
    Ok(RaceResult {
        done,
        alternatives,
        branch,
    })
}

// ---------------------------------------------------------------------------------------------
// Utility calls

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UtilityKind {
    Classification,
    Summary,
    Triage,
}

/// Measured adequacy of the local model per utility kind, as a fraction of the benchmark it got
/// right. A kind with no measurement is not routed locally.
#[derive(Clone, Debug, Default)]
pub struct Adequacy {
    pub measured: BTreeMap<UtilityKind, f64>,
    pub threshold: f64,
}

/// The local adapter: eligible, with every endpoint on loopback.
pub fn local_adapter(manifests: &[Manifest]) -> Option<Selection> {
    manifests
        .iter()
        .filter(|m| !m.endpoints.is_empty() && m.endpoints.iter().all(|e| policy::is_loopback(e)))
        .find_map(|m| models::select(manifests, &m.id, None).ok())
}

/// `Some(local)` only where the benchmark shows the local model adequate; otherwise the caller
/// uses its normal route.
pub fn utility_route(
    manifests: &[Manifest],
    kind: UtilityKind,
    adequacy: &Adequacy,
) -> Option<Selection> {
    let measured = adequacy.measured.get(&kind)?;
    if *measured < adequacy.threshold {
        return None;
    }
    local_adapter(manifests)
}

// ---------------------------------------------------------------------------------------------
// Statistics and the learned router

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatRow {
    pub step: String,
    pub provider: String,
    pub family: String,
    pub verified: bool,
    pub attempts: u32,
    pub quota_units: u32,
    /// Stable token: `gate-fail`, `handoff`, `rejected`, or `-`.
    pub failure_mode: String,
}

impl StatRow {
    pub fn render(&self) -> String {
        format!(
            "step={} provider={} family={} verified={} attempts={} quota={} failure={}",
            self.step,
            self.provider,
            self.family,
            self.verified,
            self.attempts,
            self.quota_units,
            self.failure_mode
        )
    }
}

/// One row per step that ran to a verdict (DONE or rejected). Verified means the gate runner
/// landed it; the provider is the one that landed (or last ran) the step.
pub fn rows_from_report(
    plan: &Plan,
    report: &Report,
    costs: &BTreeMap<String, u32>,
) -> Vec<StatRow> {
    let mut rows = vec![];
    for step in &plan.steps {
        let Some(record) = report.steps.get(&step.id) else {
            continue;
        };
        let verified = match record.status {
            StepStatus::Done => true,
            StepStatus::Rejected => false,
            StepStatus::Pending | StepStatus::Blocked => continue,
        };
        let lines: Vec<_> = report.log.iter().filter(|l| l.step == step.id).collect();
        let started: Vec<_> = lines.iter().filter(|l| l.event == "started").collect();
        let provider = lines
            .iter()
            .rev()
            .find(|l| l.event == "landed" || l.event == "rejected")
            .or(lines.last())
            .map(|l| l.provider.clone())
            .unwrap_or_default();
        let failure_mode = if verified {
            "-"
        } else if lines.iter().any(|l| l.event == "gate-fail") {
            "gate-fail"
        } else {
            "rejected"
        };
        rows.push(StatRow {
            step: step.id.clone(),
            provider,
            family: step.specialist.clone(),
            verified,
            attempts: started.len() as u32,
            quota_units: started
                .iter()
                .map(|l| costs.get(&l.provider).copied().unwrap_or(1))
                .sum(),
            failure_mode: if !record.handoffs.is_empty() && verified {
                "handoff".to_string()
            } else {
                failure_mode.to_string()
            },
        });
    }
    rows
}

/// Rows accumulated across runs, keyed by provider and task family.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub rows: Vec<StatRow>,
}

impl Stats {
    pub fn record(&mut self, rows: impl IntoIterator<Item = StatRow>) {
        self.rows.extend(rows);
    }

    /// (verified, total) for a provider and family.
    pub fn tally(&self, provider: &str, family: &str) -> (u32, u32) {
        self.rows
            .iter()
            .filter(|r| r.provider == provider && r.family == family)
            .fold((0, 0), |(v, t), r| (v + u32::from(r.verified), t + 1))
    }
}

/// LRN-03: pick the eligible provider with the best verified rate for the family, but only when
/// it has at least `min_samples` rows and strictly beats the baseline's rate. Otherwise stay on
/// the baseline. The choice is only ever among `eligible`, so learning never spends money: when
/// the baseline is itself not eligible, the best eligible provider (or the first) is returned.
pub fn learned_choice(
    stats: &Stats,
    family: &str,
    eligible: &[String],
    baseline: &str,
    min_samples: u32,
) -> String {
    let rate = |provider: &str| {
        let (v, t) = stats.tally(provider, family);
        (t >= min_samples && t > 0).then(|| f64::from(v) / f64::from(t))
    };
    let base_rate = rate(baseline).unwrap_or(0.0);
    // The baseline competes only while it is eligible; otherwise track the best eligible one.
    let mut best: Option<(String, f64)> = None;
    for provider in eligible {
        if let Some(r) = rate(provider) {
            if best.as_ref().is_none_or(|(_, br)| r > *br) {
                best = Some((provider.clone(), r));
            }
        }
    }
    if let Some((provider, r)) = &best {
        if *r > base_rate {
            return provider.clone();
        }
    }
    if eligible.iter().any(|e| e == baseline) {
        return baseline.to_string();
    }
    best.map(|(p, _)| p)
        .or_else(|| eligible.first().cloned())
        .unwrap_or_else(|| baseline.to_string())
}

/// Exploration: the eligible provider with the fewest samples for the family, ties by order.
/// Only eligible zero-cost providers are ever candidates.
pub fn explore(stats: &Stats, family: &str, eligible: &[String]) -> Option<String> {
    eligible
        .iter()
        .min_by_key(|p| stats.tally(p, family).1)
        .cloned()
}

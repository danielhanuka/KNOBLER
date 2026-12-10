//! Included-quota accounting and reset-aware proposal scheduling.
//!
//! This module never selects a different provider or changes billing mode. A quota miss is a
//! pause, not a reason to retry or fall back to a metered adapter.

use crate::critique::Critic;
use crate::manager::{Dispatch, Error, Manager, Proposal, Status};
use crate::plan::Plan;
use crate::sim::Planner;
use knobler_proto::{ProviderEvent, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaEvent {
    pub adapter: String,
    pub observed_at: u64,
    pub window: String,
    pub reset_at: u64,
    pub included_limit: u64,
    pub consumed: u64,
    /// Duration between resets, learned from an explicit event or receipt when available.
    pub period_secs: Option<u64>,
    pub exhausted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaReceipt {
    pub adapter: String,
    pub observed_at: u64,
    pub window: String,
    pub reset_at: u64,
    pub included_limit: u64,
    /// Actual included units consumed by the completed dispatch.
    pub consumed: u64,
    pub period_secs: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSnapshot {
    pub adapter: String,
    pub window: String,
    pub reset_at: u64,
    pub included_limit: u64,
    pub consumed: u64,
    pub period_secs: Option<u64>,
    pub exhausted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuotaForecast {
    pub adapter: String,
    pub window: Option<String>,
    pub reset_at: Option<u64>,
    pub available_units: Option<u64>,
    pub projected_units: u64,
    pub immediate_steps: Vec<String>,
    pub deferred_steps: Vec<String>,
    /// Step and reset epoch assigned by forecasted window capacity.
    pub deferred_schedule: Vec<(String, u64)>,
    pub estimated_batches: usize,
    /// Mean absolute error divided by actual usage, as a percentage (not capped: a large miss exceeds 100).
    pub benchmark_error_percent: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForecastBenchmark {
    pub samples: u64,
    pub absolute_error_units: u64,
    pub actual_units: u64,
}

impl ForecastBenchmark {
    pub fn error_percent(&self) -> Option<u64> {
        (self.samples > 0 && self.actual_units > 0)
            .then(|| self.absolute_error_units.saturating_mul(100) / self.actual_units)
    }

    pub fn record(&mut self, forecast_units: u64, actual_units: u64) {
        self.samples = self.samples.saturating_add(1);
        self.absolute_error_units = self
            .absolute_error_units
            .saturating_add(forecast_units.abs_diff(actual_units));
        self.actual_units = self.actual_units.saturating_add(actual_units);
    }
}

#[derive(Clone, Debug, Default)]
pub struct QuotaLedger {
    windows: Vec<WindowSnapshot>,
    benchmarks: Vec<(String, ForecastBenchmark)>,
}

impl QuotaLedger {
    pub fn snapshot(&self, adapter: &str) -> Option<&WindowSnapshot> {
        self.windows.iter().find(|w| w.adapter == adapter)
    }

    pub fn observe(&mut self, event: QuotaEvent) {
        let next = WindowSnapshot {
            adapter: event.adapter,
            window: event.window,
            reset_at: event.reset_at,
            included_limit: event.included_limit,
            consumed: event.consumed.min(event.included_limit),
            period_secs: event.period_secs.filter(|p| *p > 0),
            exhausted: event.exhausted,
        };
        self.upsert(next);
    }

    /// Ingests the contract's typed event. Optional capacity fields are read from its typed
    /// payload; an event without a known limit still teaches its window and reset time.
    pub fn observe_provider_event(
        &mut self,
        adapter: &str,
        observed_at: u64,
        event: &ProviderEvent,
        known_limit: Option<u64>,
        period_secs: Option<u64>,
    ) -> bool {
        let Some(status) = event.quota.as_ref() else {
            return false;
        };
        let Some(window) = status.window.clone() else {
            return false;
        };
        let Some(reset_at) = status.reset_at.as_deref().and_then(parse_utc_epoch) else {
            return false;
        };
        let limit = payload_u64(event, "included_limit")
            .or(known_limit)
            .unwrap_or(0);
        let consumed = payload_u64(event, "consumed").unwrap_or(if status.exhausted {
            limit
        } else {
            self.snapshot(adapter)
                .filter(|s| s.window == window)
                .map_or(0, |s| s.consumed)
        });
        self.observe(QuotaEvent {
            adapter: adapter.to_owned(),
            observed_at,
            window,
            reset_at,
            included_limit: limit,
            consumed,
            period_secs: payload_u64(event, "period_secs").or(period_secs),
            exhausted: status.exhausted,
        });
        true
    }

    pub fn observe_receipt(&mut self, receipt: QuotaReceipt) {
        let current = self.snapshot(&receipt.adapter);
        let consumed = current
            .filter(|w| w.window == receipt.window && w.reset_at == receipt.reset_at)
            .map_or(receipt.consumed, |w| {
                w.consumed.saturating_add(receipt.consumed)
            });
        self.observe(QuotaEvent {
            adapter: receipt.adapter,
            observed_at: receipt.observed_at,
            window: receipt.window,
            reset_at: receipt.reset_at,
            included_limit: receipt.included_limit,
            consumed,
            period_secs: receipt.period_secs,
            exhausted: consumed >= receipt.included_limit,
        });
    }

    /// Marks the adapter's current window as spent after a quota miss that carried no event.
    pub fn mark_exhausted(&mut self, adapter: &str) -> bool {
        match self.windows.iter_mut().find(|w| w.adapter == adapter) {
            Some(w) => {
                w.exhausted = true;
                w.consumed = w.included_limit;
                true
            }
            None => false,
        }
    }

    pub fn record_benchmark(&mut self, adapter: &str, forecast_units: u64, actual_units: u64) {
        let benchmark = self
            .benchmarks
            .iter_mut()
            .find(|(id, _)| id == adapter)
            .map(|(_, b)| b);
        match benchmark {
            Some(b) => b.record(forecast_units, actual_units),
            None => {
                let mut b = ForecastBenchmark::default();
                b.record(forecast_units, actual_units);
                self.benchmarks.push((adapter.to_owned(), b));
            }
        }
    }

    pub fn benchmark(&self, adapter: &str) -> Option<&ForecastBenchmark> {
        self.benchmarks
            .iter()
            .find(|(id, _)| id == adapter)
            .map(|(_, b)| b)
    }

    /// Forecast assumes one included-quota unit per plan step. A recorded benchmark only
    /// reports how far that assumption was off; it does not change the projection.
    /// With no known quota capacity, all steps remain proposed as immediate and the capacity
    /// is explicitly unknown; this never means that metered spending is allowed.
    pub fn forecast(&self, adapter: &str, plan: &Plan) -> QuotaForecast {
        let ordered = plan.topo_order().unwrap_or_default();
        let snapshot = self.snapshot(adapter);
        let available = snapshot.map(|w| {
            if w.exhausted {
                0
            } else {
                w.included_limit.saturating_sub(w.consumed)
            }
        });
        let mut immediate = Vec::new();
        let mut deferred = Vec::new();
        let mut remaining = available.unwrap_or(u64::MAX);
        let mut deferred_ids: Vec<&str> = Vec::new();
        for step in &ordered {
            let dependency_deferred = step
                .depends_on
                .iter()
                .any(|dependency| deferred_ids.contains(&dependency.as_str()));
            if dependency_deferred || remaining == 0 {
                deferred.push(step.id.clone());
                deferred_ids.push(&step.id);
            } else {
                immediate.push(step.id.clone());
                remaining = remaining.saturating_sub(1);
            }
        }
        let capacity = snapshot.map(|w| w.included_limit.max(1)).unwrap_or(1);
        let period_secs = snapshot.and_then(|w| w.period_secs);
        let reset_at = snapshot.map(|w| w.reset_at);
        let deferred_schedule: Vec<(String, u64)> = deferred
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let windows_after_reset = index as u64 / capacity;
                let at = reset_at.map_or(0, |reset| {
                    reset.saturating_add(
                        period_secs.unwrap_or(0).saturating_mul(windows_after_reset),
                    )
                });
                (step.clone(), at)
            })
            .collect();
        let deferred_batches = (deferred.len() as u64).div_ceil(capacity) as usize;
        let estimated_batches = if deferred.is_empty() {
            1
        } else if immediate.is_empty() {
            deferred_batches
        } else {
            1 + deferred_batches
        };
        QuotaForecast {
            adapter: adapter.to_owned(),
            window: snapshot.map(|w| w.window.clone()),
            reset_at: snapshot.map(|w| w.reset_at),
            available_units: available,
            projected_units: plan.steps.len() as u64,
            immediate_steps: immediate,
            deferred_steps: deferred,
            deferred_schedule,
            estimated_batches,
            benchmark_error_percent: self
                .benchmark(adapter)
                .and_then(ForecastBenchmark::error_percent),
        }
    }

    fn upsert(&mut self, next: WindowSnapshot) {
        if let Some(old) = self.windows.iter_mut().find(|w| w.adapter == next.adapter) {
            *old = next;
        } else {
            self.windows.push(next);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SchedulePolicy {
    /// UTC start/end hours, e.g. (22, 7) means quiet from 22:00 through 06:59. Hours are
    /// evaluated in UTC, not the owner's local time.
    pub quiet_hours: Option<(u8, u8)>,
    /// When enabled, queued work may run during quiet hours (it overrides them) and asks the
    /// host to stay awake.
    pub keep_awake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Waiting for a window with capacity.
    Queued,
    /// Handed out for execution and not yet completed.
    Released,
    Done,
    /// Its plan revision is no longer the approved one; never run.
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedStep {
    pub plan_revision: u32,
    pub step: String,
    pub adapter: String,
    pub resume_at: u64,
    pub state: StepState,
    pub keep_awake: bool,
}

#[derive(Clone, Debug, Default)]
pub struct QuotaScheduler {
    /// One record per (plan revision, step) ever handed out or queued; never deleted, so a
    /// step cannot be handed out twice.
    queue: Vec<QueuedStep>,
    /// Per adapter: start of the window being spent and units released in it.
    spent: Vec<(String, u64, u64)>,
}

impl QuotaScheduler {
    pub fn queue(&self) -> &[QueuedStep] {
        &self.queue
    }

    pub fn queued_count(&self) -> usize {
        self.count(StepState::Queued)
    }

    fn count(&self, state: StepState) -> usize {
        self.queue.iter().filter(|q| q.state == state).count()
    }

    fn find(&self, revision: u32, step: &str) -> Option<usize> {
        self.queue
            .iter()
            .position(|q| q.plan_revision == revision && q.step == step)
    }

    /// Registers a dispatched plan. Returns the immediate steps not handed out before, so a
    /// repeated dispatch of the same revision yields nothing twice. Deferred steps are queued
    /// once per (revision, step).
    pub fn register(
        &mut self,
        plan: &Plan,
        forecast: &QuotaForecast,
        policy: SchedulePolicy,
    ) -> Vec<String> {
        let mut fresh = Vec::new();
        for step in &forecast.immediate_steps {
            if self.find(plan.revision, step).is_none() {
                self.queue.push(QueuedStep {
                    plan_revision: plan.revision,
                    step: step.clone(),
                    adapter: forecast.adapter.clone(),
                    resume_at: 0,
                    state: StepState::Released,
                    keep_awake: policy.keep_awake,
                });
                fresh.push(step.clone());
            }
        }
        for (step, resume_at) in &forecast.deferred_schedule {
            if self.find(plan.revision, step).is_none() {
                self.queue.push(QueuedStep {
                    plan_revision: plan.revision,
                    step: step.clone(),
                    adapter: forecast.adapter.clone(),
                    resume_at: *resume_at,
                    state: StepState::Queued,
                    keep_awake: policy.keep_awake,
                });
            }
        }
        fresh
    }

    /// Releases due work, never more than the window can hold. `live` says whether a plan
    /// revision is still the approved one; queued steps of any other revision are cancelled.
    /// A window that the ledger says is exhausted (reset still ahead) holds everything.
    pub fn take_ready(
        &mut self,
        now: u64,
        policy: SchedulePolicy,
        ledger: &QuotaLedger,
        live: &dyn Fn(u32) -> bool,
    ) -> Vec<(u32, String)> {
        for item in &mut self.queue {
            if item.state == StepState::Queued && !live(item.plan_revision) {
                item.state = StepState::Cancelled;
            }
        }
        let mut ready = Vec::new();
        let mut budgets: Vec<(String, u64, bool)> = Vec::new();
        for index in 0..self.queue.len() {
            if self.queue[index].state != StepState::Queued || self.queue[index].resume_at > now {
                continue;
            }
            let adapter = self.queue[index].adapter.clone();
            let slot = match budgets.iter().position(|(a, _, _)| *a == adapter) {
                Some(slot) => slot,
                None => {
                    let Some(window) = ledger.snapshot(&adapter) else {
                        continue;
                    };
                    let (budget, rolled) = self.window_budget(&adapter, window, now);
                    budgets.push((adapter.clone(), budget, rolled));
                    budgets.len() - 1
                }
            };
            if budgets[slot].1 == 0 {
                continue;
            }
            if !policy.keep_awake {
                if let Some((start, end)) = policy.quiet_hours {
                    if let Some(until) = quiet_end(now, start, end) {
                        self.queue[index].resume_at = until;
                        continue;
                    }
                }
            }
            budgets[slot].1 -= 1;
            if budgets[slot].2 {
                if let Some(entry) = self.spent.iter_mut().find(|(a, _, _)| *a == adapter) {
                    entry.2 += 1;
                }
            }
            let item = &mut self.queue[index];
            item.state = StepState::Released;
            ready.push((item.plan_revision, item.step.clone()));
        }
        ready
    }

    /// Units that may be released now, and whether the window was inferred from a reset that
    /// has already passed (as opposed to read from a live ledger window).
    fn window_budget(&mut self, adapter: &str, window: &WindowSnapshot, now: u64) -> (u64, bool) {
        if window.reset_at > now {
            if window.exhausted {
                return (0, false);
            }
            let inflight = self.count(StepState::Released) as u64;
            let left = window.included_limit.saturating_sub(window.consumed);
            return (left.saturating_sub(inflight), false);
        }
        // The learned reset has passed: a fresh window of the full limit is open. With an
        // unknown period only the learned reset's window is known; the next one needs a new
        // learned reset.
        let start = match window.period_secs {
            Some(period) => window.reset_at + (now - window.reset_at) / period * period,
            None => window.reset_at,
        };
        let capacity = window.included_limit.max(1);
        match self.spent.iter_mut().find(|(a, _, _)| a == adapter) {
            Some(entry) if entry.1 == start => (capacity.saturating_sub(entry.2), true),
            Some(entry) => {
                entry.1 = start;
                entry.2 = 0;
                (capacity, true)
            }
            None => {
                self.spent.push((adapter.to_owned(), start, 0));
                (capacity, true)
            }
        }
    }

    pub fn mark_complete(&mut self, plan_revision: u32, step: &str) {
        if let Some(index) = self.find(plan_revision, step) {
            self.queue[index].state = StepState::Done;
        }
    }

    /// A released step hit its included quota: it goes back to the queue for the next reset.
    /// Nothing is retried now and no other provider is tried. Returns the step's adapter.
    pub fn requeue_after_miss(
        &mut self,
        plan_revision: u32,
        step: &str,
        resume_at: u64,
    ) -> Option<String> {
        let index = self.find(plan_revision, step)?;
        let item = &mut self.queue[index];
        if item.state == StepState::Done || item.state == StepState::Cancelled {
            return None;
        }
        item.state = StepState::Queued;
        item.resume_at = resume_at;
        Some(item.adapter.clone())
    }

    pub fn adapter_of(&self, plan_revision: u32, step: &str) -> Option<&str> {
        self.find(plan_revision, step)
            .map(|i| self.queue[i].adapter.as_str())
    }
}

/// Quota-aware facade over the Manager state machine. Every proposal returned by this facade
/// carries a consumption forecast; approval is still delegated to Manager and only its approved
/// dispatch can populate the reset queue.
pub struct QuotaManager<P: Planner, C: Critic> {
    manager: Manager<P, C>,
    ledger: QuotaLedger,
    scheduler: QuotaScheduler,
    policy: SchedulePolicy,
    forecasts: Vec<(u32, QuotaForecast)>,
}

#[derive(Clone, Debug)]
pub struct QuotaProposal {
    pub proposal: Proposal,
    pub forecast: QuotaForecast,
}

impl<P: Planner, C: Critic> QuotaManager<P, C> {
    pub fn new(manager: Manager<P, C>) -> Self {
        Self {
            manager,
            ledger: QuotaLedger::default(),
            scheduler: QuotaScheduler::default(),
            policy: SchedulePolicy::default(),
            forecasts: Vec::new(),
        }
    }

    pub fn ledger(&self) -> &QuotaLedger {
        &self.ledger
    }

    pub fn ledger_mut(&mut self) -> &mut QuotaLedger {
        &mut self.ledger
    }

    pub fn scheduler(&self) -> &QuotaScheduler {
        &self.scheduler
    }

    pub fn set_schedule_policy(&mut self, policy: SchedulePolicy) {
        self.policy = policy;
    }

    pub fn observe_event(
        &mut self,
        adapter: &str,
        observed_at: u64,
        event: &ProviderEvent,
        known_limit: Option<u64>,
        period_secs: Option<u64>,
    ) -> bool {
        self.ledger
            .observe_provider_event(adapter, observed_at, event, known_limit, period_secs)
    }

    pub fn observe_receipt(&mut self, receipt: QuotaReceipt) {
        self.ledger.observe_receipt(receipt);
    }

    pub fn record_window(&mut self, event: QuotaEvent) {
        self.ledger.observe(event);
    }

    pub fn record_benchmark(&mut self, adapter: &str, forecast: u64, actual: u64) {
        self.ledger.record_benchmark(adapter, forecast, actual);
    }

    pub fn propose(&mut self, goal: &str) -> Result<QuotaProposal, Error> {
        let proposal = self.manager.propose(goal)?.clone();
        let adapter = adapter_from_executor(&proposal.plan.executor);
        let forecast = self.ledger.forecast(adapter, &proposal.plan);
        self.forecasts
            .push((proposal.plan.revision, forecast.clone()));
        Ok(QuotaProposal { proposal, forecast })
    }

    pub fn present(&mut self) -> Result<String, Error> {
        let text = self.manager.present()?;
        let proposal = self.manager.current().ok_or(Error::NothingProposed)?;
        let forecast = self
            .forecasts
            .iter()
            .find(|(revision, _)| *revision == proposal.plan.revision)
            .map(|(_, forecast)| forecast)
            .ok_or(Error::NothingProposed)?;
        Ok(format!("{text}{}", forecast.hebrew_summary()))
    }

    pub fn approve(&mut self, revision: u32, digest: &str) -> Result<(), Error> {
        self.manager.approve(revision, digest)
    }

    /// Returns only the proposal's immediately affordable steps. Deferred steps remain queued
    /// until reset; the caller's periodic scheduler invokes `resume_after_reset` automatically.
    pub fn dispatch(&mut self) -> Result<Dispatch, Error> {
        let current = self.manager.current().ok_or(Error::NothingProposed)?;
        let plan = current.plan.clone();
        let forecast = self
            .forecasts
            .iter()
            .find(|(revision, _)| *revision == plan.revision)
            .map(|(_, forecast)| forecast.clone())
            .ok_or(Error::NothingProposed)?;
        let mut dispatch = self.manager.dispatch()?;
        dispatch.steps = self.scheduler.register(&plan, &forecast, self.policy);
        Ok(dispatch)
    }

    /// The daemon's periodic tick. Releases queued steps whose window has reset, capped by the
    /// window's capacity, only for plan revisions that are still approved.
    pub fn resume_after_reset(&mut self, now: u64) -> Vec<(u32, String)> {
        let history = self.manager.history();
        let live = |revision: u32| {
            history
                .iter()
                .any(|p| p.plan.revision == revision && p.status == Status::Approved)
        };
        self.scheduler
            .take_ready(now, self.policy, &self.ledger, &live)
    }

    /// A released or dispatched step was refused for quota. It waits for the learned reset;
    /// there is no retry now and no fallback provider. `event` is the typed provider event,
    /// when there is one.
    pub fn report_quota_miss(
        &mut self,
        revision: u32,
        step: &str,
        now: u64,
        event: Option<&ProviderEvent>,
    ) -> bool {
        let Some(adapter) = self.scheduler.adapter_of(revision, step).map(str::to_owned) else {
            return false;
        };
        let (limit, period) = self
            .ledger
            .snapshot(&adapter)
            .map_or((None, None), |w| (Some(w.included_limit), w.period_secs));
        let learned = event.is_some_and(|e| {
            self.ledger
                .observe_provider_event(&adapter, now, e, limit, period)
        });
        if !learned {
            self.ledger.mark_exhausted(&adapter);
        }
        let resume_at = self
            .ledger
            .snapshot(&adapter)
            .map_or(now + 1, |w| w.reset_at.max(now + 1));
        self.scheduler
            .requeue_after_miss(revision, step, resume_at)
            .is_some()
    }

    pub fn mark_complete(&mut self, revision: u32, step: &str) {
        self.scheduler.mark_complete(revision, step);
    }

    pub fn manager(&self) -> &Manager<P, C> {
        &self.manager
    }
}

impl QuotaForecast {
    pub fn hebrew_summary(&self) -> String {
        format!(
            "תחזית מכסה ({}) : {} יחידות; זמינות: {}; מיידי: {}; לתור אחרי איפוס: {}; דיוק אמת מידה: {}\n",
            self.adapter,
            self.projected_units,
            self.available_units
                .map_or_else(|| "לא ידועה".into(), |n| n.to_string()),
            if self.immediate_steps.is_empty() {
                "-".into()
            } else {
                self.immediate_steps.join(", ")
            },
            if self.deferred_steps.is_empty() {
                "-".into()
            } else {
                self.deferred_steps.join(", ")
            },
            self.benchmark_error_percent
                .map_or_else(|| "לא נמדד".into(), |n| format!("שגיאה {n}%"))
        )
    }
}

fn adapter_from_executor(executor: &str) -> &str {
    executor
        .split_once(':')
        .map_or(executor, |(adapter, _)| adapter)
}

fn payload_u64(event: &ProviderEvent, key: &str) -> Option<u64> {
    match event.payload.as_ref()?.get(key)? {
        Value::Number(number) => number.parse().ok(),
        _ => None,
    }
}

fn quiet_end(now: u64, start: u8, end: u8) -> Option<u64> {
    if start > 23 || end > 23 || start == end {
        return None;
    }
    let hour = ((now / 3600) % 24) as u8;
    let quiet = if start < end {
        hour >= start && hour < end
    } else {
        hour >= start || hour < end
    };
    if !quiet {
        return None;
    }
    let mut until = now - (now % 3600) + 3600;
    while ((until / 3600) % 24) as u8 != end {
        until += 3600;
    }
    Some(until)
}

/// Parses the provider contract's UTC reset timestamp (`YYYY-MM-DDTHH:MM:SSZ` or with a
/// numeric offset) without adding a date/time dependency to the manager.
pub fn parse_utc_epoch(value: &str) -> Option<u64> {
    let bytes = value.as_bytes();
    if bytes.len() < 20 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let year = digits(bytes, 0, 4)? as i64;
    let month = digits(bytes, 5, 2)? as i64;
    let day = digits(bytes, 8, 2)? as i64;
    let hour = digits(bytes, 11, 2)? as i64;
    let minute = digits(bytes, 14, 2)? as i64;
    let second = digits(bytes, 17, 2)? as i64;
    if bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut tz = 19;
    if bytes.get(19) == Some(&b'.') {
        tz = 20;
        while bytes.get(tz).is_some_and(u8::is_ascii_digit) {
            tz += 1;
        }
        if tz == 20 {
            return None;
        }
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day > month_days[(month - 1) as usize] {
        return None;
    }
    let mut offset = 0i64;
    match bytes.get(tz)? {
        b'Z' if bytes.len() == tz + 1 => {}
        sign @ (b'+' | b'-') if bytes.len() == tz + 6 && bytes.get(tz + 3) == Some(&b':') => {
            let h = digits(bytes, tz + 1, 2)? as i64;
            let m = digits(bytes, tz + 4, 2)? as i64;
            if h > 23 || m > 59 {
                return None;
            }
            offset = (h * 3600 + m * 60) * if *sign == b'+' { 1 } else { -1 };
        }
        _ => return None,
    }
    let days = days_from_civil(year, month, day)?;
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(hour * 3600 + minute * 60 + second)?
        .checked_sub(offset)?;
    u64::try_from(seconds).ok()
}

fn digits(bytes: &[u8], start: usize, len: usize) -> Option<u32> {
    let mut n = 0;
    for byte in bytes.get(start..start + len)? {
        if !byte.is_ascii_digit() {
            return None;
        }
        n = n * 10 + u32::from(*byte - b'0');
    }
    Some(n)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_parser_handles_utc_and_offsets() {
        assert_eq!(
            parse_utc_epoch("2026-12-07T00:00:00Z"),
            parse_utc_epoch("2026-12-07T02:00:00+02:00")
        );
        assert_eq!(parse_utc_epoch("not a timestamp"), None);
    }

    #[test]
    fn quiet_hours_are_overnight_and_end_at_configured_boundary() {
        let policy = SchedulePolicy {
            quiet_hours: Some((22, 7)),
            keep_awake: false,
        };
        assert_eq!(quiet_end(23 * 3600, 22, 7), Some(31 * 3600));
        assert_eq!(quiet_end(8 * 3600, 22, 7), None);
        assert!(policy.quiet_hours.is_some());
    }
}

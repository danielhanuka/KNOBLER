//! Seeded fault-injection simulator. One `u64` seed fixes every choice: plans, clock jumps,
//! worker deaths, stale and forged reports, duplicate and reordered messages, STOP/resume,
//! approvals, barriers, runaway loops and crash-replay. The same seed always yields the
//! same trace, so any failing seed is a complete reproduction.
//!
//! Replay one seed: `KNOBLER_SIM_SEED=<n> cargo test -p knobler-engine --test sim replay_seed -- --nocapture`.

use crate::{Command, Cron, Decision, Effect, Gate, Halt, Id, Input, Lease, Limits, Plan, Scope,
    State, Status, Step, Timeout};
use std::collections::{BTreeMap, BTreeSet};

/// SplitMix64: the only randomness source; seeded, portable, dependency-free.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len() as u64) as usize])
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Fault-injection actions before the drain phase.
    pub actions: usize,
    /// Checker override for the parallelism bound. Used only to prove that a failing seed
    /// replays identically; `None` checks the engine's real limit.
    pub assert_parallel: Option<usize>,
}

impl Default for Config {
    fn default() -> Self {
        Self { actions: 250, assert_parallel: None }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub inputs: usize,
    pub starts: usize,
    pub completions: usize,
    pub crashes: usize,
    pub stops: usize,
    pub approval_timeouts: usize,
    pub approval_timeouts_approved: usize,
    pub loop_halts: usize,
    pub fenced_reports: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub seed: u64,
    pub trace: Vec<String>,
    /// First invariant violation, with the trace index where it happened.
    pub violation: Option<String>,
    pub stats: Stats,
}

impl Outcome {
    /// FNV-1a over the whole trace.
    pub fn digest(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for line in &self.trace {
            for b in line.bytes().chain(std::iter::once(b'\n')) {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        h
    }
}

const WORKERS: Id = 6;

struct Sim {
    rng: Rng,
    config: Config,
    state: State,
    log: Vec<Input>,
    trace: Vec<String>,
    stats: Stats,
    plans: BTreeMap<Id, Plan>,
    /// Leases the executor believes are live (from Start, until Cancel or report).
    live: BTreeMap<Id, Lease>,
    /// Cancelled attempts the executor has not yet confirmed quiesced.
    cancelling: BTreeSet<(Id, u64)>,
    cancel_leases: BTreeMap<(Id, u64), Lease>,
    /// Every lease ever fenced or finished, replayed later as stale reports.
    stale: Vec<Lease>,
    runaway: BTreeSet<(Id, Id)>,
    loops_sent: BTreeMap<Id, u32>,
    completions: BTreeMap<(Id, Id), u32>,
    last_attempt: u64,
    now: u64,
}

pub fn run(seed: u64, config: &Config) -> Outcome {
    let mut rng = Rng::new(seed);
    let limits = Limits {
        parallel: 1 + rng.below(4) as usize,
        projects: 4,
        steps_per_project: 10,
        lease_seconds: 30 + rng.below(60),
    };
    let mut sim = Sim {
        rng,
        config: config.clone(),
        state: State::new(limits).expect("valid limits"),
        log: Vec::new(),
        trace: vec![format!("seed {seed} {limits:?}")],
        stats: Stats::default(),
        plans: BTreeMap::new(),
        live: BTreeMap::new(),
        cancelling: BTreeSet::new(),
        cancel_leases: BTreeMap::new(),
        stale: Vec::new(),
        runaway: BTreeSet::new(),
        loops_sent: BTreeMap::new(),
        completions: BTreeMap::new(),
        last_attempt: 0,
        now: 1_700_000_000 + seed % 86_400,
    };
    let violation = sim.go().err();
    Outcome { seed, trace: sim.trace, violation, stats: sim.stats }
}

impl Sim {
    fn go(&mut self) -> Result<(), String> {
        let projects = 1 + self.rng.below(3);
        for project in 1..=projects {
            self.add(project)?;
        }
        for _ in 0..self.config.actions {
            self.act()?;
        }
        self.drain()
    }

    fn plan(&mut self) -> Plan {
        let n = 1 + self.rng.below(8);
        let steps = (1..=n)
            .map(|id| {
                let depends_on = (1..id).filter(|_| self.rng.chance(30)).collect();
                let gate = match self.rng.below(100) {
                    0..=59 => Gate::Ready,
                    60..=69 => Gate::Timer(self.now + self.rng.below(600)),
                    70..=77 => Gate::Cron(Cron {
                        minute: self.rng.chance(70).then(|| self.rng.below(60) as u8),
                        hour: None,
                    }),
                    78..=87 => Gate::Barrier(1 + self.rng.below(2)),
                    _ => Gate::Approval {
                        wait: 30 + self.rng.below(900),
                        timeout: if self.rng.chance(50) { Timeout::Reject } else { Timeout::Escalate },
                    },
                };
                Step { id, depends_on, gate }
            })
            .collect();
        Plan {
            steps,
            seconds: 5_000 + self.rng.below(40_000),
            turns: 5 + self.rng.below(40) as u32,
            loops: 2 + self.rng.below(15) as u32,
            failures: 2 + self.rng.below(4) as u32,
        }
    }

    fn add(&mut self, project: Id) -> Result<(), String> {
        let plan = self.plan();
        for step in &plan.steps {
            if self.rng.chance(8) {
                self.runaway.insert((project, step.id));
            }
        }
        self.plans.insert(project, plan.clone());
        self.send(Command::Add { project, plan })
    }

    fn act(&mut self) -> Result<(), String> {
        let live: Vec<Lease> = self.live.values().copied().collect();
        match self.rng.below(100) {
            0..=14 => {
                self.now += if self.rng.chance(5) { self.rng.below(3_000) } else { self.rng.below(40) };
                self.send(Command::Tick)
            }
            15..=34 => {
                let worker = self.rng.below(WORKERS);
                let entropy = self.rng.next_u64();
                self.send(Command::Dispatch { worker, entropy })
            }
            35..=59 => match self.rng.pick(&live) {
                Some(lease) => self.work(lease),
                None => self.send(Command::Tick),
            },
            60..=66 => match self.rng.pick(&self.stale.clone()) {
                // Delayed or duplicated report from a fenced attempt.
                Some(lease) => {
                    self.stats.fenced_reports += 1;
                    let command = match self.rng.below(4) {
                        0 => Command::Heartbeat(lease),
                        1 => Command::Turn(lease),
                        2 => Command::Loop(lease),
                        _ => Command::Complete { lease, success: true },
                    };
                    self.send(command)
                }
                None => self.send(Command::Tick),
            },
            67..=69 => match self.rng.pick(&live) {
                // Forged token: right worker and attempt, wrong entropy.
                Some(lease) => {
                    let forged = Lease { entropy: lease.entropy ^ (1 + self.rng.below(u64::MAX - 1)), ..lease };
                    self.stats.fenced_reports += 1;
                    self.send(Command::Complete { lease: forged, success: true })
                }
                None => self.send(Command::Tick),
            },
            70..=77 => self.quiesce_one(),
            78..=81 => {
                let project = 1 + self.rng.below(self.plans.len() as u64);
                let barrier = 1 + self.rng.below(2);
                self.send(Command::Signal { project, barrier })
            }
            82..=86 => self.answer_one(),
            87..=91 => {
                self.stats.stops += 1;
                let scope = self.scope();
                self.send(Command::Stop(scope))
            }
            92..=95 => {
                let scope = self.scope();
                self.send(Command::Resume(scope))
            }
            96..=97 => self.crash(),
            _ => {
                let next = self.plans.len() as u64 + 1;
                if next <= 4 && self.rng.chance(50) { self.add(next) } else { self.send(Command::Tick) }
            }
        }
    }

    fn scope(&mut self) -> Scope {
        if self.rng.chance(40) {
            Scope::Global
        } else {
            Scope::Project(1 + self.rng.below(self.plans.len() as u64))
        }
    }

    fn work(&mut self, lease: Lease) -> Result<(), String> {
        if self.runaway.contains(&(lease.project, lease.step)) {
            // A runaway attempt loops forever; only the loop budget can stop it.
            *self.loops_sent.entry(lease.project).or_default() += 1;
            return self.send(Command::Loop(lease));
        }
        match self.rng.below(10) {
            0..=1 => self.send(Command::Heartbeat(lease)),
            2..=3 => self.send(Command::Turn(lease)),
            4 => {
                *self.loops_sent.entry(lease.project).or_default() += 1;
                self.send(Command::Loop(lease))
            }
            5 => self.send(Command::Complete { lease, success: false }),
            _ => self.send(Command::Complete { lease, success: true }),
        }
    }

    fn quiesce_one(&mut self) -> Result<(), String> {
        let pending: Vec<(Id, u64)> = self.cancelling.iter().copied().collect();
        match self.rng.pick(&pending) {
            Some(key) => {
                let lease = self.cancel_leases[&key];
                self.send(Command::Quiesced(lease))
            }
            None => self.send(Command::Tick),
        }
    }

    fn waiting(&self) -> Vec<(Id, Id)> {
        self.state.projects().flat_map(|p| {
            self.state.steps(p).filter(|(_, s)| matches!(s, Status::WaitingApproval { .. }))
                .map(move |(s, _)| (p, s))
        }).collect()
    }

    fn answer_one(&mut self) -> Result<(), String> {
        let waiting = self.waiting();
        match self.rng.pick(&waiting) {
            Some((project, step)) => {
                let decision = match self.rng.below(10) {
                    0..=6 => Decision::Approve,
                    7..=8 => Decision::Reject,
                    _ => Decision::Escalate,
                };
                self.send(Command::Answer { project, step, decision })
            }
            None => self.send(Command::Tick),
        }
    }

    /// Process crash: rebuild from the input log alone, prove the rebuilt state is
    /// identical, then fence everything that may still be running.
    fn crash(&mut self) -> Result<(), String> {
        self.stats.crashes += 1;
        let mut rebuilt = State::new(self.state.limits()).expect("valid limits");
        for input in &self.log {
            rebuilt = rebuilt.transition(input.clone())
                .map_err(|e| format!("replay rejected a journaled input: {e:?}"))?.0;
        }
        if rebuilt != self.state {
            return Err("replayed state differs from live state".into());
        }
        self.trace.push(format!("{} crash: replayed {} inputs", self.trace.len(), self.log.len()));
        // The crashed daemon lost its handles: every attempt it had live must be fenced.
        let orphaned = self.live.len();
        self.send(Command::Recover)?;
        if !self.live.is_empty() {
            return Err(format!("recovery left {} of {orphaned} orphaned attempts unfenced", self.live.len()));
        }
        Ok(())
    }

    /// Lift all stops and let every honest worker finish; every project must end.
    fn drain(&mut self) -> Result<(), String> {
        self.send(Command::Resume(Scope::Global))?;
        for project in 1..=self.plans.len() as Id {
            self.send(Command::Resume(Scope::Project(project)))?;
        }
        for round in 0..400 {
            if self.state.projects().all(|p| self.state.is_finished(p)) {
                return Ok(());
            }
            while !self.cancelling.is_empty() {
                self.quiesce_one()?;
            }
            for (project, step) in self.waiting() {
                let decision = if round % 3 == 0 { Decision::Approve } else { Decision::Reject };
                if self.rng.chance(50) {
                    self.send(Command::Answer { project, step, decision })?;
                }
            }
            for project in 1..=self.plans.len() as Id {
                for barrier in 1..=2 {
                    self.send(Command::Signal { project, barrier })?;
                }
            }
            for worker in 0..WORKERS {
                let entropy = self.rng.next_u64();
                self.send(Command::Dispatch { worker, entropy })?;
            }
            let live: Vec<Lease> = self.live.values().copied().collect();
            for lease in live {
                if self.runaway.contains(&(lease.project, lease.step)) {
                    *self.loops_sent.entry(lease.project).or_default() += 1;
                    self.send(Command::Loop(lease))?;
                } else {
                    self.send(Command::Complete { lease, success: true })?;
                }
            }
            self.now += 1 + self.rng.below(120);
            self.send(Command::Tick)?;
        }
        Err("drain: a project neither finished nor halted".into())
    }

    fn send(&mut self, command: Command) -> Result<(), String> {
        let input = Input { now: self.now, command };
        let before = self.state.clone();
        let (next, effects) = before.clone().transition(input.clone())
            .map_err(|e| format!("{}: engine rejected {input:?}: {e:?}", self.trace.len()))?;
        self.trace.push(format!("{} {input:?} -> {effects:?}", self.trace.len()));
        self.log.push(input.clone());
        self.stats.inputs += 1;
        self.state = next;
        self.check(&before, &input, &effects)
            .map_err(|e| format!("{}: {e}", self.trace.len() - 1))
    }

    fn check(&mut self, before: &State, input: &Input, effects: &[Effect]) -> Result<(), String> {
        let answered = match input.command {
            Command::Answer { project, step, decision } => Some((project, step, decision)),
            _ => None,
        };
        for effect in effects {
            match *effect {
                Effect::Start { lease, .. } => {
                    self.stats.starts += 1;
                    if self.state.is_stopped(lease.project) {
                        return Err(format!("fresh lease while stopped: {lease:?}"));
                    }
                    if self.state.halt(lease.project).is_some() {
                        return Err(format!("fresh lease for halted project: {lease:?}"));
                    }
                    if lease.attempt <= self.last_attempt {
                        return Err(format!("attempt ID reused: {lease:?}"));
                    }
                    self.last_attempt = lease.attempt;
                    let deps = &self.plans[&lease.project].steps.iter()
                        .find(|s| s.id == lease.step).ok_or("unknown step leased")?.depends_on;
                    if deps.iter().any(|d| self.state.status(lease.project, *d) != Some(Status::Done)) {
                        return Err(format!("leased before dependencies were done: {lease:?}"));
                    }
                    if self.completions.contains_key(&(lease.project, lease.step)) {
                        return Err(format!("completed step re-leased: {lease:?}"));
                    }
                    if self.live.insert(lease.worker, lease).is_some()
                        || self.cancelling.iter().any(|&(w, _)| w == lease.worker)
                    {
                        return Err(format!("busy worker leased again: {lease:?}"));
                    }
                }
                Effect::Cancel(lease) => {
                    if self.live.get(&lease.worker) == Some(&lease) {
                        self.live.remove(&lease.worker);
                    }
                    self.cancelling.insert((lease.worker, lease.attempt));
                    self.cancel_leases.insert((lease.worker, lease.attempt), lease);
                    self.stale.push(lease);
                }
                Effect::Completed { project, step } => {
                    self.stats.completions += 1;
                    let Command::Complete { lease, success: true } = input.command else {
                        return Err("completion without a successful report".into());
                    };
                    if self.live.get(&lease.worker) != Some(&lease)
                        || (lease.project, lease.step) != (project, step)
                    {
                        return Err(format!("completion accepted from a fenced attempt: {lease:?}"));
                    }
                    let n = self.completions.entry((project, step)).or_default();
                    *n += 1;
                    if *n > 1 {
                        return Err(format!("step completed twice: {project}/{step}"));
                    }
                }
                Effect::ApprovalResolved { project, step, decision } => {
                    if answered != Some((project, step, decision)) {
                        self.stats.approval_timeouts += 1;
                        if decision == Decision::Approve {
                            self.stats.approval_timeouts_approved += 1;
                            return Err(format!("approval timeout approved {project}/{step}"));
                        }
                    }
                }
                Effect::Halted { project, reason } => {
                    if reason == Halt::Loops {
                        self.stats.loop_halts += 1;
                        let cap = self.plans[&project].loops;
                        if self.loops_sent.get(&project).copied().unwrap_or(0) <= cap {
                            return Err(format!("loop halt before cap {cap} on {project}"));
                        }
                    }
                }
                Effect::ApprovalRequested { .. } => {}
            }
        }
        // Reports from the live attempt leave the executor's view in sync.
        match input.command {
            Command::Complete { lease, .. } if self.live.get(&lease.worker) == Some(&lease)
                && !self.state.outstanding().any(|l| l == lease) => {
                self.live.remove(&lease.worker);
                self.stale.push(lease);
            }
            Command::Quiesced(lease) => {
                self.cancelling.remove(&(lease.worker, lease.attempt));
            }
            _ => {}
        }
        // Fenced, forged and stale reports must not change anything but the clock.
        let fenced = match input.command {
            Command::Heartbeat(l) | Command::Turn(l) | Command::Loop(l)
            | Command::Complete { lease: l, .. } => !before.outstanding().any(|o| o == l) || before.cancelling(l),
            _ => false,
        };
        if fenced && !effects.is_empty() {
            return Err(format!("fenced report produced effects: {effects:?}"));
        }
        // The executor's view must match the engine's exactly.
        let engine: BTreeSet<(Id, u64)> = self.state.outstanding().map(|l| (l.worker, l.attempt)).collect();
        let view: BTreeSet<(Id, u64)> = self.live.values().map(|l| (l.worker, l.attempt))
            .chain(self.cancelling.iter().copied()).collect();
        if engine != view {
            return Err(format!("outstanding {engine:?} != executor view {view:?}"));
        }
        let bound = self.config.assert_parallel.unwrap_or(self.state.limits().parallel);
        if engine.len() > bound {
            return Err(format!("{} attempts outstanding, bound {bound}", engine.len()));
        }
        // A step is Done exactly when one successful report from its live attempt was accepted.
        let done: BTreeSet<(Id, Id)> = self.state.completed().collect();
        let tallied: BTreeSet<(Id, Id)> = self.completions.keys().copied().collect();
        if done != tallied {
            return Err(format!("done steps {done:?} != accepted completions {tallied:?}"));
        }
        for project in self.state.projects() {
            let cap = self.plans[&project].loops;
            if self.loops_sent.get(&project).copied().unwrap_or(0) > cap
                && self.state.halt(project).is_none()
            {
                return Err(format!("runaway loop passed cap {cap} on {project} without a halt"));
            }
        }
        Ok(())
    }
}

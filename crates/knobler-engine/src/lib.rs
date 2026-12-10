//! Deterministic workflow engine: a pure state machine `(state, input) -> (state, effects)`.
//!
//! The clock (`Input::now`), randomness (`Command::Dispatch::entropy`) and all I/O are
//! injected: the engine never reads a clock, never draws random numbers and never touches
//! the file system or a process. `journal` persists every accepted input before its effects
//! are delivered; `outbox` persists each external intent before it is dispatched and pauses
//! an uncertain provider effect as `outcome_unknown`; `sim` drives the engine through seeded
//! fault-injection interleavings.
//! Times are Unix seconds. Workers return the full lease token with every report.

use std::collections::{BTreeMap, BTreeSet};

pub mod journal;
pub mod outbox;
pub mod rewind;
pub mod sim;

pub const NAME: &str = "knobler-engine";
pub type Id = u64;
pub type Time = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    pub now: Time,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Add { project: Id, plan: Plan },
    Tick,
    Dispatch { worker: Id, entropy: u64 },
    Heartbeat(Lease),
    Turn(Lease),
    Loop(Lease),
    Complete { lease: Lease, success: bool },
    /// The owner confirmed an observed external effect finished the step. `Complete`
    /// cannot land once the lease is fenced or gone; this records that completion.
    Accept { project: Id, step: Id },
    Quiesced(Lease),
    Signal { project: Id, barrier: Id },
    Answer { project: Id, step: Id, decision: Decision },
    Stop(Scope),
    Resume(Scope),
    /// Fence every outstanding attempt before using a replayed engine.
    Recover,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Project(Id),
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Reject,
    Escalate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timeout {
    Reject,
    Escalate,
}

/// UTC cron subset: optional minute and hour, with absent fields matching all values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cron {
    pub minute: Option<u8>,
    pub hour: Option<u8>,
}

impl Cron {
    fn next(self, after: Time) -> Option<Time> {
        if self.minute.is_some_and(|m| m >= 60) || self.hour.is_some_and(|h| h >= 24) {
            return None;
        }
        let first = after / 60 + 1;
        (first..first + 1440)
            .find(|slot| {
                self.minute.is_none_or(|m| slot % 60 == u64::from(m))
                    && self.hour.is_none_or(|h| slot / 60 % 24 == u64::from(h))
            })?
            .checked_mul(60)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gate {
    Ready,
    Timer(Time),
    Cron(Cron),
    Barrier(Id),
    Approval { wait: Time, timeout: Timeout },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub id: Id,
    pub depends_on: Vec<Id>,
    pub gate: Gate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Absolute elapsed budget from acceptance, including pauses and waits.
    pub seconds: Time,
    pub turns: u32,
    pub loops: u32,
    /// Consecutive failed attempts before the breaker opens.
    pub failures: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lease {
    pub project: Id,
    pub step: Id,
    pub worker: Id,
    pub attempt: u64,
    pub entropy: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Start { lease: Lease, expires: Time },
    Cancel(Lease),
    ApprovalRequested { project: Id, step: Id, deadline: Time },
    ApprovalResolved { project: Id, step: Id, decision: Decision },
    Completed { project: Id, step: Id },
    Halted { project: Id, reason: Halt },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    Time,
    Turns,
    Loops,
    Circuit,
    ApprovalRejected,
    ApprovalEscalated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    WaitingApproval { deadline: Time },
    Ready,
    Running,
    Cancelling,
    Done,
    Rejected,
    Escalated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    dependencies: Vec<Id>,
    gate: Gate,
    status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Project {
    nodes: BTreeMap<Id, Node>,
    barriers: BTreeSet<Id>,
    deadline: Time,
    turns: u32,
    loops: u32,
    failure_limit: u32,
    failures: u32,
    stopped: bool,
    halt: Option<Halt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Active {
    lease: Lease,
    expires: Time,
    cancelling: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub parallel: usize,
    pub projects: usize,
    pub steps_per_project: usize,
    pub lease_seconds: Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    limits: Limits,
    now: Time,
    next_attempt: u64,
    last_project: Option<Id>,
    stopped: bool,
    projects: BTreeMap<Id, Project>,
    active: BTreeMap<Id, Active>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidLimits,
    ClockRegression,
    InvalidPlan,
    ProjectLimit,
    DuplicateProject,
    UnknownProject,
    AttemptExhausted,
}

impl State {
    pub fn new(limits: Limits) -> Result<Self, Error> {
        if limits.parallel == 0 || limits.projects == 0
            || limits.steps_per_project == 0 || limits.lease_seconds == 0
        {
            return Err(Error::InvalidLimits);
        }
        Ok(Self {
            limits,
            now: 0,
            next_attempt: 1,
            last_project: None,
            stopped: false,
            projects: BTreeMap::new(),
            active: BTreeMap::new(),
        })
    }

    pub fn status(&self, project: Id, step: Id) -> Option<Status> {
        Some(self.projects.get(&project)?.nodes.get(&step)?.status)
    }

    pub fn halt(&self, project: Id) -> Option<Halt> {
        self.projects.get(&project)?.halt
    }

    pub fn is_stopped(&self, project: Id) -> bool {
        self.stopped || self.projects.get(&project).is_some_and(|p| p.stopped)
    }

    /// Includes cancelling attempts that may still be running on an executor.
    pub fn outstanding(&self) -> impl Iterator<Item = Lease> + '_ {
        self.active.values().map(|active| active.lease)
    }

    /// On error the candidate state is discarded.
    pub fn transition(mut self, input: Input) -> Result<(Self, Vec<Effect>), Error> {
        if input.now < self.now {
            return Err(Error::ClockRegression);
        }
        self.now = input.now;
        let mut effects = Vec::new();
        self.advance_time(&mut effects);
        match input.command {
            Command::Add { project, plan } => self.add(project, plan)?,
            Command::Tick => {}
            Command::Dispatch { worker, entropy } => {
                self.release_gates(&mut effects);
                self.dispatch(worker, entropy, &mut effects)?;
            }
            Command::Heartbeat(lease) => {
                let expires = self.now.saturating_add(self.limits.lease_seconds);
                if let Some(active) = self.current(lease) {
                    active.expires = expires;
                }
            }
            Command::Turn(lease) => self.spend(lease, Halt::Turns, &mut effects),
            Command::Loop(lease) => self.spend(lease, Halt::Loops, &mut effects),
            Command::Complete { lease, success } => self.complete(lease, success, &mut effects),
            Command::Accept { project, step } => self.accept(project, step, &mut effects),
            Command::Quiesced(lease) => {
                if self.active.get(&lease.worker).is_some_and(|a| a.cancelling && a.lease == lease) {
                    self.active.remove(&lease.worker);
                    self.node_mut(lease).status = Status::Ready;
                }
            }
            Command::Signal { project, barrier } => {
                let p = self.projects.get_mut(&project).ok_or(Error::UnknownProject)?;
                if p.nodes.values().any(|node| node.gate == Gate::Barrier(barrier)) {
                    p.barriers.insert(barrier);
                }
            }
            Command::Answer { project, step, decision } => {
                if matches!(self.status(project, step), Some(Status::WaitingApproval { .. })) {
                    self.resolve(project, step, decision, &mut effects);
                }
            }
            Command::Stop(scope) => {
                self.set_stop(scope, true)?;
                self.cancel(scope, true, &mut effects);
            }
            Command::Resume(scope) => self.set_stop(scope, false)?,
            Command::Recover => self.cancel(Scope::Global, true, &mut effects),
        }
        self.release_gates(&mut effects);
        Ok((self, effects))
    }

    fn add(&mut self, project: Id, plan: Plan) -> Result<(), Error> {
        if self.projects.contains_key(&project) {
            return Err(Error::DuplicateProject);
        }
        if self.projects.len() >= self.limits.projects {
            return Err(Error::ProjectLimit);
        }
        let deadline = self.now.checked_add(plan.seconds).ok_or(Error::InvalidPlan)?;
        if plan.steps.is_empty() || plan.steps.len() > self.limits.steps_per_project
            || plan.seconds == 0 || plan.failures == 0
        {
            return Err(Error::InvalidPlan);
        }
        let mut nodes = BTreeMap::new();
        for step in plan.steps {
            let gate = match step.gate {
                Gate::Cron(cron) => Gate::Timer(cron.next(self.now).ok_or(Error::InvalidPlan)?),
                Gate::Approval { wait: 0, .. } => return Err(Error::InvalidPlan),
                gate => gate,
            };
            let unique: BTreeSet<_> = step.depends_on.iter().copied().collect();
            if unique.len() != step.depends_on.len()
                || unique.len() >= self.limits.steps_per_project
                || nodes.insert(step.id, Node {
                    dependencies: step.depends_on, gate, status: Status::Pending,
                }).is_some()
            {
                return Err(Error::InvalidPlan);
            }
        }
        let mut children = BTreeMap::<Id, Vec<Id>>::new();
        let mut counts = BTreeMap::new();
        let mut ready = Vec::new();
        for (&id, node) in &nodes {
            counts.insert(id, node.dependencies.len());
            if node.dependencies.is_empty() {
                ready.push(id);
            }
            for &parent in &node.dependencies {
                if !nodes.contains_key(&parent) {
                    return Err(Error::InvalidPlan);
                }
                children.entry(parent).or_default().push(id);
            }
        }
        let mut visited = 0;
        while let Some(id) = ready.pop() {
            visited += 1;
            for child in children.get(&id).into_iter().flatten() {
                let remaining = counts.get_mut(child).unwrap();
                *remaining -= 1;
                if *remaining == 0 {
                    ready.push(*child);
                }
            }
        }
        if visited != nodes.len() {
            return Err(Error::InvalidPlan);
        }
        self.projects.insert(project, Project {
            nodes, barriers: BTreeSet::new(), deadline, turns: plan.turns, loops: plan.loops,
            failure_limit: plan.failures, failures: 0, stopped: false, halt: None,
        });
        Ok(())
    }

    /// Fires every time-driven transition: budgets, approval timeouts and lease expiry.
    fn advance_time(&mut self, effects: &mut Vec<Effect>) {
        let now = self.now;
        let ids: Vec<Id> = self.projects.keys().copied().collect();
        for id in ids {
            let project = &self.projects[&id];
            if project.halt.is_some() {
                continue;
            }
            if now >= project.deadline {
                self.halt_project(id, Halt::Time, effects);
                continue;
            }
            let expired: Vec<(Id, Timeout)> = project
                .nodes
                .iter()
                .filter_map(|(&step, node)| match (node.status, &node.gate) {
                    (Status::WaitingApproval { deadline }, Gate::Approval { timeout, .. })
                        if now >= deadline => Some((step, *timeout)),
                    _ => None,
                })
                .collect();
            // A timeout never approves: it maps only to Reject or Escalate.
            if let Some(&(step, timeout)) = expired.first() {
                let decision = match timeout {
                    Timeout::Reject => Decision::Reject,
                    Timeout::Escalate => Decision::Escalate,
                };
                self.resolve(id, step, decision, effects);
            }
        }
        let expired: Vec<Lease> = self
            .active
            .values()
            .filter(|a| !a.cancelling && a.expires <= now)
            .map(|a| a.lease)
            .collect();
        for lease in expired {
            self.fence(lease, effects);
            self.count_failure(lease.project, effects);
        }
    }

    /// Moves pending steps whose dependencies are done through their gates.
    fn release_gates(&mut self, effects: &mut Vec<Effect>) {
        let now = self.now;
        for (&id, project) in &mut self.projects {
            if project.halt.is_some() {
                continue;
            }
            let done: BTreeSet<Id> = project
                .nodes
                .iter()
                .filter(|(_, n)| n.status == Status::Done)
                .map(|(&s, _)| s)
                .collect();
            for (&step, node) in &mut project.nodes {
                if node.status != Status::Pending
                    || !node.dependencies.iter().all(|d| done.contains(d))
                {
                    continue;
                }
                match node.gate {
                    Gate::Ready => node.status = Status::Ready,
                    Gate::Timer(at) if now >= at => node.status = Status::Ready,
                    Gate::Barrier(b) if project.barriers.contains(&b) => node.status = Status::Ready,
                    Gate::Approval { wait, .. } => {
                        // A durable wait holds no lease and spends no compute.
                        let deadline = now.saturating_add(wait);
                        node.status = Status::WaitingApproval { deadline };
                        effects.push(Effect::ApprovalRequested { project: id, step, deadline });
                    }
                    _ => {}
                }
            }
        }
    }

    fn dispatch(&mut self, worker: Id, entropy: u64, effects: &mut Vec<Effect>) -> Result<(), Error> {
        if self.stopped
            || self.active.contains_key(&worker)
            || self.active.len() >= self.limits.parallel
        {
            return Ok(());
        }
        // Round-robin across projects, starting after the last one served.
        let order: Vec<Id> = match self.last_project {
            Some(last) => self.projects.range(last + 1..).chain(self.projects.range(..=last))
                .map(|(&id, _)| id).collect(),
            None => self.projects.keys().copied().collect(),
        };
        let pick = order.into_iter().find_map(|id| {
            let p = &self.projects[&id];
            if p.stopped || p.halt.is_some() {
                return None;
            }
            p.nodes.iter().find(|(_, n)| n.status == Status::Ready).map(|(&step, _)| (id, step))
        });
        let Some((project, step)) = pick else { return Ok(()) };
        let attempt = self.next_attempt;
        self.next_attempt = attempt.checked_add(1).ok_or(Error::AttemptExhausted)?;
        let lease = Lease { project, step, worker, attempt, entropy };
        let expires = self.now.saturating_add(self.limits.lease_seconds);
        self.node_mut(lease).status = Status::Running;
        self.active.insert(worker, Active { lease, expires, cancelling: false });
        self.last_project = Some(project);
        effects.push(Effect::Start { lease, expires });
        Ok(())
    }

    /// The live, uncancelled attempt that exactly matches the presented token.
    fn current(&mut self, lease: Lease) -> Option<&mut Active> {
        self.active.get_mut(&lease.worker).filter(|a| !a.cancelling && a.lease == lease)
    }

    fn node_mut(&mut self, lease: Lease) -> &mut Node {
        self.projects.get_mut(&lease.project).and_then(|p| p.nodes.get_mut(&lease.step))
            .expect("active leases always reference existing steps")
    }

    fn spend(&mut self, lease: Lease, kind: Halt, effects: &mut Vec<Effect>) {
        if self.current(lease).is_none() {
            return;
        }
        let project = self.projects.get_mut(&lease.project).expect("leased project exists");
        let budget = if kind == Halt::Turns { &mut project.turns } else { &mut project.loops };
        if *budget == 0 {
            self.halt_project(lease.project, kind, effects);
        } else {
            *budget -= 1;
        }
    }

    fn complete(&mut self, lease: Lease, success: bool, effects: &mut Vec<Effect>) {
        if self.current(lease).is_none() {
            return; // Fenced: stale, cancelled, expired or forged token.
        }
        self.active.remove(&lease.worker);
        if success {
            self.node_mut(lease).status = Status::Done;
            self.projects.get_mut(&lease.project).expect("leased project exists").failures = 0;
            effects.push(Effect::Completed { project: lease.project, step: lease.step });
        } else {
            self.node_mut(lease).status = Status::Ready;
            self.count_failure(lease.project, effects);
        }
    }

    /// Records a step finished after its lease was fenced or dropped. A live lease is
    /// released here too, so the worker is free and `Quiesced` cannot move the step back.
    fn accept(&mut self, project: Id, step: Id, effects: &mut Vec<Effect>) {
        if !matches!(
            self.status(project, step),
            Some(Status::Running | Status::Cancelling | Status::Ready)
        ) {
            return;
        }
        let workers: Vec<Id> = self
            .active
            .iter()
            .filter(|(_, active)| active.lease.project == project && active.lease.step == step)
            .map(|(worker, _)| *worker)
            .collect();
        for worker in workers {
            self.active.remove(&worker);
        }
        self.projects
            .get_mut(&project)
            .and_then(|project| project.nodes.get_mut(&step))
            .expect("accepted step exists")
            .status = Status::Done;
        let project_ref = self
            .projects
            .get_mut(&project)
            .expect("accepted project exists");
        project_ref.failures = 0;
        // Expiry before completion is what opened the breaker. The effect is now confirmed.
        if project_ref.halt == Some(Halt::Circuit) {
            project_ref.halt = None;
        }
        effects.push(Effect::Completed { project, step });
    }

    fn count_failure(&mut self, project: Id, effects: &mut Vec<Effect>) {
        let p = self.projects.get_mut(&project).expect("leased project exists");
        p.failures = p.failures.saturating_add(1);
        if p.failures >= p.failure_limit {
            self.halt_project(project, Halt::Circuit, effects);
        }
    }

    fn resolve(&mut self, project: Id, step: Id, decision: Decision, effects: &mut Vec<Effect>) {
        let node = self.projects.get_mut(&project).and_then(|p| p.nodes.get_mut(&step))
            .expect("resolved step exists");
        effects.push(Effect::ApprovalResolved { project, step, decision });
        match decision {
            Decision::Approve => node.status = Status::Ready,
            Decision::Reject => {
                node.status = Status::Rejected;
                self.halt_project(project, Halt::ApprovalRejected, effects);
            }
            Decision::Escalate => {
                node.status = Status::Escalated;
                self.halt_project(project, Halt::ApprovalEscalated, effects);
            }
        }
    }

    fn halt_project(&mut self, project: Id, reason: Halt, effects: &mut Vec<Effect>) {
        let p = self.projects.get_mut(&project).expect("halted project exists");
        if p.halt.is_some() {
            return;
        }
        p.halt = Some(reason);
        effects.push(Effect::Halted { project, reason });
        self.cancel(Scope::Project(project), false, effects);
    }

    fn set_stop(&mut self, scope: Scope, value: bool) -> Result<(), Error> {
        match scope {
            Scope::Global => self.stopped = value,
            Scope::Project(id) => {
                self.projects.get_mut(&id).ok_or(Error::UnknownProject)?.stopped = value;
            }
        }
        Ok(())
    }

    /// Fences a live attempt. Its worker slot stays occupied, and the attempt stays
    /// visible in `outstanding`, until the executor reports `Quiesced`. Work is preserved:
    /// the engine has no effect that deletes files or worktrees.
    fn fence(&mut self, lease: Lease, effects: &mut Vec<Effect>) {
        if let Some(active) = self.active.get_mut(&lease.worker).filter(|a| a.lease == lease) {
            active.cancelling = true;
            self.node_mut(lease).status = Status::Cancelling;
            effects.push(Effect::Cancel(lease));
        }
    }

    /// `again` re-sends Cancel for attempts already cancelling (used on recovery).
    fn cancel(&mut self, scope: Scope, again: bool, effects: &mut Vec<Effect>) {
        let leases: Vec<Lease> = self
            .active
            .values()
            .filter(|a| again || !a.cancelling)
            .filter(|a| scope == Scope::Global || scope == Scope::Project(a.lease.project))
            .map(|a| a.lease)
            .collect();
        for lease in leases {
            self.fence(lease, effects);
        }
    }

    pub fn now(&self) -> Time {
        self.now
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    pub fn is_globally_stopped(&self) -> bool {
        self.stopped
    }

    pub fn cancelling(&self, lease: Lease) -> bool {
        self.active.get(&lease.worker).is_some_and(|a| a.cancelling && a.lease == lease)
    }

    pub fn projects(&self) -> impl Iterator<Item = Id> + '_ {
        self.projects.keys().copied()
    }

    pub fn steps(&self, project: Id) -> impl Iterator<Item = (Id, Status)> + '_ {
        self.projects.get(&project).into_iter()
            .flat_map(|p| p.nodes.iter().map(|(&id, n)| (id, n.status)))
    }

    /// Every step whose completion has been accepted, in deterministic order.
    pub fn completed(&self) -> impl Iterator<Item = (Id, Id)> + '_ {
        self.projects.iter().flat_map(|(&p, project)| {
            project.nodes.iter().filter(|(_, n)| n.status == Status::Done).map(move |(&s, _)| (p, s))
        })
    }

    /// Done, halted, or nothing left that could ever run.
    pub fn is_finished(&self, project: Id) -> bool {
        self.projects.get(&project).is_some_and(|p| {
            p.halt.is_some() || p.nodes.values().all(|n| n.status == Status::Done)
        })
    }
}

#[cfg(test)]
mod tests;

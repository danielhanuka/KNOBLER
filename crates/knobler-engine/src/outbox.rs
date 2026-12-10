//! Intent-before-effect outbox.
//!
//! `Start` and `Cancel` leave the process. Each one is durable before [`Outbox::apply`]
//! returns. The caller may perform it only after [`Outbox::begin`] returns: that hand-off
//! is itself durable. [`Outbox::finish`] records the receipt.
//!
//! Restart reconciles what was already durable:
//! - `intent` — `begin` never ran, so the call did not start. The same intent is replayed.
//! - `inflight` + idempotent (`Cancel`) — retried. A second cancel is not a second effect.
//! - `inflight` + at-most-once (`Start`) — the provider is probed. A definitive receipt is
//!   stored and the intent is not sent again. Absence proves the call did not land, so it
//!   is replayed once. Anything else pauses as `outcome_unknown` and is not retried.
//!   [`Outbox::reconcile`] asks about a pause again; open does not clear one by itself.
//!
//! A stored receipt stays paired with engine completion. While the lease is still live,
//! open reports the intent in [`Recovery::reconciled`] so `Complete` is retried. Once that
//! lease is fenced or gone and the step is not done, the intent pauses as `outcome_unknown`
//! and blocks the next `Start`. [`Outbox::resolve`] is the owner decision that records the
//! step completed. A `done void` retirement is a call that provably never left, and it may
//! be followed by a new attempt.
//!
//! A later `Start` for a step is not journaled while an earlier at-most-once intent for
//! that step is still unresolved. [`Outbox::begin`] refuses a `Start` whose lease is no
//! longer live, and an input that fences a not-yet-begun start retires it in that call.

use crate::journal::{Journal, JournalError};
use crate::{Command, Effect, Id, Input, Lease, Limits, State, Status, Time};
use std::collections::BTreeMap;
use std::path::Path;

/// Why a recorded external operation may be sent again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
    /// Sending it again cannot create a second external effect.
    Idempotent,
    /// Sending it again might repeat an effect that already happened.
    AtMostOnce,
}

/// Durable phase of one outbox intent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Durable, and [`Outbox::begin`] has not been called.
    Intent,
    /// The hand-off is durable. The call may have left the process.
    InFlight,
    /// A receipt is stored, or the provider confirmed the effect.
    Done,
    /// The provider could not be reconciled. Not retried.
    OutcomeUnknown,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Intent => "intent",
            Self::InFlight => "inflight",
            Self::Done => "done",
            Self::OutcomeUnknown => "outcome_unknown",
        }
    }
}

impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An effect that crosses the process boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum External {
    Start { lease: Lease, expires: Time },
    Cancel(Lease),
}

impl External {
    pub fn safety(&self) -> Safety {
        match self {
            Self::Start { .. } => Safety::AtMostOnce,
            Self::Cancel(_) => Safety::Idempotent,
        }
    }

    /// Stable idempotency key: even for a start, odd for its cancel. Derived from the
    /// attempt id, which the engine never reuses.
    pub fn id(&self) -> Option<u64> {
        let attempt = match self {
            Self::Start { lease, .. } | Self::Cancel(lease) => lease.attempt,
        };
        let base = attempt.checked_mul(2)?;
        match self {
            Self::Start { .. } => Some(base),
            Self::Cancel(_) => base.checked_add(1),
        }
    }

    pub fn step(&self) -> (Id, Id) {
        match self {
            Self::Start { lease, .. } | Self::Cancel(lease) => (lease.project, lease.step),
        }
    }

    fn encode(&self) -> String {
        match self {
            Self::Start { lease, expires } => format!("start {} {expires}", lease_text(lease)),
            Self::Cancel(lease) => format!("cancel {}", lease_text(lease)),
        }
    }

    fn decode(text: &str) -> Option<Self> {
        let mut parts = text.split_ascii_whitespace();
        let kind = parts.next()?;
        let lease = Lease {
            project: parts.next()?.parse().ok()?,
            step: parts.next()?.parse().ok()?,
            worker: parts.next()?.parse().ok()?,
            attempt: parts.next()?.parse().ok()?,
            entropy: parts.next()?.parse().ok()?,
        };
        let external = match kind {
            "start" => Self::Start {
                lease,
                expires: parts.next()?.parse().ok()?,
            },
            "cancel" => Self::Cancel(lease),
            _ => return None,
        };
        parts.next().is_none().then_some(external)
    }
}

fn lease_text(lease: &Lease) -> String {
    format!(
        "{} {} {} {} {}",
        lease.project, lease.step, lease.worker, lease.attempt, lease.entropy
    )
}

fn external_of(effect: &Effect) -> Option<External> {
    match *effect {
        Effect::Start { lease, expires } => Some(External::Start { lease, expires }),
        Effect::Cancel(lease) => Some(External::Cancel(lease)),
        _ => None,
    }
}

/// What the provider says about one idempotency key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observation {
    /// The effect committed once. The receipt is stored and the intent is not resent.
    Observed { receipt: String },
    /// The provider has no record of this key. The call did not land.
    Absent,
    /// The provider cannot say. The intent pauses as `outcome_unknown`.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intent {
    pub id: u64,
    pub effect: External,
    pub phase: Phase,
    rev: i64,
    /// Set when a receipt row has been stored. `"void"` means the call never left.
    receipt: Option<String>,
}

/// One external action the caller may perform, and only after [`Outbox::begin`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub id: u64,
    pub effect: External,
    /// Already durable before this call. Fresh dispatches are `false`.
    pub replay: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub effects: Vec<Effect>,
    pub deliver: Vec<Delivery>,
    /// The input was not journaled. This earlier intent is still unresolved.
    pub paused: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    /// Safe to perform: never started, an idempotent retry, or a start the provider
    /// proved absent.
    pub deliver: Vec<Delivery>,
    /// Paused as `outcome_unknown`. Visible to the owner. Not retried.
    pub unresolved: Vec<u64>,
    /// The provider already had the effect. Not sent again.
    pub reconciled: Vec<u64>,
}

#[derive(Debug)]
pub enum OutboxError {
    Journal(JournalError),
    IdSpace,
    UnknownIntent(u64),
    /// `begin` of a start whose lease is already fenced or gone.
    NotLive(u64),
    Phase {
        id: u64,
        phase: Phase,
    },
    Receipt,
    Corrupt(String),
}

impl std::fmt::Display for OutboxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Journal(error) => write!(f, "{error}"),
            Self::IdSpace => write!(f, "attempt id does not fit the outbox"),
            Self::UnknownIntent(id) => write!(f, "unknown outbox intent {id}"),
            Self::NotLive(id) => write!(f, "intent {id} lease is not live"),
            Self::Phase { id, phase } => write!(f, "intent {id} is {phase}"),
            Self::Receipt => write!(f, "receipt must be one token"),
            Self::Corrupt(detail) => write!(f, "outbox corrupt: {detail}"),
        }
    }
}

impl std::error::Error for OutboxError {}

impl From<JournalError> for OutboxError {
    fn from(error: JournalError) -> Self {
        Self::Journal(error)
    }
}

pub struct Outbox {
    journal: Journal,
    intents: BTreeMap<u64, Intent>,
}

impl Outbox {
    /// Replays the journal without fencing, loads every intent, and reconciles the ones
    /// whose hand-off was durable.
    pub fn open<F>(
        root: &Path,
        limits: Limits,
        mut probe: F,
    ) -> Result<(Self, Recovery), OutboxError>
    where
        F: FnMut(&External) -> Observation,
    {
        let journal = Journal::open_quiet(root, limits)?;
        let mut outbox = Self {
            journal,
            intents: BTreeMap::new(),
        };
        outbox.load()?;
        outbox.backfill()?;
        let recovery = outbox.settle(&mut probe)?;
        Ok((outbox, recovery))
    }

    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    pub fn state(&self) -> &State {
        self.journal.state()
    }

    pub fn intent(&self, id: u64) -> Option<&Intent> {
        self.intents.get(&id)
    }

    pub fn intents(&self) -> impl Iterator<Item = &Intent> {
        self.intents.values()
    }

    /// Unresolved external effects. The owner-facing token is `outcome_unknown`.
    pub fn outcome_unknown(&self) -> Vec<u64> {
        self.intents
            .values()
            .filter(|intent| intent.phase == Phase::OutcomeUnknown)
            .map(|intent| intent.id)
            .collect()
    }

    /// Persists `input`, then persists an intent for every external effect, then returns.
    ///
    /// A `Start` whose step still has an unresolved at-most-once intent is refused: the
    /// input is not journaled and [`Applied::paused`] names the blocking intent.
    pub fn apply(&mut self, input: Input) -> Result<Applied, OutboxError> {
        self.align_receipts()?;
        let (_, preview) = self
            .journal
            .state()
            .clone()
            .transition(input.clone())
            .map_err(JournalError::from)?;
        if let Some(id) = self.blocking(&preview) {
            return Ok(Applied {
                effects: Vec::new(),
                deliver: Vec::new(),
                paused: Some(id),
            });
        }
        let effects = self.journal.apply(input)?;
        let mut deliver = Vec::new();
        for effect in &effects {
            if let Some(delivery) = self.ensure_intent(effect)? {
                deliver.push(delivery);
            }
        }
        self.retire_dead_intents()?;
        self.align_receipts()?;
        Ok(Applied {
            effects,
            deliver,
            paused: None,
        })
    }

    /// Durable hand-off. Perform the external call only after this returns [`Ok`].
    ///
    /// A `Start` whose lease is already fenced or gone is not handed off. One that is
    /// still only an intent is retired in the same call, so the held delivery cannot
    /// be performed later.
    pub fn begin(&mut self, id: u64) -> Result<(), OutboxError> {
        match self.phase(id)? {
            Phase::Intent | Phase::InFlight => {
                let is_start = { matches!(self.intents[&id].effect, External::Start { .. }) };
                if is_start && !self.is_live(id) {
                    if self.phase(id)? == Phase::Intent {
                        self.retire(id)?;
                    }
                    return Err(OutboxError::NotLive(id));
                }
                if self.phase(id)? == Phase::Intent {
                    let rev = self.write(id, "outbox.inflight", "inflight")?;
                    self.set_phase(id, Phase::InFlight, rev);
                }
                Ok(())
            }
            phase => Err(OutboxError::Phase { id, phase }),
        }
    }

    /// Asks the provider again about intents paused as `outcome_unknown`.
    ///
    /// An at-most-once intent is sent again only when the provider proves it is absent.
    /// A still-unknown answer stays paused. Idempotent intents are not in this set:
    /// those are retried from [`Self::open`].
    pub fn reconcile<F>(&mut self, mut probe: F) -> Result<Recovery, OutboxError>
    where
        F: FnMut(&External) -> Observation,
    {
        let ids = self.outcome_unknown();
        let mut deliver = Vec::new();
        let mut unresolved = Vec::new();
        let mut reconciled = Vec::new();
        for id in ids {
            let effect = self.intents[&id].effect.clone();
            match self.apply_observation(id, probe(&effect))? {
                Decision::Reconciled => reconciled.push(id),
                Decision::Deliver => deliver.push(self.delivery(id)),
                Decision::Unresolved => unresolved.push(id),
            }
        }
        Ok(Recovery {
            deliver,
            unresolved,
            reconciled,
        })
    }

    /// Records the receipt after the external call has returned. The first receipt stands.
    pub fn finish(&mut self, id: u64, receipt: &str) -> Result<(), OutboxError> {
        if !valid_receipt(receipt) {
            return Err(OutboxError::Receipt);
        }
        match self.phase(id)? {
            Phase::InFlight => {
                if !self.landed(id)? {
                    let rev = self.write(id, "outbox.receipt", &format!("done {receipt}"))?;
                    self.set_done(id, rev, receipt);
                }
                // The lease may already be fenced. Completion then waits for the owner.
                self.align_receipts()?;
                Ok(())
            }
            Phase::Done => Ok(()),
            phase => Err(OutboxError::Phase { id, phase }),
        }
    }

    fn phase(&self, id: u64) -> Result<Phase, OutboxError> {
        self.intents
            .get(&id)
            .map(|intent| intent.phase)
            .ok_or(OutboxError::UnknownIntent(id))
    }

    fn set_phase(&mut self, id: u64, phase: Phase, rev: i64) {
        let intent = self
            .intents
            .get_mut(&id)
            .expect("phase is set on an intent just written");
        intent.phase = phase;
        intent.rev = rev;
        if matches!(phase, Phase::Intent | Phase::InFlight) {
            intent.receipt = None;
        }
    }

    fn set_done(&mut self, id: u64, rev: i64, receipt: &str) {
        let intent = self
            .intents
            .get_mut(&id)
            .expect("phase is set on an intent just written");
        intent.phase = Phase::Done;
        intent.rev = rev;
        intent.receipt = Some(receipt.to_string());
    }

    fn blocking(&self, effects: &[Effect]) -> Option<u64> {
        let ids: Vec<u64> = self.intents.keys().copied().collect();
        for effect in effects {
            let Some(External::Start { lease, .. }) = external_of(effect) else {
                continue;
            };
            if let Some(id) = ids
                .iter()
                .copied()
                .find(|id| self.blocks(*id, lease.project, lease.step))
            {
                return Some(id);
            }
        }
        None
    }

    /// An unresolved at-most-once intent blocks another start of the same step.
    /// A stored receipt blocks until the engine step is done. A void retirement does not.
    fn blocks(&self, id: u64, project: Id, step: Id) -> bool {
        let (safety, at, phase, landed) = {
            let intent = &self.intents[&id];
            (
                intent.effect.safety(),
                intent.effect.step(),
                intent.phase,
                landed_receipt(intent.receipt.as_deref()),
            )
        };
        if safety != Safety::AtMostOnce || at != (project, step) {
            return false;
        }
        if self.state().status(project, step) == Some(Status::Done) {
            return false;
        }
        landed || phase != Phase::Done
    }

    fn ensure_intent(&mut self, effect: &Effect) -> Result<Option<Delivery>, OutboxError> {
        let Some(external) = external_of(effect) else {
            return Ok(None);
        };
        let id = external.id().ok_or(OutboxError::IdSpace)?;
        if self.intents.contains_key(&id) {
            return Ok(None);
        }
        let payload = external.encode();
        self.intents.insert(
            id,
            Intent {
                id,
                effect: external.clone(),
                phase: Phase::Intent,
                rev: 0,
                receipt: None,
            },
        );
        let rev = match self.write(id, "outbox.intent", &payload) {
            Ok(rev) => rev,
            Err(error) => {
                self.intents.remove(&id);
                return Err(error);
            }
        };
        self.set_phase(id, Phase::Intent, rev);
        Ok(Some(Delivery {
            id,
            effect: external,
            replay: false,
        }))
    }

    fn settle(
        &mut self,
        probe: &mut impl FnMut(&External) -> Observation,
    ) -> Result<Recovery, OutboxError> {
        self.align_receipts()?;
        let ids: Vec<u64> = self.intents.keys().copied().collect();
        let mut deliver = Vec::new();
        let mut unresolved = Vec::new();
        let mut reconciled = Vec::new();
        for id in ids {
            if self.landed(id)? {
                let (project, step) = self.intents[&id].effect.step();
                let done = self.state().status(project, step) == Some(Status::Done);
                if !done {
                    if self.is_live(id) {
                        reconciled.push(id);
                    } else {
                        unresolved.push(id);
                    }
                    continue;
                }
            }
            let phase = self.intents[&id].phase;
            let safety = self.intents[&id].effect.safety();
            match (phase, safety) {
                (Phase::Done, _) => {}
                (Phase::OutcomeUnknown, _) => unresolved.push(id),
                (Phase::Intent, Safety::AtMostOnce) if !self.is_live(id) => self.retire(id)?,
                (Phase::Intent, _) | (Phase::InFlight, Safety::Idempotent) => {
                    deliver.push(self.delivery(id));
                }
                (Phase::InFlight, Safety::AtMostOnce) => {
                    let effect = self.intents[&id].effect.clone();
                    match self.apply_observation(id, probe(&effect))? {
                        Decision::Reconciled => reconciled.push(id),
                        Decision::Deliver => deliver.push(self.delivery(id)),
                        Decision::Unresolved => unresolved.push(id),
                    }
                }
            }
        }
        Ok(Recovery {
            deliver,
            unresolved,
            reconciled,
        })
    }

    fn apply_observation(
        &mut self,
        id: u64,
        observation: Observation,
    ) -> Result<Decision, OutboxError> {
        match observation {
            Observation::Observed { receipt } => {
                if !valid_receipt(&receipt) {
                    return Err(OutboxError::Receipt);
                }
                // The receipt is the proof the effect landed, including when the lease
                // is already fenced and `Complete` can no longer record it.
                if !self.landed(id)? {
                    let rev = self.write(id, "outbox.receipt", &format!("done {receipt}"))?;
                    self.set_done(id, rev, &receipt);
                }
                self.decide_landed(id)
            }
            Observation::Absent => {
                if self.landed(id)? {
                    // A later absence does not erase a stored receipt.
                    return self.decide_landed(id);
                }
                if !self.is_live(id) {
                    // Provably never sent, and its attempt is fenced: nothing to deliver.
                    self.retire(id)?;
                    return Ok(Decision::Reconciled);
                }
                // A paused start has to be in-flight again before `begin` is legal. The
                // new hand-off is durable, so a crash asks the provider instead of sending blind.
                if self.phase(id)? == Phase::OutcomeUnknown {
                    let rev = self.write(id, "outbox.inflight", "inflight")?;
                    self.set_phase(id, Phase::InFlight, rev);
                }
                Ok(Decision::Deliver)
            }
            Observation::Unknown => {
                if self.landed(id)? {
                    return self.decide_landed(id);
                }
                self.mark_unknown(id)?;
                Ok(Decision::Unresolved)
            }
        }
    }

    /// A landed effect is reconciled while its lease can still complete, and paused once
    /// that lease is gone.
    fn decide_landed(&mut self, id: u64) -> Result<Decision, OutboxError> {
        let (project, step) = self.intents[&id].effect.step();
        if self.state().status(project, step) == Some(Status::Done) {
            return Ok(Decision::Reconciled);
        }
        if self.is_live(id) {
            return Ok(Decision::Reconciled);
        }
        self.mark_unknown(id)?;
        Ok(Decision::Unresolved)
    }

    fn landed(&self, id: u64) -> Result<bool, OutboxError> {
        let intent = self
            .intents
            .get(&id)
            .ok_or(OutboxError::UnknownIntent(id))?;
        Ok(landed_receipt(intent.receipt.as_deref()))
    }

    fn mark_unknown(&mut self, id: u64) -> Result<(), OutboxError> {
        if self.phase(id)? != Phase::OutcomeUnknown {
            let rev = self.write(id, "outbox.unknown", "outcome_unknown")?;
            self.set_phase(id, Phase::OutcomeUnknown, rev);
        }
        Ok(())
    }

    /// Pair every stored receipt with the engine step. A live lease stays done so
    /// `Complete` can be retried. A dead lease pauses until [`Self::resolve`].
    fn align_receipts(&mut self) -> Result<(), OutboxError> {
        let ids: Vec<u64> = self.intents.keys().copied().collect();
        for id in ids {
            if !self.landed(id)? {
                continue;
            }
            let (project, step) = self.intents[&id].effect.step();
            let done = self.state().status(project, step) == Some(Status::Done);
            if done {
                if self.phase(id)? != Phase::Done {
                    let receipt = self.intents[&id]
                        .receipt
                        .clone()
                        .expect("a landed intent has a receipt");
                    let rev = self.write(id, "outbox.receipt", &format!("done {receipt}"))?;
                    self.set_done(id, rev, &receipt);
                }
                continue;
            }
            if !self.is_live(id) {
                self.mark_unknown(id)?;
            }
        }
        Ok(())
    }

    /// Retires starts that are still only intents after this input fenced them.
    fn retire_dead_intents(&mut self) -> Result<(), OutboxError> {
        let ids: Vec<u64> = self
            .intents
            .iter()
            .filter(|(_, intent)| {
                intent.phase == Phase::Intent && matches!(intent.effect, External::Start { .. })
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            if !self.is_live(id) {
                self.retire(id)?;
            }
        }
        Ok(())
    }

    /// A cancel is always live. A start is live while the engine still holds its lease
    /// uncancelled.
    fn is_live(&self, id: u64) -> bool {
        match &self.intents[&id].effect {
            External::Cancel(_) => true,
            External::Start { lease, .. } => {
                let state = self.state();
                state.outstanding().any(|l| l == *lease) && !state.cancelling(*lease)
            }
        }
    }

    /// Closes an intent that provably never left the process.
    fn retire(&mut self, id: u64) -> Result<(), OutboxError> {
        let rev = self.write(id, "outbox.receipt", "done void")?;
        self.set_done(id, rev, "void");
        Ok(())
    }

    /// Owner decision for an `outcome_unknown` intent. Records the receipt and, when the
    /// effect is a start, records the engine step completed so the next dispatch does
    /// not send it again. The fenced lease cannot accept `Complete`; this path can.
    pub fn resolve(&mut self, id: u64, receipt: &str) -> Result<(), OutboxError> {
        if !valid_receipt(receipt) {
            return Err(OutboxError::Receipt);
        }
        if self.phase(id)? != Phase::OutcomeUnknown {
            return Err(OutboxError::Phase {
                id,
                phase: self.phase(id)?,
            });
        }
        self.accept_observed(id)?;
        let rev = self.write(id, "outbox.receipt", &format!("done {receipt}"))?;
        self.set_done(id, rev, receipt);
        Ok(())
    }

    fn accept_observed(&mut self, id: u64) -> Result<(), OutboxError> {
        let (is_start, project, step) = {
            let intent = self
                .intents
                .get(&id)
                .ok_or(OutboxError::UnknownIntent(id))?;
            let (project, step) = intent.effect.step();
            (
                matches!(intent.effect, External::Start { .. }),
                project,
                step,
            )
        };
        if !is_start {
            return Ok(());
        }
        let now = self.state().now();
        self.journal.apply(Input {
            now,
            command: Command::Accept { project, step },
        })?;
        Ok(())
    }

    /// Rebuilds intents lost to a crash between an input and its intent append.
    fn backfill(&mut self) -> Result<(), OutboxError> {
        for effect in self.journal.take_replayed() {
            let Some(external) = external_of(&effect) else {
                continue;
            };
            let rebuild = match &external {
                External::Start { lease, .. } => {
                    let state = self.state();
                    state.outstanding().any(|l| l == *lease) && !state.cancelling(*lease)
                }
                // Cancel is idempotent. The input that emitted it may also have cleared
                // the lease, so `cancelling` is already false when the intent row is missing.
                External::Cancel(_) => true,
            };
            if rebuild {
                self.ensure_intent(&effect)?;
            }
        }
        Ok(())
    }

    fn delivery(&self, id: u64) -> Delivery {
        Delivery {
            id,
            effect: self.intents[&id].effect.clone(),
            replay: true,
        }
    }

    fn write(&mut self, id: u64, kind: &str, payload: &str) -> Result<i64, OutboxError> {
        let rev = self.phase_rev(id)?;
        let entity = format!("i{id}");
        let op = format!("outbox-{id}-{kind}-{rev}");
        let event = self
            .journal
            .append_engine(&entity, rev, kind, &op, payload.as_bytes())?;
        Ok(event.rev)
    }

    fn phase_rev(&self, id: u64) -> Result<i64, OutboxError> {
        self.intents
            .get(&id)
            .map(|intent| intent.rev)
            .ok_or(OutboxError::UnknownIntent(id))
    }

    fn load(&mut self) -> Result<(), OutboxError> {
        let mut seq = 0;
        let mut folded: BTreeMap<u64, (Option<External>, Phase, i64, Option<String>)> =
            BTreeMap::new();
        loop {
            let events = self
                .journal
                .store()
                .events_after(seq, 1024)
                .map_err(JournalError::from)?;
            let Some(last) = events.last() else { break };
            seq = last.seq;
            for event in &events {
                if event.project_id != "engine" || !event.kind.starts_with("outbox.") {
                    continue;
                }
                let id = intent_id(&event.entity_id)
                    .ok_or_else(|| OutboxError::Corrupt(format!("seq {} entity", event.seq)))?;
                let bytes = self
                    .journal
                    .store()
                    .read_payload(&event.payload)
                    .map_err(JournalError::from)?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| OutboxError::Corrupt(format!("seq {} not UTF-8", event.seq)))?;
                let slot = folded.entry(id).or_insert((None, Phase::Intent, 0, None));
                match event.kind.as_str() {
                    "outbox.intent" => {
                        let effect = External::decode(&text).ok_or_else(|| {
                            OutboxError::Corrupt(format!("seq {} intent", event.seq))
                        })?;
                        if effect.id() != Some(id) {
                            return Err(OutboxError::Corrupt(format!(
                                "seq {} id mismatch",
                                event.seq
                            )));
                        }
                        slot.0 = Some(effect);
                        slot.1 = Phase::Intent;
                        slot.3 = None;
                    }
                    "outbox.inflight" => {
                        slot.1 = Phase::InFlight;
                        slot.3 = None;
                    }
                    "outbox.receipt" => {
                        let mut parts = text.split_ascii_whitespace();
                        if parts.next() != Some("done") {
                            return Err(OutboxError::Corrupt(format!("seq {} receipt", event.seq)));
                        }
                        let token = parts.next().ok_or_else(|| {
                            OutboxError::Corrupt(format!("seq {} receipt", event.seq))
                        })?;
                        if parts.next().is_some() {
                            return Err(OutboxError::Corrupt(format!("seq {} receipt", event.seq)));
                        }
                        slot.1 = Phase::Done;
                        slot.3 = Some(token.to_string());
                    }
                    "outbox.unknown" => {
                        if text != "outcome_unknown" {
                            return Err(OutboxError::Corrupt(format!("seq {} unknown", event.seq)));
                        }
                        // A receipt stored before the pause remains proof the effect landed.
                        slot.1 = Phase::OutcomeUnknown;
                    }
                    other => {
                        return Err(OutboxError::Corrupt(format!(
                            "seq {} kind {other}",
                            event.seq
                        )));
                    }
                }
                slot.2 = event.rev;
            }
        }
        self.intents = folded
            .into_iter()
            .map(|(id, (effect, phase, rev, receipt))| {
                let effect = effect
                    .ok_or_else(|| OutboxError::Corrupt(format!("intent {id} has no body")))?;
                Ok((
                    id,
                    Intent {
                        id,
                        effect,
                        phase,
                        rev,
                        receipt,
                    },
                ))
            })
            .collect::<Result<_, OutboxError>>()?;
        Ok(())
    }
}

enum Decision {
    Reconciled,
    Deliver,
    Unresolved,
}

fn intent_id(entity_id: &str) -> Option<u64> {
    entity_id.strip_prefix('i')?.parse().ok()
}

fn landed_receipt(receipt: Option<&str>) -> bool {
    matches!(receipt, Some(token) if token != "void")
}

fn valid_receipt(receipt: &str) -> bool {
    receipt != "void"
        && !receipt.is_empty()
        && receipt.len() <= 64
        && receipt
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

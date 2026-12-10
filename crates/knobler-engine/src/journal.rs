//! Durable input journal on the T07 store (SQLite WAL, hash chained).
//!
//! Every input is validated against a copy of the state, appended, and only then applied
//! and its effects returned, so no delivered effect is ever missing from the journal.
//! Recovery replays the inputs in order, re-records step completions idempotently and
//! fences every attempt that may still be running. Completions are also written as
//! store-level step completions, so the store refuses a second completion of a step.

use crate::{Command, Cron, Decision, Effect, Error, Gate, Id, Input, Lease, Limits, Plan,
    Scope, State, Step, Time, Timeout};
use knobler_store::{Change, EntityType, Store};
use std::path::Path;

const ENGINE: &str = "engine";
const INPUTS: &str = "inputs";
const PAGE: u32 = 1024;

#[derive(Debug)]
pub enum JournalError {
    Store(knobler_store::Error),
    Engine(Error),
    /// The journal holds an input that does not decode or does not replay.
    Corrupt(String),
}

impl std::fmt::Display for JournalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(e) => write!(f, "store: {e}"),
            Self::Engine(e) => write!(f, "engine: {e:?}"),
            Self::Corrupt(detail) => write!(f, "journal corrupt: {detail}"),
        }
    }
}

impl std::error::Error for JournalError {}

impl From<knobler_store::Error> for JournalError {
    fn from(e: knobler_store::Error) -> Self {
        Self::Store(e)
    }
}

impl From<Error> for JournalError {
    fn from(e: Error) -> Self {
        Self::Engine(e)
    }
}

pub struct Journal {
    store: Store,
    state: State,
    rev: i64,
    /// Start and Cancel effects produced while replaying, in order. The outbox uses them
    /// to rebuild an intent lost between an input and its intent append.
    replayed: Vec<Effect>,
}

impl Journal {
    /// Opens or creates the journal under `root`, replays it and, if any attempt may still
    /// be running, journals a `Recover` at `now`. Returns the recovery effects (Cancel for
    /// every outstanding attempt) for the executor to act on.
    pub fn open(root: &Path, limits: Limits, now: Time) -> Result<(Self, Vec<Effect>), JournalError> {
        let mut journal = Self::open_quiet(root, limits)?;
        let effects = journal.recover_outstanding(now)?;
        Ok((journal, effects))
    }

    /// Replays the journal and re-records completions. Does not fence outstanding attempts.
    /// The outbox uses this so it can reconcile an external effect before any new fence.
    pub fn open_quiet(root: &Path, limits: Limits) -> Result<Self, JournalError> {
        let store = Store::open(root)?;
        let mut state = State::new(limits)?;
        let mut rev = 0;
        let mut seq = 0;
        let mut replayed = Vec::new();
        loop {
            let events = store.events_after(seq, PAGE)?;
            let Some(last) = events.last() else { break };
            seq = last.seq;
            for event in &events {
                if event.project_id != ENGINE || event.entity_id != INPUTS {
                    continue;
                }
                let bytes = store.read_payload(&event.payload)?;
                let text = String::from_utf8(bytes)
                    .map_err(|_| JournalError::Corrupt(format!("seq {} not UTF-8", event.seq)))?;
                let input = decode(&text)
                    .ok_or_else(|| JournalError::Corrupt(format!("seq {} undecodable", event.seq)))?;
                let (next, effects) = state.transition(input).map_err(|e| {
                    JournalError::Corrupt(format!("seq {} does not replay: {e:?}", event.seq))
                })?;
                state = next;
                replayed.extend(
                    effects.into_iter().filter(|e| matches!(e, Effect::Start { .. } | Effect::Cancel(_))),
                );
                rev = event.rev;
            }
        }
        let mut journal = Self { store, state, rev, replayed };
        // A crash between an input and its completion record leaves the record missing.
        let done: Vec<(Id, Id)> = journal.state.completed().collect();
        for (project, step) in done {
            journal.record_completion(project, step)?;
        }
        Ok(journal)
    }

    fn recover_outstanding(&mut self, now: Time) -> Result<Vec<Effect>, JournalError> {
        if self.state.outstanding().next().is_some() {
            let now = now.max(self.state.now());
            self.apply(Input { now, command: Command::Recover })
        } else {
            Ok(Vec::new())
        }
    }

    /// Appends one engine-owned row (outbox intent, hand-off or receipt). The inputs
    /// entity keeps its own revision counter; this row uses `entity_id`.
    pub(crate) fn append_engine(
        &mut self,
        entity_id: &str,
        expected_rev: i64,
        kind: &str,
        op_id: &str,
        payload: &[u8],
    ) -> Result<knobler_store::Event, JournalError> {
        let at = self.state.now().to_string();
        self.store.append(knobler_store::Change {
            project_id: ENGINE,
            entity_type: knobler_store::EntityType::Attempt,
            entity_id,
            expected_rev,
            kind,
            at: &at,
            causation_op_id: op_id,
            complete_step: false,
            payload,
            search_text: None,
        }).map_err(JournalError::from)
    }

    pub(crate) fn take_replayed(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.replayed)
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Number of inputs durably journaled.
    pub fn len(&self) -> i64 {
        self.rev
    }

    pub fn is_empty(&self) -> bool {
        self.rev == 0
    }

    /// Validate, persist, then apply. On any error the state is unchanged.
    pub fn apply(&mut self, input: Input) -> Result<Vec<Effect>, JournalError> {
        let text = encode(&input);
        let (next, effects) = self.state.clone().transition(input)?;
        let op = format!("input-{}", self.rev + 1);
        let at = next.now().to_string();
        self.store.append(Change {
            project_id: ENGINE,
            entity_type: EntityType::Plan,
            entity_id: INPUTS,
            expected_rev: self.rev,
            kind: "engine.input",
            at: &at,
            causation_op_id: &op,
            complete_step: false,
            payload: text.as_bytes(),
            search_text: None,
        })?;
        self.rev += 1;
        self.state = next;
        for effect in &effects {
            if let Effect::Completed { project, step } = *effect {
                self.record_completion(project, step)?;
            }
        }
        Ok(effects)
    }

    fn record_completion(&mut self, project: Id, step: Id) -> Result<(), JournalError> {
        let project_id = format!("p{project}");
        let step_id = step.to_string();
        let op = format!("complete-{project}-{step}");
        let at = self.state.now().to_string();
        self.store.append(Change {
            project_id: &project_id,
            entity_type: EntityType::Step,
            entity_id: &step_id,
            expected_rev: 0,
            kind: "step.completed",
            at: &at,
            causation_op_id: &op,
            complete_step: true,
            payload: b"",
            search_text: None,
        })?;
        Ok(())
    }
}

fn lease_text(l: &Lease) -> String {
    format!("{} {} {} {} {}", l.project, l.step, l.worker, l.attempt, l.entropy)
}

fn scope_text(s: &Scope) -> String {
    match s {
        Scope::Global => "g".into(),
        Scope::Project(p) => format!("p {p}"),
    }
}

/// Stable, dependency-free text encoding of an input (one journal payload).
pub fn encode(input: &Input) -> String {
    let body = match &input.command {
        Command::Add { project, plan } => {
            let mut s = format!("add {project} {} {} {} {} {}", plan.seconds, plan.turns,
                plan.loops, plan.failures, plan.steps.len());
            for step in &plan.steps {
                s.push_str(&format!(" {} {}", step.id, step.depends_on.len()));
                for d in &step.depends_on {
                    s.push_str(&format!(" {d}"));
                }
                s.push(' ');
                s.push_str(&match &step.gate {
                    Gate::Ready => "r".into(),
                    Gate::Timer(t) => format!("t {t}"),
                    Gate::Cron(c) => format!("c {} {}", opt(c.minute), opt(c.hour)),
                    Gate::Barrier(b) => format!("b {b}"),
                    Gate::Approval { wait, timeout } => format!("a {wait} {}", match timeout {
                        Timeout::Reject => "r",
                        Timeout::Escalate => "e",
                    }),
                });
            }
            s
        }
        Command::Tick => "tick".into(),
        Command::Dispatch { worker, entropy } => format!("dispatch {worker} {entropy}"),
        Command::Heartbeat(l) => format!("hb {}", lease_text(l)),
        Command::Turn(l) => format!("turn {}", lease_text(l)),
        Command::Loop(l) => format!("loop {}", lease_text(l)),
        Command::Complete { lease, success } => format!("done {} {}", lease_text(lease), u8::from(*success)),
        Command::Accept { project, step } => format!("accept {project} {step}"),
        Command::Quiesced(l) => format!("quiet {}", lease_text(l)),
        Command::Signal { project, barrier } => format!("signal {project} {barrier}"),
        Command::Answer { project, step, decision } => format!("answer {project} {step} {}", match decision {
            Decision::Approve => "a",
            Decision::Reject => "r",
            Decision::Escalate => "e",
        }),
        Command::Stop(s) => format!("stop {}", scope_text(s)),
        Command::Resume(s) => format!("resume {}", scope_text(s)),
        Command::Recover => "recover".into(),
    };
    format!("{} {body}", input.now)
}

fn opt(v: Option<u8>) -> String {
    v.map_or_else(|| "-".into(), |v| v.to_string())
}

struct Tokens<'a>(std::str::SplitAsciiWhitespace<'a>);

impl Tokens<'_> {
    fn word(&mut self) -> Option<&str> {
        self.0.next()
    }
    fn num<T: std::str::FromStr>(&mut self) -> Option<T> {
        self.0.next()?.parse().ok()
    }
    fn small(&mut self) -> Option<Option<u8>> {
        match self.word()? {
            "-" => Some(None),
            w => Some(Some(w.parse().ok()?)),
        }
    }
    fn lease(&mut self) -> Option<Lease> {
        Some(Lease { project: self.num()?, step: self.num()?, worker: self.num()?,
            attempt: self.num()?, entropy: self.num()? })
    }
    fn scope(&mut self) -> Option<Scope> {
        match self.word()? {
            "g" => Some(Scope::Global),
            "p" => Some(Scope::Project(self.num()?)),
            _ => None,
        }
    }
}

pub fn decode(text: &str) -> Option<Input> {
    let mut t = Tokens(text.split_ascii_whitespace());
    let now = t.num()?;
    let command = match t.word()? {
        "add" => {
            let project = t.num()?;
            let (seconds, turns, loops, failures, count): (Time, u32, u32, u32, usize) =
                (t.num()?, t.num()?, t.num()?, t.num()?, t.num()?);
            let mut steps = Vec::new();
            for _ in 0..count.min(1 << 16) {
                let id = t.num()?;
                let n: usize = t.num()?;
                let depends_on = (0..n.min(1 << 16)).map(|_| t.num()).collect::<Option<Vec<Id>>>()?;
                let gate = match t.word()? {
                    "r" => Gate::Ready,
                    "t" => Gate::Timer(t.num()?),
                    "c" => Gate::Cron(Cron { minute: t.small()?, hour: t.small()? }),
                    "b" => Gate::Barrier(t.num()?),
                    "a" => Gate::Approval { wait: t.num()?, timeout: match t.word()? {
                        "r" => Timeout::Reject,
                        "e" => Timeout::Escalate,
                        _ => return None,
                    } },
                    _ => return None,
                };
                steps.push(Step { id, depends_on, gate });
            }
            Command::Add { project, plan: Plan { steps, seconds, turns, loops, failures } }
        }
        "tick" => Command::Tick,
        "dispatch" => Command::Dispatch { worker: t.num()?, entropy: t.num()? },
        "hb" => Command::Heartbeat(t.lease()?),
        "turn" => Command::Turn(t.lease()?),
        "loop" => Command::Loop(t.lease()?),
        "done" => Command::Complete { lease: t.lease()?, success: match t.word()? {
            "1" => true,
            "0" => false,
            _ => return None,
        } },
        "accept" => Command::Accept { project: t.num()?, step: t.num()? },
        "quiet" => Command::Quiesced(t.lease()?),
        "signal" => Command::Signal { project: t.num()?, barrier: t.num()? },
        "answer" => Command::Answer { project: t.num()?, step: t.num()?, decision: match t.word()? {
            "a" => Decision::Approve,
            "r" => Decision::Reject,
            "e" => Decision::Escalate,
            _ => return None,
        } },
        "stop" => Command::Stop(t.scope()?),
        "resume" => Command::Resume(t.scope()?),
        "recover" => Command::Recover,
        _ => return None,
    };
    if t.word().is_some() {
        return None;
    }
    Some(Input { now, command })
}

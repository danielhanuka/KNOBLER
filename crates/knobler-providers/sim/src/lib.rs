//! Seeded, offline replays of the KCP v0 provider adapter.
//!
//! One instance runs one scripted turn. Drive time with [SimProvider::advance]
//! and collect available events with [SimProvider::stream_events]. Cancellation
//! pauses the script and resume continues at the same cursor with fresh grants.

use std::time::Duration;

use kcp::{
    BillingPath, ErrorKind, GrantSet, ProviderAdapter, ProviderCapabilities, ProviderEvent,
    ProviderHealth, ProviderMethod, ProviderTurn, QuotaStatus, ResumeSpec, SessionRef, SessionSpec,
    Value,
};
pub use knobler_proto as kcp;

pub const NAME: &str = "knobler-provider-sim";
const SCRIPTS: &str = include_str!("../scenarios/replays.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scenario {
    Success,
    FalseSuccess,
    QuotaExhaustion,
    CrashAfterSideEffect,
    SlowStream,
    Cancel,
    Resume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    Text(String),
    SuccessClaim(String),
    SideEffect(String),
    OutcomeUnknown,
    QuotaExhausted,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    New,
    Ready,
    Running,
    Cancelled,
    Finished,
    Exhausted,
    Crashed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Capabilities(ProviderCapabilities),
    Health(ProviderHealth),
    QuotaStatus(QuotaStatus),
    Session(SessionRef),
    Events(Vec<ProviderEvent>),
    Acknowledged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artifact {
    pub id: String,
    pub content: String,
}

pub struct SimProvider {
    session_ref: SessionRef,
    grants: Option<GrantSet>,
    artifact: Option<Artifact>,
    script: Vec<(Duration, Event)>,
    cursor: usize,
    elapsed: Duration,
    state: State,
    pending_cancellations: usize,
}

impl SimProvider {
    pub fn new(scenario: Scenario, seed: u64) -> Self {
        let name = match scenario {
            Scenario::Success => "success",
            Scenario::FalseSuccess => "false_success",
            Scenario::QuotaExhaustion => "quota_exhaustion",
            Scenario::CrashAfterSideEffect => "crash_after_side_effect",
            Scenario::SlowStream => "slow_stream",
            Scenario::Cancel => "cancel",
            Scenario::Resume => "resume",
        };
        let heading = format!("[{name}]");
        let script = SCRIPTS
            .lines()
            .skip_while(|line| *line != heading)
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .map(|line| {
                let mut fields = line.splitn(3, ' ');
                let millis = fields.next().unwrap().parse().expect("fixture time");
                let event = match fields.next().unwrap() {
                    "text" => Event::Text(fields.next().expect("fixture text").into()),
                    "success_claim" => {
                        Event::SuccessClaim(fields.next().expect("fixture claim").into())
                    }
                    "side_effect" => {
                        Event::SideEffect(fields.next().expect("fixture content").into())
                    }
                    "outcome_unknown" => Event::OutcomeUnknown,
                    "quota_exhausted" => Event::QuotaExhausted,
                    kind => panic!("unknown fixture event: {kind}"),
                };
                (Duration::from_millis(millis), event)
            })
            .collect::<Vec<_>>();
        assert!(!script.is_empty(), "missing fixture: {name}");
        assert!(script.windows(2).all(|pair| pair[0].0 <= pair[1].0));

        Self {
            session_ref: format!("sim-{name}-{seed:016x}"),
            grants: None,
            artifact: None,
            script,
            cursor: 0,
            elapsed: Duration::ZERO,
            state: State::New,
            pending_cancellations: 0,
        }
    }

    pub fn handle(&mut self, request: ProviderAdapter) -> Result<Response, ErrorKind> {
        Ok(match request.method {
            ProviderMethod::Capabilities => Response::Capabilities(self.capabilities()),
            ProviderMethod::Health => Response::Health(self.health()),
            ProviderMethod::QuotaStatus => Response::QuotaStatus(self.quota_status()),
            ProviderMethod::StartSession => {
                Response::Session(self.start_session(request.spec.ok_or(ErrorKind::Invalid)?)?)
            }
            ProviderMethod::Send => {
                self.send(request.turn.ok_or(ErrorKind::Invalid)?)?;
                Response::Acknowledged
            }
            ProviderMethod::StreamEvents => Response::Events(self.stream_events()),
            ProviderMethod::Cancel => {
                self.cancel()?;
                Response::Acknowledged
            }
            ProviderMethod::Resume => {
                self.resume(request.resume.ok_or(ErrorKind::Invalid)?)?;
                Response::Acknowledged
            }
        })
    }

    pub fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            auth_modes: vec!["none".into()],
            billing: BillingPath::Included,
            tools: vec![],
            cancel: true,
            resume: true,
            version: env!("CARGO_PKG_VERSION").into(),
            evidence_at: "2026-12-06T00:00:00Z".into(),
        }
    }

    pub fn health(&self) -> ProviderHealth {
        let healthy = self.state != State::Crashed;
        ProviderHealth {
            healthy,
            detail: (!healthy).then(|| "outcome_unknown".into()),
        }
    }

    pub fn quota_status(&self) -> QuotaStatus {
        let exhausted = self.state == State::Exhausted;
        QuotaStatus {
            exhausted,
            window: exhausted.then(|| "daily".into()),
            reset_at: exhausted.then(|| "2026-12-07T00:00:00Z".into()),
        }
    }

    pub fn start_session(&mut self, spec: SessionSpec) -> Result<SessionRef, ErrorKind> {
        self.require(State::New)?;
        self.grants = Some(spec.grants);
        self.state = State::Ready;
        Ok(self.session_ref.clone())
    }

    pub fn send(&mut self, _turn: ProviderTurn) -> Result<(), ErrorKind> {
        self.require(State::Ready)?;
        self.state = State::Running;
        Ok(())
    }

    pub fn advance(&mut self, elapsed: Duration) {
        if self.state == State::Running {
            self.elapsed = self.elapsed.saturating_add(elapsed);
        }
    }

    pub fn stream_events(&mut self) -> Vec<ProviderEvent> {
        let mut events = Vec::new();
        for _ in 0..std::mem::take(&mut self.pending_cancellations) {
            events.push(self.emit(Event::Cancelled));
        }
        while self.state == State::Running {
            let Some((at, event)) = self.script.get(self.cursor) else {
                self.state = State::Finished;
                self.grants = None;
                break;
            };
            if *at > self.elapsed {
                break;
            }
            let event = event.clone();
            self.cursor += 1;
            events.push(self.emit(event));
        }
        events
    }

    pub fn cancel(&mut self) -> Result<(), ErrorKind> {
        self.require(State::Running)?;
        self.state = State::Cancelled;
        self.grants = None;
        self.pending_cancellations += 1;
        Ok(())
    }

    pub fn resume(&mut self, spec: ResumeSpec) -> Result<(), ErrorKind> {
        self.require(State::Cancelled)?;
        if spec.session_ref != self.session_ref {
            return Err(ErrorKind::Invalid);
        }
        self.grants = Some(spec.grants);
        self.state = State::Running;
        Ok(())
    }

    pub fn active_grants(&self) -> Option<&GrantSet> {
        self.grants.as_ref()
    }

    /// Artifact in the simulated workspace, observable even after a crash.
    pub fn artifact(&self) -> Option<&Artifact> {
        self.artifact.as_ref()
    }

    fn require(&self, expected: State) -> Result<(), ErrorKind> {
        match self.state {
            state if state == expected => Ok(()),
            State::Exhausted => Err(ErrorKind::QuotaExhausted),
            State::Crashed => Err(ErrorKind::OutcomeUnknown),
            _ => Err(ErrorKind::Invalid),
        }
    }

    fn emit(&mut self, event: Event) -> ProviderEvent {
        let (kind, payload, quota) = match event {
            Event::Text(text) => ("text", Some(("text", text)), None),
            Event::SuccessClaim(text) => ("success_claim", Some(("text", text)), None),
            Event::SideEffect(content) => {
                let id = format!("{}-artifact", self.session_ref);
                self.artifact = Some(Artifact {
                    id: id.clone(),
                    content,
                });
                ("side_effect", Some(("artifact_id", id)), None)
            }
            Event::OutcomeUnknown => {
                self.state = State::Crashed;
                self.grants = None;
                ("outcome_unknown", None, None)
            }
            Event::QuotaExhausted => {
                self.state = State::Exhausted;
                self.grants = None;
                ("quota_exhausted", None, Some(self.quota_status()))
            }
            Event::Cancelled => ("cancelled", None, None),
        };
        ProviderEvent {
            kind: kind.into(),
            payload: payload.map(|(key, value)| [(key.into(), Value::String(value))].into()),
            quota,
        }
    }
}

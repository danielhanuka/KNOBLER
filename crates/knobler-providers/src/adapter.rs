//! The shared out-of-process plumbing: one `Adapter` serves any manifest, live or from a recording.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use knobler_proto::{
    ErrorKind, GrantSet, ProviderCapabilities, ProviderEvent, ProviderHealth, ProviderTurn,
    QuotaStatus, ResumeSpec, SessionRef, SessionSpec, Value,
};

use crate::Provider;
use crate::classify::{Stream, classify};
use crate::manifest::Manifest;
use crate::policy;
use crate::recording::{Item, Recording};

/// Provider API keys and tokens are removed from the child environment so that the official
/// binary can only run under the owner's own login (SEC-07, SEC-05).
pub const DEFAULT_ENV_STRIP: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "XAI_API_KEY",
    "CURSOR_API_KEY",
    "OPENROUTER_API_KEY",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    New,
    Ready,
    Running,
    Cancelled,
    Finished,
    Exhausted,
    AuthNeeded,
}

enum Source {
    Live,
    Replay(Recording),
}

enum Msg {
    Line(Stream, String),
    Eof,
}

/// Receipt fields the daemon stores for a dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub executor: String,
    pub billing: String,
    pub cli_version: String,
    pub spawns: usize,
}

pub struct Adapter {
    manifest: Manifest,
    source: Source,
    state: State,
    grants: Option<GrantSet>,
    model: Option<String>,
    session_ref: SessionRef,
    vendor_session: Option<String>,
    version: String,
    spawns: usize,
    child: Option<Child>,
    rx: Option<Receiver<Msg>>,
    pending: Vec<ProviderEvent>,
    quota: Option<QuotaStatus>,
    unavailable: Option<String>,
    pub turn_timeout: Duration,
    pub drift: Vec<String>,
}

impl Adapter {
    pub fn live(manifest: Manifest) -> Self {
        let mut a = Self::base(manifest, Source::Live, "unprobed".into());
        match probe(&a.manifest) {
            Ok(v) => a.version = v,
            Err(e) => a.unavailable = Some(e),
        }
        a
    }

    pub fn replay(manifest: Manifest, recording: Recording) -> Self {
        let version = recording.cli_version.clone();
        Self::base(manifest, Source::Replay(recording), version)
    }

    fn base(manifest: Manifest, source: Source, version: String) -> Self {
        Self {
            manifest,
            source,
            state: State::New,
            grants: None,
            model: None,
            session_ref: String::new(),
            vendor_session: None,
            version,
            spawns: 0,
            child: None,
            rx: None,
            pending: vec![],
            quota: None,
            unavailable: None,
            turn_timeout: Duration::from_secs(180),
            drift: vec![],
        }
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn receipt(&self) -> Receipt {
        Receipt {
            executor: policy::executor_label(&self.manifest, self.model.as_deref()),
            billing: format!("{:?}", self.manifest.billing.path).to_ascii_lowercase(),
            cli_version: self.version.clone(),
            spawns: self.spawns,
        }
    }

    fn launch(&mut self, argv: Vec<String>) -> Result<(), ErrorKind> {
        self.spawns += 1;
        self.rx = None;
        self.child = None;
        match &self.source {
            Source::Replay(rec) => {
                let (tx, rx) = mpsc::channel();
                for item in &rec.items {
                    if let Item::Line(s, l) = item {
                        let _ = tx.send(Msg::Line(*s, l.clone()));
                    }
                }
                let _ = tx.send(Msg::Eof);
                let _ = tx.send(Msg::Eof);
                self.rx = Some(rx);
                Ok(())
            }
            Source::Live => {
                if argv.first().map(String::as_str) != Some(self.manifest.binary.as_str()) {
                    return Err(ErrorKind::Invalid);
                }
                let mut cmd = Command::new(&argv[0]);
                cmd.args(&argv[1..])
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                scrub_command(&mut cmd, &self.manifest.env_strip);
                let mut child = cmd.spawn().map_err(|_| ErrorKind::ProviderUnavailable)?;
                let (tx, rx) = mpsc::channel();
                let out = child.stdout.take().ok_or(ErrorKind::ProviderUnavailable)?;
                let err = child.stderr.take().ok_or(ErrorKind::ProviderUnavailable)?;
                for (stream, pipe) in [
                    (
                        Stream::Stdout,
                        Box::new(out) as Box<dyn std::io::Read + Send>,
                    ),
                    (Stream::Stderr, Box::new(err)),
                ] {
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                            if tx.send(Msg::Line(stream, line)).is_err() {
                                return;
                            }
                        }
                        let _ = tx.send(Msg::Eof);
                    });
                }
                self.child = Some(child);
                self.rx = Some(rx);
                Ok(())
            }
        }
    }

    fn kill(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.rx = None;
    }

    fn require(&self, expected: State) -> Result<(), ErrorKind> {
        match self.state {
            s if s == expected => Ok(()),
            State::Exhausted => Err(ErrorKind::QuotaExhausted),
            State::AuthNeeded => Err(ErrorKind::ProviderUnavailable),
            _ => Err(ErrorKind::Invalid),
        }
    }

    pub fn active_grants(&self) -> Option<&GrantSet> {
        self.grants.as_ref()
    }
}

/// Drop provider secrets and manifest-declared variables before any official binary starts.
pub fn scrub_command(cmd: &mut Command, extra: &[String]) {
    for key in DEFAULT_ENV_STRIP
        .iter()
        .copied()
        .chain(extra.iter().map(String::as_str))
    {
        cmd.env_remove(key);
    }
}

fn probe(m: &Manifest) -> Result<String, String> {
    let (bin, args) = m.version_argv.split_first().ok_or("no version probe")?;
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(Stdio::null());
    // `ollama --version` dials `OLLAMA_HOST`. The probe is a spawn, so it strips too.
    scrub_command(&mut cmd, &m.env_strip);
    let out = cmd.output().map_err(|e| format!("{bin}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{bin}: version probe failed ({})", out.status));
    }
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    text.lines()
        .map(str::trim)
        .find(|l| l.chars().any(|c| c.is_ascii_digit()))
        .map(String::from)
        .ok_or_else(|| "version probe printed nothing".into())
}

impl Provider for Adapter {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            auth_modes: self.manifest.auth_modes.clone(),
            billing: self.manifest.billing.path,
            tools: self.manifest.tools.clone(),
            cancel: self.manifest.cancel,
            resume: self.manifest.resume_argv.is_some(),
            version: self.version.clone(),
            evidence_at: self.manifest.billing.evidence_at.clone(),
        }
    }

    fn health(&self) -> ProviderHealth {
        let detail = match (&self.unavailable, self.state) {
            (Some(e), _) => Some(format!("provider_unavailable: {e}")),
            (None, State::AuthNeeded) => Some("auth_required".into()),
            _ => None,
        };
        ProviderHealth {
            healthy: detail.is_none(),
            detail,
        }
    }

    fn quota_status(&self) -> QuotaStatus {
        self.quota.clone().unwrap_or(QuotaStatus {
            exhausted: false,
            window: None,
            reset_at: None,
        })
    }

    fn start_session(&mut self, spec: SessionSpec) -> Result<SessionRef, ErrorKind> {
        policy::dispatch_gate(&self.manifest)?;
        if self.unavailable.is_some() {
            return Err(ErrorKind::ProviderUnavailable);
        }
        policy::model_gate(&self.manifest, spec.model.as_deref())?;
        self.require(State::New)?;
        self.model = spec.model;
        self.grants = Some(spec.grants);
        self.session_ref = format!("{}-{:08x}", self.manifest.id, std::process::id());
        self.state = State::Ready;
        Ok(self.session_ref.clone())
    }

    fn send(&mut self, turn: ProviderTurn) -> Result<(), ErrorKind> {
        self.require(State::Ready)?;
        let argv = Manifest::expand(
            &self.manifest.start_argv,
            self.model.as_deref(),
            &turn.content,
            "",
        );
        self.launch(argv)?;
        self.state = State::Running;
        Ok(())
    }

    fn stream_events(&mut self) -> Vec<ProviderEvent> {
        let mut events = std::mem::take(&mut self.pending);
        if self.state != State::Running {
            return events;
        }
        let deadline = Instant::now() + self.turn_timeout;
        let mut eofs = 0;
        let mut stop = false;
        while !stop && eofs < 2 {
            let Some(rx) = &self.rx else { break };
            let wait = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(wait) {
                Ok(Msg::Eof) => eofs += 1,
                Ok(Msg::Line(stream, line)) => {
                    let c = classify(&self.manifest, stream, &line);
                    if let Some(s) = c.session {
                        self.vendor_session = Some(s);
                    }
                    if let Some(d) = c.drift {
                        self.drift.push(d.clone());
                        events.push(ProviderEvent {
                            kind: "drift".into(),
                            payload: Some([("text".to_string(), Value::String(d))].into()),
                            quota: None,
                        });
                    }
                    if c.quota {
                        self.quota = c.events.iter().find_map(|e| e.quota.clone());
                        self.state = State::Exhausted;
                        stop = true;
                    } else if c.auth {
                        self.state = State::AuthNeeded;
                        stop = true;
                    }
                    events.extend(c.events);
                }
                Err(RecvTimeoutError::Timeout) => {
                    events.push(ProviderEvent {
                        kind: "error".into(),
                        payload: Some(
                            [("text".to_string(), Value::String("turn timeout".into()))].into(),
                        ),
                        quota: None,
                    });
                    stop = true;
                    self.state = State::Finished;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let exit = self.child.take().and_then(|mut c| {
            if stop {
                let _ = c.kill();
            }
            c.wait().ok()
        });
        self.rx = None;
        if let Some(status) = exit {
            if !status.success() && self.state == State::Running {
                events.push(ProviderEvent {
                    kind: "error".into(),
                    payload: Some(
                        [("text".to_string(), Value::String(format!("exit {status}")))].into(),
                    ),
                    quota: None,
                });
            }
        }
        if let Source::Replay(rec) = &self.source {
            let code = rec.items.iter().find_map(|i| {
                if let Item::Exit(c) = i {
                    Some(*c)
                } else {
                    None
                }
            });
            if code.is_some_and(|c| c != 0) && self.state == State::Running {
                events.push(ProviderEvent {
                    kind: "error".into(),
                    payload: Some(
                        [("text".to_string(), Value::String("nonzero exit".into()))].into(),
                    ),
                    quota: None,
                });
            }
        }
        self.grants = None;
        if self.state == State::Running {
            self.state = State::Finished;
            events.push(ProviderEvent {
                kind: "turn_done".into(),
                payload: None,
                quota: None,
            });
        }
        events
    }

    fn cancel(&mut self) -> Result<(), ErrorKind> {
        if !self.manifest.cancel {
            return Err(ErrorKind::Invalid);
        }
        self.require(State::Running)?;
        self.kill();
        self.state = State::Cancelled;
        self.grants = None;
        self.pending.push(ProviderEvent {
            kind: "cancelled".into(),
            payload: None,
            quota: None,
        });
        Ok(())
    }

    fn resume(&mut self, spec: ResumeSpec) -> Result<(), ErrorKind> {
        self.require(State::Cancelled)?;
        if spec.session_ref != self.session_ref {
            return Err(ErrorKind::Invalid);
        }
        policy::dispatch_gate(&self.manifest)?;
        let template = self
            .manifest
            .resume_argv
            .clone()
            .ok_or(ErrorKind::Invalid)?;
        let session = self
            .vendor_session
            .clone()
            .unwrap_or_else(|| self.session_ref.clone());
        let argv = Manifest::expand(&template, self.model.as_deref(), "continue", &session);
        self.grants = Some(spec.grants);
        self.launch(argv)?;
        self.state = State::Running;
        Ok(())
    }

    fn has_grants(&self) -> bool {
        self.grants.is_some()
    }

    fn spawn_count(&self) -> usize {
        self.spawns
    }
}

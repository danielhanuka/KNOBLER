//! Notification outbox (IOS-06, NTF-01).
//!
//! [`Outbox`] is a pure state machine: `apply(input, now_ms) -> effects`. It has
//! no clock, no I/O and no randomness, so a seeded simulator can drive thousands
//! of interleavings (see `tests/notify_sim.rs`). [`Notifier`] is the thin driver
//! that journals every transition, performs the sends through a [`apns::Transport`]
//! and feeds the results back in.
//!
//! Delivery guarantee: every notice ends in exactly one terminal state. It is
//! *delivered* (APNs accepted it), *reconciled* (the phone fetched it on open
//! before any push was accepted, or after one it never saw), or *dead*
//! (permanently rejected or expired; the phone still gets it on reconcile).
//! A crash between an APNs accept and its journal line may repeat the push; the
//! `apns-collapse-id` and the notice id inside the ciphertext let APNs and the
//! phone collapse the repeat.

pub mod apns;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use apns::{Sealer, Transport};

pub const MAX_ATTEMPTS: u32 = 8;
pub const TTL_MS: u64 = 24 * 3600 * 1000;
const BACKOFF_BASE_MS: u64 = 1000;
const BACKOFF_CAP_MS: u64 = 300_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// Approval request: time-sensitive, high priority.
    Approval,
    /// Task result or other informational notice.
    Result,
}

impl Kind {
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::Approval => "approval",
            Self::Result => "result",
        }
    }

    fn parse(tag: &str) -> Option<Self> {
        match tag {
            "approval" => Some(Self::Approval),
            "result" => Some(Self::Result),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notice {
    /// Monotonic per outbox; the phone's reconcile cursor.
    pub id: u64,
    pub device: String,
    /// Source event; with `device` it makes enqueue idempotent.
    pub event_id: String,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub created_ms: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Pending { attempts: u32, not_before: u64 },
    Delivered,
    Reconciled,
    Dead,
}

impl State {
    pub fn is_terminal(self) -> bool {
        !matches!(self, Self::Pending { .. })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Accepted,
    /// Network error, 429, 5xx: retry later.
    Transient,
    /// 400, 403, 410: never retry.
    Rejected,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Input {
    Enqueue {
        device: String,
        event_id: String,
        kind: Kind,
        title: String,
        body: String,
    },
    /// Result of a `Send` effect.
    Sent { id: u64, outcome: Outcome },
    /// The phone opened the app having seen every notice up to `last_seen`.
    Reconcile { device: String, last_seen: u64 },
    /// Time passed (or startup after replay): emit sends that are due.
    Tick,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Effect {
    /// Journal this record before acting on later effects.
    Persist(Record),
    /// Send this notice to APNs and report back with `Input::Sent`.
    Send(Notice),
    /// Notices to return to the phone for this reconcile call.
    Reconciled {
        device: String,
        notices: Vec<Notice>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Record {
    Enqueued(Notice),
    Moved { id: u64, state: State },
}

#[derive(Default, Debug)]
pub struct Outbox {
    notices: BTreeMap<u64, (Notice, State)>,
    by_event: BTreeMap<(String, String), u64>,
    in_flight: BTreeSet<u64>,
    next_id: u64,
}

impl Outbox {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            ..Self::default()
        }
    }

    /// Rebuilds the state from journalled records.
    pub fn replay(records: impl IntoIterator<Item = Record>) -> Self {
        let mut outbox = Self::new();
        for record in records {
            match record {
                Record::Enqueued(notice) => {
                    outbox.next_id = outbox.next_id.max(notice.id + 1);
                    outbox
                        .by_event
                        .insert((notice.device.clone(), notice.event_id.clone()), notice.id);
                    let state = State::Pending {
                        attempts: 0,
                        not_before: notice.created_ms,
                    };
                    outbox.notices.insert(notice.id, (notice, state));
                }
                Record::Moved { id, state } => {
                    if let Some(entry) = outbox.notices.get_mut(&id) {
                        entry.1 = state;
                    }
                }
            }
        }
        outbox
    }

    pub fn state(&self, id: u64) -> Option<State> {
        self.notices.get(&id).map(|entry| entry.1)
    }

    pub fn notice(&self, id: u64) -> Option<&Notice> {
        self.notices.get(&id).map(|entry| &entry.0)
    }

    pub fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.notices.keys().copied()
    }

    fn set(&mut self, id: u64, state: State, effects: &mut Vec<Effect>) {
        if let Some(entry) = self.notices.get_mut(&id) {
            entry.1 = state;
            effects.push(Effect::Persist(Record::Moved { id, state }));
        }
    }

    pub fn apply(&mut self, input: Input, now_ms: u64) -> Vec<Effect> {
        let mut effects = Vec::new();
        match input {
            Input::Enqueue {
                device,
                event_id,
                kind,
                title,
                body,
            } => {
                let key = (device.clone(), event_id.clone());
                if self.by_event.contains_key(&key) {
                    return effects;
                }
                let id = self.next_id;
                self.next_id += 1;
                let notice = Notice {
                    id,
                    device,
                    event_id,
                    kind,
                    title,
                    body,
                    created_ms: now_ms,
                };
                self.by_event.insert(key, id);
                let state = State::Pending {
                    attempts: 0,
                    not_before: now_ms,
                };
                self.notices.insert(id, (notice.clone(), state));
                effects.push(Effect::Persist(Record::Enqueued(notice)));
                self.due(now_ms, &mut effects);
            }
            Input::Sent { id, outcome } => {
                if !self.in_flight.remove(&id) {
                    // Duplicate or stale result: nothing was sent for it.
                    return effects;
                }
                // A result for a notice already reconciled or finished is stale.
                if let Some(State::Pending { attempts, .. }) = self.state(id) {
                    match outcome {
                        Outcome::Accepted => self.set(id, State::Delivered, &mut effects),
                        Outcome::Rejected => self.set(id, State::Dead, &mut effects),
                        Outcome::Transient => {
                            let attempts = attempts + 1;
                            let state = if attempts >= MAX_ATTEMPTS {
                                State::Dead
                            } else {
                                let wait =
                                    (BACKOFF_BASE_MS << attempts.min(20)).min(BACKOFF_CAP_MS);
                                State::Pending {
                                    attempts,
                                    not_before: now_ms + wait,
                                }
                            };
                            self.set(id, state, &mut effects);
                        }
                    }
                }
            }
            Input::Reconcile { device, last_seen } => {
                let ids: Vec<u64> = self
                    .notices
                    .range(last_seen.saturating_add(1)..)
                    .filter(|(_, (notice, state))| {
                        notice.device == device && *state != State::Reconciled
                    })
                    .map(|(id, _)| *id)
                    .collect();
                let mut notices = Vec::new();
                for id in ids {
                    notices.push(self.notices[&id].0.clone());
                    self.in_flight.remove(&id);
                    self.set(id, State::Reconciled, &mut effects);
                }
                effects.push(Effect::Reconciled { device, notices });
            }
            Input::Tick => self.due(now_ms, &mut effects),
        }
        effects
    }

    fn due(&mut self, now_ms: u64, effects: &mut Vec<Effect>) {
        let ids: Vec<u64> = self
            .notices
            .iter()
            .filter(|(id, (_, state))| {
                matches!(state, State::Pending { not_before, .. } if *not_before <= now_ms)
                    && !self.in_flight.contains(id)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            let notice = self.notices[&id].0.clone();
            if now_ms.saturating_sub(notice.created_ms) > TTL_MS {
                self.set(id, State::Dead, effects);
            } else {
                self.in_flight.insert(id);
                effects.push(Effect::Send(notice));
            }
        }
    }
}

fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

fn encode_record(record: &Record) -> String {
    match record {
        Record::Enqueued(n) => format!(
            "E\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            n.id,
            crate::hex(n.device.as_bytes()),
            crate::hex(n.event_id.as_bytes()),
            n.kind.tag(),
            n.created_ms,
            crate::hex(n.title.as_bytes()),
            crate::hex(n.body.as_bytes()),
        ),
        Record::Moved { id, state } => {
            let (tag, attempts, not_before) = match state {
                State::Pending {
                    attempts,
                    not_before,
                } => ("P", *attempts, *not_before),
                State::Delivered => ("D", 0, 0),
                State::Reconciled => ("R", 0, 0),
                State::Dead => ("X", 0, 0),
            };
            format!("S\t{id}\t{tag}\t{attempts}\t{not_before}")
        }
    }
}

fn decode_record(line: &str) -> Option<Record> {
    let f: Vec<&str> = line.split('\t').collect();
    let text = |s: &str| hex_bytes(s).and_then(|b| String::from_utf8(b).ok());
    match f.as_slice() {
        ["E", id, device, event, kind, created, title, body] => Some(Record::Enqueued(Notice {
            id: id.parse().ok()?,
            device: text(device)?,
            event_id: text(event)?,
            kind: Kind::parse(kind)?,
            created_ms: created.parse().ok()?,
            title: text(title)?,
            body: text(body)?,
        })),
        ["S", id, tag, attempts, not_before] => {
            let state = match *tag {
                "P" => State::Pending {
                    attempts: attempts.parse().ok()?,
                    not_before: not_before.parse().ok()?,
                },
                "D" => State::Delivered,
                "R" => State::Reconciled,
                "X" => State::Dead,
                _ => return None,
            };
            Some(Record::Moved {
                id: id.parse().ok()?,
                state,
            })
        }
        _ => None,
    }
}

/// A paired phone: its APNs device token (hex) and the end-to-end key.
#[derive(Clone)]
pub struct Device {
    pub token: String,
    pub key: [u8; 32],
}

/// Driver: journal, seal, send, feed results back.
pub struct Notifier<T: Transport> {
    outbox: Outbox,
    journal: File,
    devices: BTreeMap<String, Device>,
    transport: T,
    sealer: Sealer,
}

impl<T: Transport> Notifier<T> {
    /// Opens (or creates) the journal under `root/outbox.log` and replays it.
    /// A torn final line from a crash is ignored.
    pub fn open(root: &Path, transport: T, sealer: Sealer) -> io::Result<Self> {
        let path: PathBuf = root.join("outbox.log");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        let complete = text.rfind('\n').map_or(0, |i| i + 1);
        let records: Vec<Record> = text[..complete].lines().filter_map(decode_record).collect();
        let journal = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&path)?;
        if complete < text.len() {
            // Terminate the torn line so the next record starts cleanly.
            (&journal).write_all(b"\n")?;
        }
        Ok(Self {
            outbox: Outbox::replay(records),
            journal,
            devices: BTreeMap::new(),
            transport,
            sealer,
        })
    }

    pub fn register(&mut self, id: &str, device: Device) {
        self.devices.insert(id.into(), device);
    }

    pub fn outbox(&self) -> &Outbox {
        &self.outbox
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn persist(&mut self, record: &Record) -> io::Result<()> {
        let mut line = encode_record(record);
        line.push('\n');
        self.journal.write_all(line.as_bytes())?;
        self.journal.sync_data()
    }

    /// Applies an input and all effects it causes until no send remains.
    fn run(&mut self, input: Input, now_ms: u64) -> io::Result<Vec<Effect>> {
        let mut queue: std::collections::VecDeque<Effect> = self.outbox.apply(input, now_ms).into();
        let mut seen = Vec::new();
        while let Some(effect) = queue.pop_front() {
            match effect {
                Effect::Persist(record) => self.persist(&record)?,
                Effect::Send(notice) => {
                    let outcome = self.send(&notice, now_ms);
                    let next = self.outbox.apply(
                        Input::Sent {
                            id: notice.id,
                            outcome,
                        },
                        now_ms,
                    );
                    // Journal the result before the next send in the batch.
                    for effect in next.into_iter().rev() {
                        queue.push_front(effect);
                    }
                }
                other => seen.push(other),
            }
        }
        Ok(seen)
    }

    fn send(&mut self, notice: &Notice, now_ms: u64) -> Outcome {
        let Some(device) = self.devices.get(&notice.device) else {
            // Not paired (yet): keep it for retry or reconcile.
            return Outcome::Transient;
        };
        let request = match self.sealer.request(notice, device, now_ms) {
            Ok(request) => request,
            Err(_) => return Outcome::Rejected,
        };
        match self.transport.send(&request) {
            Ok(response) => match response.status {
                200 => Outcome::Accepted,
                429 | 500..=599 => Outcome::Transient,
                _ => Outcome::Rejected,
            },
            Err(_) => Outcome::Transient,
        }
    }

    /// Queues one notice and tries to send it at once.
    pub fn enqueue(
        &mut self,
        device: &str,
        event_id: &str,
        kind: Kind,
        title: &str,
        body: &str,
        now_ms: u64,
    ) -> io::Result<()> {
        self.run(
            Input::Enqueue {
                device: device.into(),
                event_id: event_id.into(),
                kind,
                title: title.into(),
                body: body.into(),
            },
            now_ms,
        )?;
        Ok(())
    }

    /// Retries everything that is due.
    pub fn flush(&mut self, now_ms: u64) -> io::Result<()> {
        self.run(Input::Tick, now_ms)?;
        Ok(())
    }

    /// Returns the notices the phone has not seen, each at most once.
    pub fn reconcile(
        &mut self,
        device: &str,
        last_seen: u64,
        now_ms: u64,
    ) -> io::Result<Vec<Notice>> {
        let effects = self.run(
            Input::Reconcile {
                device: device.into(),
                last_seen,
            },
            now_ms,
        )?;
        Ok(effects
            .into_iter()
            .flat_map(|effect| match effect {
                Effect::Reconciled { notices, .. } => notices,
                _ => Vec::new(),
            })
            .collect())
    }
}

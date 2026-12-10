//! Seeded fault-injection simulator over the pure outbox: thousands of
//! interleavings of enqueue, send results (success, transient, rejection,
//! duplicates, lost results), reconcile, time jumps and restarts.

use std::collections::{BTreeMap, BTreeSet};

use knoblerd::notify::{Effect, Input, Kind, Notice, Outbox, Outcome, Record, State, TTL_MS};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Default)]
struct World {
    outbox: Outbox,
    journal: Vec<Record>,
    pending_sends: Vec<Notice>,
    /// Notices accepted by APNs (may include duplicates after a crash).
    accepted: BTreeMap<u64, u32>,
    /// Notices handed to the phone through reconcile.
    reconciled: BTreeMap<u64, u32>,
    sends_while_terminal: u32,
}

impl World {
    fn new() -> Self {
        Self {
            outbox: Outbox::new(),
            ..Self::default()
        }
    }

    fn feed(&mut self, input: Input, now: u64) {
        for effect in self.outbox.apply(input, now) {
            match effect {
                Effect::Persist(r) => self.journal.push(r),
                Effect::Send(n) => {
                    if self.outbox.state(n.id).is_some_and(State::is_terminal) {
                        self.sends_while_terminal += 1;
                    }
                    self.pending_sends.push(n);
                }
                Effect::Reconciled { notices, .. } => {
                    for n in notices {
                        *self.reconciled.entry(n.id).or_default() += 1;
                    }
                }
            }
        }
    }
}

fn run(seed: u64) {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut w = World::new();
    let mut now = 0u64;
    let mut event = 0u32;
    for _ in 0..120 {
        match rng.below(10) {
            0..=2 => {
                event += 1;
                let device = if rng.below(2) == 0 { "a" } else { "b" };
                // Duplicate enqueue of an earlier event must be idempotent.
                let e = if rng.below(5) == 0 && event > 1 {
                    rng.below(u64::from(event)) as u32
                } else {
                    event
                };
                w.feed(
                    Input::Enqueue {
                        device: device.into(),
                        event_id: format!("e{e}-{device}"),
                        kind: if rng.below(2) == 0 {
                            Kind::Approval
                        } else {
                            Kind::Result
                        },
                        title: "t".into(),
                        body: "b".into(),
                    },
                    now,
                );
            }
            3..=5 => {
                if !w.pending_sends.is_empty() {
                    let i = rng.below(w.pending_sends.len() as u64) as usize;
                    let n = w.pending_sends.remove(i);
                    let outcome = match rng.below(6) {
                        0..=2 => Outcome::Accepted,
                        3 | 4 => Outcome::Transient,
                        _ => Outcome::Rejected,
                    };
                    if outcome == Outcome::Accepted {
                        *w.accepted.entry(n.id).or_default() += 1;
                    }
                    // A result may be delivered twice or late.
                    w.feed(Input::Sent { id: n.id, outcome }, now);
                    if rng.below(8) == 0 {
                        w.feed(Input::Sent { id: n.id, outcome }, now);
                    }
                }
            }
            6 => {
                let device = if rng.below(2) == 0 { "a" } else { "b" };
                let last = rng.below(w.outbox.ids().last().unwrap_or(0) + 2);
                w.feed(
                    Input::Reconcile {
                        device: device.into(),
                        last_seen: last,
                    },
                    now,
                );
            }
            7 => {
                now += rng.below(40_000);
                w.feed(Input::Tick, now);
            }
            8 => {
                now += TTL_MS / 3;
                w.feed(Input::Tick, now);
            }
            _ => {
                // Crash: lose in-flight sends and in-memory state, replay the journal.
                w.pending_sends.clear();
                w.outbox = Outbox::replay(w.journal.clone());
                w.feed(Input::Tick, now);
            }
        }
        // Invariants after every step.
        let mut seen_events = BTreeSet::new();
        for id in w.outbox.ids() {
            let n = w.outbox.notice(id).unwrap();
            assert!(
                seen_events.insert((n.device.clone(), n.event_id.clone())),
                "seed {seed}: duplicate event"
            );
        }
        for (id, count) in &w.reconciled {
            assert_eq!(
                *count, 1,
                "seed {seed}: notice {id} reconciled more than once"
            );
            assert_eq!(w.outbox.state(*id), Some(State::Reconciled), "seed {seed}");
        }
    }
    assert_eq!(
        w.sends_while_terminal, 0,
        "seed {seed}: sent a finished notice"
    );
    // Drain: let everything finish. Any notice must reach a terminal state.
    for _ in 0..40 {
        now += 400_000;
        w.feed(Input::Tick, now);
        let sends = std::mem::take(&mut w.pending_sends);
        for n in sends {
            *w.accepted.entry(n.id).or_default() += 1;
            w.feed(
                Input::Sent {
                    id: n.id,
                    outcome: Outcome::Accepted,
                },
                now,
            );
        }
    }
    for id in w.outbox.ids() {
        assert!(
            w.outbox.state(id).unwrap().is_terminal(),
            "seed {seed}: notice {id} stuck"
        );
        // Reconciled and accepted-then-reconciled are both single terminal states.
        if w.accepted.get(&id).copied().unwrap_or(0) > 0
            && w.outbox.state(id) == Some(State::Delivered)
        {
            assert_eq!(
                w.reconciled.get(&id),
                None,
                "seed {seed}: delivered and reconciled"
            );
        }
    }
    // Journal replay equals live state.
    let replayed = Outbox::replay(w.journal.clone());
    for id in w.outbox.ids() {
        assert_eq!(replayed.state(id), w.outbox.state(id), "seed {seed}");
    }
}

#[test]
fn simulator_holds_invariants_over_5000_seeds() {
    for seed in 1..=5000 {
        run(seed);
    }
}

#[test]
fn duplicate_sent_does_not_burn_attempts_and_replay_matches_pending() {
    let mut outbox = Outbox::new();
    let effects = outbox.apply(
        Input::Enqueue {
            device: "d".into(),
            event_id: "e".into(),
            kind: Kind::Approval,
            title: "t".into(),
            body: "b".into(),
        },
        500_000,
    );
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, Effect::Send(_)))
            .count(),
        1
    );
    let records: Vec<Record> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Persist(r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(Outbox::replay(records).state(1), outbox.state(1));
    outbox.apply(
        Input::Sent {
            id: 1,
            outcome: Outcome::Transient,
        },
        500_001,
    );
    let before = outbox.state(1);
    for i in 0..8 {
        outbox.apply(
            Input::Sent {
                id: 1,
                outcome: Outcome::Transient,
            },
            500_002 + i,
        );
    }
    assert_eq!(outbox.state(1), before);
}

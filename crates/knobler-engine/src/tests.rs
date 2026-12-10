use super::*;
use crate::journal::{decode, encode};

fn limits(parallel: usize) -> Limits {
    Limits { parallel, projects: 4, steps_per_project: 16, lease_seconds: 60 }
}

fn plan(steps: Vec<Step>) -> Plan {
    Plan { steps, seconds: 10_000, turns: 10, loops: 3, failures: 3 }
}

fn step(id: Id, deps: &[Id], gate: Gate) -> Step {
    Step { id, depends_on: deps.to_vec(), gate }
}

fn go(state: State, now: Time, command: Command) -> (State, Vec<Effect>) {
    state.transition(Input { now, command }).expect("valid input")
}

fn started(effects: &[Effect]) -> Vec<Lease> {
    effects.iter().filter_map(|e| match e {
        Effect::Start { lease, .. } => Some(*lease),
        _ => None,
    }).collect()
}

#[test]
fn dag_order_and_bounded_parallelism() {
    let s = State::new(limits(1)).unwrap();
    let (s, _) = go(s, 1, Command::Add { project: 1, plan: plan(vec![
        step(1, &[], Gate::Ready), step(2, &[1], Gate::Ready), step(3, &[], Gate::Ready)]) });
    let (s, e) = go(s, 2, Command::Dispatch { worker: 1, entropy: 7 });
    let a = started(&e)[0];
    assert_eq!(a.step, 1);
    let (s, e) = go(s, 2, Command::Dispatch { worker: 2, entropy: 8 });
    assert!(started(&e).is_empty(), "parallel limit 1");
    let (s, _) = go(s, 3, Command::Complete { lease: a, success: true });
    let (_, e) = go(s, 3, Command::Dispatch { worker: 2, entropy: 9 });
    let b = started(&e)[0];
    assert_eq!(b.step, 2);
    assert!(b.attempt > a.attempt);
}

#[test]
fn rejects_cycles_unknown_deps_and_duplicates() {
    let s = State::new(limits(1)).unwrap();
    for steps in [
        vec![step(1, &[2], Gate::Ready), step(2, &[1], Gate::Ready)],
        vec![step(1, &[9], Gate::Ready)],
        vec![step(1, &[], Gate::Ready), step(1, &[], Gate::Ready)],
        vec![],
    ] {
        let r = s.clone().transition(Input { now: 1, command: Command::Add { project: 1, plan: plan(steps) } });
        assert_eq!(r.err(), Some(Error::InvalidPlan));
    }
    assert_eq!(s.transition(Input { now: 0, command: Command::Tick }).map(|_| ()), Ok(()));
}

#[test]
fn clock_regression_is_rejected() {
    let (s, _) = go(State::new(limits(1)).unwrap(), 10, Command::Tick);
    assert_eq!(s.transition(Input { now: 9, command: Command::Tick }).err(), Some(Error::ClockRegression));
}

#[test]
fn stale_and_forged_tokens_are_fenced() {
    let s = State::new(limits(2)).unwrap();
    let (s, _) = go(s, 1, Command::Add { project: 1, plan: plan(vec![step(1, &[], Gate::Ready)]) });
    let (s, e) = go(s, 1, Command::Dispatch { worker: 1, entropy: 5 });
    let a = started(&e)[0];
    // Lease expires; the late worker's completion is fenced.
    let (s, e) = go(s, 100, Command::Tick);
    assert_eq!(e, vec![Effect::Cancel(a)]);
    let (s, e) = go(s, 101, Command::Complete { lease: a, success: true });
    assert!(e.is_empty());
    let (s, _) = go(s, 101, Command::Quiesced(a));
    let (s, e) = go(s, 102, Command::Dispatch { worker: 2, entropy: 6 });
    let b = started(&e)[0];
    let forged = Lease { entropy: 999, ..b };
    let (s, e) = go(s, 103, Command::Complete { lease: forged, success: true });
    assert!(e.is_empty());
    let (s, e) = go(s, 103, Command::Complete { lease: b, success: true });
    assert_eq!(e, vec![Effect::Completed { project: 1, step: 1 }]);
    let (_, e) = go(s, 104, Command::Complete { lease: b, success: true });
    assert!(e.is_empty(), "duplicate completion ignored");
}

#[test]
fn accept_completes_a_fenced_step_and_quiesce_cannot_reopen_it() {
    let s = State::new(limits(1)).unwrap();
    let (s, _) = go(s, 1, Command::Add { project: 1, plan: plan(vec![step(1, &[], Gate::Ready)]) });
    let (s, e) = go(s, 1, Command::Dispatch { worker: 1, entropy: 5 });
    let lease = started(&e)[0];
    let (s, e) = go(s, 100, Command::Tick);
    assert_eq!(e, vec![Effect::Cancel(lease)]);
    let (s, e) = go(s, 101, Command::Complete { lease, success: true });
    assert!(e.is_empty(), "a fenced completion is ignored");
    let (s, e) = go(s, 101, Command::Accept { project: 1, step: 1 });
    assert_eq!(e, vec![Effect::Completed { project: 1, step: 1 }]);
    assert_eq!(s.status(1, 1), Some(Status::Done));
    assert!(s.outstanding().next().is_none());
    let (s, e) = go(s, 102, Command::Quiesced(lease));
    assert!(e.is_empty());
    assert_eq!(s.status(1, 1), Some(Status::Done));
    let (s, e) = go(s, 103, Command::Accept { project: 1, step: 1 });
    assert!(e.is_empty(), "accept is idempotent");
    let (_, e) = go(s, 104, Command::Dispatch { worker: 2, entropy: 6 });
    assert!(started(&e).is_empty());
}

#[test]
fn runaway_loop_halts_at_cap() {
    let s = State::new(limits(1)).unwrap();
    let (s, _) = go(s, 1, Command::Add { project: 1, plan: plan(vec![step(1, &[], Gate::Ready)]) });
    let (mut s, e) = go(s, 1, Command::Dispatch { worker: 1, entropy: 1 });
    let a = started(&e)[0];
    let mut accepted = 0;
    for i in 0..1000 {
        let (n, e) = go(s, 2 + i, Command::Loop(a));
        s = n;
        if e.contains(&Effect::Halted { project: 1, reason: Halt::Loops }) {
            break;
        }
        accepted += 1;
    }
    assert_eq!(accepted, 3);
    assert_eq!(s.halt(1), Some(Halt::Loops));
    assert!(s.cancelling(a));
}

#[test]
fn approval_timeouts_never_approve() {
    for timeout in [Timeout::Reject, Timeout::Escalate] {
        let s = State::new(limits(1)).unwrap();
        let (s, e) = go(s, 1, Command::Add { project: 1, plan: plan(vec![
            step(1, &[], Gate::Approval { wait: 50, timeout })]) });
        assert!(e.contains(&Effect::ApprovalRequested { project: 1, step: 1, deadline: 51 }));
        let (s, e) = go(s, 30, Command::Dispatch { worker: 1, entropy: 1 });
        assert!(started(&e).is_empty(), "waiting approval holds no lease");
        let (s, e) = go(s, 51, Command::Tick);
        let expected = if timeout == Timeout::Reject { Decision::Reject } else { Decision::Escalate };
        assert!(e.contains(&Effect::ApprovalResolved { project: 1, step: 1, decision: expected }));
        // A late approval after the timeout has no effect.
        let (s, e) = go(s, 52, Command::Answer { project: 1, step: 1, decision: Decision::Approve });
        assert!(e.is_empty());
        assert!(s.halt(1).is_some());
    }
}

#[test]
fn timers_cron_and_barriers() {
    let s = State::new(limits(3)).unwrap();
    let (s, _) = go(s, 0, Command::Add { project: 1, plan: plan(vec![
        step(1, &[], Gate::Timer(100)),
        step(2, &[], Gate::Cron(Cron { minute: Some(5), hour: None })),
        step(3, &[], Gate::Barrier(7))]) });
    assert_eq!(s.status(1, 1), Some(Status::Pending));
    let (s, _) = go(s, 100, Command::Tick);
    assert_eq!(s.status(1, 1), Some(Status::Ready));
    assert_eq!(s.status(1, 2), Some(Status::Pending));
    let (s, _) = go(s, 299, Command::Tick);
    assert_eq!(s.status(1, 2), Some(Status::Pending));
    let (s, _) = go(s, 300, Command::Tick);
    assert_eq!(s.status(1, 2), Some(Status::Ready));
    let (s, _) = go(s, 301, Command::Signal { project: 1, barrier: 7 });
    assert_eq!(s.status(1, 3), Some(Status::Ready));
}

#[test]
fn time_budget_and_circuit_breaker() {
    let s = State::new(limits(1)).unwrap();
    let mut p = plan(vec![step(1, &[], Gate::Ready)]);
    p.failures = 2;
    let (s, _) = go(s, 0, Command::Add { project: 1, plan: p.clone() });
    let (s, e) = go(s, 1, Command::Dispatch { worker: 1, entropy: 1 });
    let (s, _) = go(s, 2, Command::Complete { lease: started(&e)[0], success: false });
    let (s, e) = go(s, 3, Command::Dispatch { worker: 1, entropy: 2 });
    let (s, e) = go(s, 4, Command::Complete { lease: started(&e)[0], success: false });
    assert!(e.contains(&Effect::Halted { project: 1, reason: Halt::Circuit }));
    let (_, e) = go(s, 5, Command::Dispatch { worker: 1, entropy: 3 });
    assert!(started(&e).is_empty());

    let s = State::new(limits(1)).unwrap();
    let (s, _) = go(s, 0, Command::Add { project: 1, plan: p });
    let (_, e) = go(s, 10_000, Command::Tick);
    assert_eq!(e, vec![Effect::Halted { project: 1, reason: Halt::Time }]);
}

#[test]
fn project_and_global_stop() {
    let s = State::new(limits(4)).unwrap();
    let (s, _) = go(s, 0, Command::Add { project: 1, plan: plan(vec![step(1, &[], Gate::Ready), step(2, &[], Gate::Ready)]) });
    let (s, _) = go(s, 0, Command::Add { project: 2, plan: plan(vec![step(1, &[], Gate::Ready), step(2, &[], Gate::Ready)]) });
    let (s, e) = go(s, 1, Command::Dispatch { worker: 1, entropy: 1 });
    let a = started(&e)[0];
    let (s, e) = go(s, 1, Command::Stop(Scope::Project(a.project)));
    assert_eq!(e, vec![Effect::Cancel(a)]);
    let (s, e) = go(s, 2, Command::Dispatch { worker: 2, entropy: 2 });
    let b = started(&e)[0];
    assert_ne!(b.project, a.project, "other project keeps running");
    let (s, e) = go(s, 3, Command::Stop(Scope::Global));
    // STOP re-sends Cancel to attempts still cancelling: idempotent for the executor.
    assert_eq!(e, vec![Effect::Cancel(a), Effect::Cancel(b)]);
    let (s, e) = go(s, 4, Command::Dispatch { worker: 3, entropy: 3 });
    assert!(started(&e).is_empty());
    let mut outstanding: Vec<Lease> = s.outstanding().collect();
    outstanding.sort_by_key(|l| l.attempt);
    assert_eq!(outstanding, vec![a, b], "still possibly running is visible");
    let (s, _) = go(s, 5, Command::Resume(Scope::Global));
    let (s, e) = go(s, 5, Command::Dispatch { worker: 3, entropy: 3 });
    assert_eq!(started(&e)[0].project, b.project, "project stop survives global resume");
    let (s, _) = go(s, 6, Command::Resume(Scope::Project(a.project)));
    let (_, e) = go(s, 6, Command::Dispatch { worker: 4, entropy: 4 });
    assert_eq!(started(&e)[0].project, a.project);
}

#[test]
fn encoding_round_trips() {
    let inputs = [
        Command::Add { project: 3, plan: Plan {
            steps: vec![step(1, &[], Gate::Ready), step(2, &[1], Gate::Timer(9)),
                step(3, &[1, 2], Gate::Cron(Cron { minute: Some(4), hour: None })),
                step(4, &[], Gate::Barrier(2)),
                step(5, &[], Gate::Approval { wait: 10, timeout: Timeout::Escalate })],
            seconds: 5, turns: 6, loops: 7, failures: 8 } },
        Command::Tick,
        Command::Dispatch { worker: 1, entropy: u64::MAX },
        Command::Complete { lease: Lease { project: 1, step: 2, worker: 3, attempt: 4, entropy: 5 }, success: false },
        Command::Accept { project: 1, step: 2 },
        Command::Answer { project: 1, step: 2, decision: Decision::Escalate },
        Command::Stop(Scope::Project(4)),
        Command::Resume(Scope::Global),
        Command::Recover,
    ];
    for command in inputs {
        let input = Input { now: 42, command };
        assert_eq!(decode(&encode(&input)), Some(input));
    }
    assert_eq!(decode("1 tick extra"), None);
    assert_eq!(decode("x tick"), None);
}

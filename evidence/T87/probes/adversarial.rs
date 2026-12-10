//! Adversarial probes for the attempt-1 defects D1–D11.
//!
//! Not part of the crate. To run: copy this file to
//! `crates/knobler-learn/tests/adversarial.rs` and
//! `CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --test adversarial -- --test-threads=1 --nocapture`
//!
//! The assertions are the fixed behaviour. A probe that only prints is not a pass.

use std::ffi::OsString;
use std::process::Command;

use knobler_learn::routines::*;
use knobler_store::Store;

const P: &str = "p";

fn obj(op: &str, statement: &str, budget: Budget, quiet: QuietHours) -> ObjectiveInput {
    ObjectiveInput {
        project_id: P.into(),
        op_id: op.into(),
        at: "t".into(),
        statement: statement.into(),
        budget,
        quiet,
    }
}

fn tick(op: &str, minute: u64) -> TickInput {
    TickInput {
        project_id: P.into(),
        op_id: op.into(),
        at: "t".into(),
        abs_minute: minute,
        metered: false,
        project: None,
        crash: None,
        sources: Vec::new(),
        pins: Vec::new(),
        previous_pins: Vec::new(),
        feed: None,
    }
}

fn build(store: &mut Store, commit: &str) {
    Routines::register_build(
        store,
        BuildInput {
            project_id: P.into(),
            op_id: "ob".into(),
            at: "t".into(),
            build_id: "b1".into(),
            commit: commit.into(),
        },
    )
    .unwrap();
}

fn crash_plan() -> CrashPlan {
    CrashPlan {
        program: APP_PROGRAM.into(),
        corpus: Vec::new(),
        seed: 3,
        rounds: 4,
    }
}

struct Preserving;

impl Fixer for Preserving {
    fn executor(&self) -> &str {
        "probe-fixer"
    }
    fn provider(&self) -> &str {
        "sim-a"
    }
    fn billing(&self) -> Billing {
        Billing::Free
    }
    fn fix(&mut self, request: &FixRequest) -> std::io::Result<()> {
        let path = request.checkout.join(APP_PROGRAM);
        let source = std::fs::read_to_string(&path)?;
        let start = source.find("if [").expect("guard");
        let end = source.find("fi\n").expect("guard end") + 3;
        let fixed = format!(
            "{}input=$(printf '%.128s' \"$input\")\n{}",
            &source[..start],
            &source[end..]
        );
        std::fs::write(path, fixed)
    }
}

struct Stub;

impl Fixer for Stub {
    fn executor(&self) -> &str {
        "stub-fixer"
    }
    fn provider(&self) -> &str {
        "sim-a"
    }
    fn billing(&self) -> Billing {
        Billing::Free
    }
    fn fix(&mut self, request: &FixRequest) -> std::io::Result<()> {
        std::fs::write(request.checkout.join(APP_PROGRAM), "exit 0\n")
    }
}

struct Samples;

impl PerformanceProbe for Samples {
    fn samples(&mut self, _: Metric, _: Phase) -> std::io::Result<[u64; 3]> {
        Ok([1, 1, 1])
    }
}

struct Reviewer(bool);

impl Auditor for Reviewer {
    fn identity(&self) -> Identity<'_> {
        Identity {
            executor: "probe-auditor",
            provider: "sim-b",
        }
    }
    fn review(&mut self, _: &GateConfig<'_>) -> std::io::Result<Verdict> {
        Ok(if self.0 {
            Verdict::Pass
        } else {
            Verdict::Reject
        })
    }
}

fn with_tools<T>(fixer: &mut dyn Fixer, accept: bool, run: impl FnOnce(&mut Toolbox<'_>) -> T) -> T {
    let mut performance = Samples;
    let mut auditor = Reviewer(accept);
    let mut tools = Toolbox {
        change: Some(ChangeTools {
            fixer,
            performance: &mut performance,
            auditor: &mut auditor,
            auditor_billing: Billing::Free,
            spec: GateSpec {
                test: ["/bin/sh", "app/test.sh"].map(OsString::from).to_vec(),
                build: ["/bin/sh", "-n", "app/main.sh"].map(OsString::from).to_vec(),
                lint: ["/bin/sh", "-n", "app/test.sh"].map(OsString::from).to_vec(),
                allowed_paths: vec!["app".into()],
            },
        }),
        limits: RunLimits::default(),
    };
    run(&mut tools)
}

#[test]
fn a_withheld_crash_does_not_block_the_next_tick() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let app = Routines::materialize_seeded_app(&dir.path().join("r"), 3).unwrap();
    build(&mut store, &app.commit);
    Routines::state_objective(
        &mut store,
        obj(
            "o",
            "keep the app crash-free",
            Budget::per_day(10, 0),
            QuietHours::night(),
        ),
    )
    .unwrap();
    let work = dir.path().join("w");
    let mut first = tick("t1", 600);
    first.project = Some(ProjectTarget {
        repo: app.repo.clone(),
        work_root: work.clone(),
    });
    first.crash = Some(crash_plan());
    let outcome = Routines::tick(&mut store, first, &mut Toolbox::observe_only()).unwrap();
    assert_eq!(
        action_of(&outcome, RoutineKind::CrashFuzz),
        ScheduleAction::ProposalWithheld
    );
    let mut second = tick("t2", 601);
    second.project = Some(ProjectTarget {
        repo: app.repo.clone(),
        work_root: work,
    });
    second.crash = Some(crash_plan());
    second.pins = vec![PackagePin {
        name: "x".into(),
        version: "1".into(),
        license: "GPL-3.0".into(),
    }];
    let outcome = Routines::tick(&mut store, second, &mut Toolbox::observe_only()).unwrap();
    assert_eq!(
        action_of(&outcome, RoutineKind::CrashFuzz),
        ScheduleAction::ProposalWithheld
    );
    // Proposal budget is zero, so the dependency finding is withheld rather
    // than filed. The defect was the tick returning a worktree error.
    assert_eq!(
        outcome
            .decisions
            .iter()
            .find(|item| item.routine == RoutineKind::DependencyWatch)
            .unwrap()
            .action,
        ScheduleAction::ProposalWithheld
    );
    assert!(outcome
        .decisions
        .iter()
        .all(|item| item.action != ScheduleAction::Failed));
}

#[test]
fn b_dead_code_does_not_delete_a_live_pub_fn_and_is_ungated_without_workers() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    Routines::state_objective(
        &mut store,
        obj(
            "o",
            "remove dead code",
            Budget::per_day(5, 5),
            QuietHours::night(),
        ),
    )
    .unwrap();
    let mut input = tick("t", 600);
    input.sources = vec![SourceFile {
        path: "a.rs".into(),
        content: "fn main() {\n  public_api()\n}\nfn dead_one() {\n  1\n}\npub fn public_api() {\n  2\n}\n".into(),
    }];
    let outcome = Routines::tick(&mut store, input, &mut Toolbox::observe_only()).unwrap();
    let proposal = &outcome.proposals[0];
    assert!(!proposal.gates_passed);
    assert_eq!(proposal.gate_runner, "none");
    assert!(proposal.artifact.contains("dead_one"));
    assert!(!proposal.artifact.contains("-pub fn public_api"));
    assert!(proposal.hebrew.how_it_was_checked.contains("עדיין לא עברה"));
}

#[test]
fn c_a_stub_fix_is_rejected_and_a_preserving_fix_keeps_behaviour() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let app = Routines::materialize_seeded_app(&dir.path().join("r"), 3).unwrap();
    let main = app.repo.join(APP_PROGRAM);
    let mut body = std::fs::read_to_string(&main).unwrap();
    body.push_str("\n# REAL BUSINESS LOGIC: charge_customer\n");
    std::fs::write(&main, body).unwrap();
    let status = Command::new("git")
        .args(["add", "-A"])
        .current_dir(&app.repo)
        .status()
        .unwrap();
    assert!(status.success());
    let status = Command::new("git")
        .args(["commit", "--no-verify", "-qm", "real logic"])
        .current_dir(&app.repo)
        .status()
        .unwrap();
    assert!(status.success());
    let head = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&app.repo)
        .output()
        .unwrap();
    let head = String::from_utf8(head.stdout).unwrap();
    let head = head.trim();
    build(&mut store, head);
    Routines::state_objective(
        &mut store,
        obj(
            "o",
            "keep the app crash-free",
            Budget::per_day(10, 10),
            QuietHours::night(),
        ),
    )
    .unwrap();
    let work = dir.path().join("w");
    let mut input = tick("t-stub", 600);
    input.project = Some(ProjectTarget {
        repo: app.repo.clone(),
        work_root: work.clone(),
    });
    input.crash = Some(crash_plan());
    let stubbed = with_tools(&mut Stub, true, |tools| {
        Routines::tick(&mut store, input.clone(), tools).unwrap()
    });
    assert!(stubbed.proposals.is_empty());
    assert_eq!(stubbed.decisions[0].action, ScheduleAction::GatesFailed);

    let mut input = tick("t-keep", 601);
    input.project = Some(ProjectTarget {
        repo: app.repo.clone(),
        work_root: work,
    });
    input.crash = Some(crash_plan());
    let kept = with_tools(&mut Preserving, true, |tools| {
        Routines::tick(&mut store, input, tools).unwrap()
    });
    let proposal = &kept.proposals[0];
    assert!(proposal.gates_passed);
    assert_eq!(proposal.gate_runner, "knobler-gates");
    assert!(proposal.artifact.contains("charge_customer"));
    assert!(proposal.artifact.contains("printf"));
}

#[test]
fn e_one_objectives_quiet_hours_defer_every_routine() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    Routines::state_objective(
        &mut store,
        obj(
            "o1",
            "keep the app crash-free",
            Budget::per_day(5, 5),
            QuietHours::night(),
        ),
    )
    .unwrap();
    Routines::state_objective(
        &mut store,
        obj(
            "o2",
            "watch dependencies",
            Budget::per_day(5, 5),
            QuietHours {
                start_minute: 0,
                end_minute: 0,
            },
        ),
    )
    .unwrap();
    let mut input = tick("t", 23 * 60 + 30);
    input.pins = vec![PackagePin {
        name: "x".into(),
        version: "1".into(),
        license: "GPL-3.0".into(),
    }];
    let outcome = Routines::tick(&mut store, input, &mut Toolbox::observe_only()).unwrap();
    assert!(outcome.decisions.iter().all(|item| {
        item.action == ScheduleAction::DeferredQuietHours
    }));
    assert!(outcome.proposals.is_empty());
}

#[test]
fn f_the_same_report_reproduces_twice() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let app = Routines::materialize_seeded_app(&dir.path().join("r"), 3).unwrap();
    build(&mut store, &app.commit);
    Routines::record_diagnostic(
        &mut store,
        DiagnosticInput {
            project_id: P.into(),
            op_id: "od".into(),
            at: "t".into(),
            report_id: "r1".into(),
            kind: DiagnosticKind::Crash,
            build_id: "b1".into(),
            signature: CRASH_SIGNATURE.into(),
            detail: "d".into(),
            program: APP_PROGRAM.into(),
            args: vec![app.crash_input.clone()],
            seed: None,
        },
    )
    .unwrap();
    let work = dir.path().join("w");
    let first = Routines::reproduce(&store, P, "r1", &app.repo, &work).unwrap();
    let second = Routines::reproduce(&store, P, "r1", &app.repo, &work).unwrap();
    assert!(first.reproduced && second.reproduced);
    assert_ne!(first.worktree, second.worktree);
    assert_eq!(first.commit, app.commit);
}

#[test]
fn g_an_uncommitted_edit_does_not_hide_the_committed_crash() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let app = Routines::materialize_seeded_app(&dir.path().join("r"), 3).unwrap();
    std::fs::write(app.repo.join(APP_PROGRAM), "exit 0\n").unwrap();
    build(&mut store, &app.commit);
    Routines::state_objective(
        &mut store,
        obj(
            "o",
            "keep the app crash-free",
            Budget::per_day(10, 10),
            QuietHours::night(),
        ),
    )
    .unwrap();
    let mut input = tick("t1", 600);
    input.project = Some(ProjectTarget {
        repo: app.repo.clone(),
        work_root: dir.path().join("w"),
    });
    input.crash = Some(crash_plan());
    let outcome = Routines::tick(&mut store, input, &mut Toolbox::observe_only()).unwrap();
    assert_eq!(outcome.diagnostics.len(), 1);
    assert_eq!(outcome.diagnostics[0].signature, CRASH_SIGNATURE);
    assert_eq!(outcome.proposals[0].commit, app.commit);
    assert_eq!(
        std::fs::read_to_string(app.repo.join(APP_PROGRAM)).unwrap(),
        "exit 0\n"
    );
}

fn action_of(outcome: &TickOutcome, routine: RoutineKind) -> ScheduleAction {
    outcome
        .decisions
        .iter()
        .find(|decision| decision.routine == routine)
        .unwrap_or_else(|| panic!("missing {routine:?}"))
        .action
}

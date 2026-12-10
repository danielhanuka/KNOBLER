//! ORC-08 and PRJ-04 acceptance tests.
//!
//! A seeded crash is found by executing inputs, linked to its build commit,
//! reproduced in a git worktree, and proposed as a fix that passes knobler-gates.
//! Routines defer during quiet hours and stop when the budget is spent.
//! Dependency watch treats an unchanged etag as not-modified and never spends.
//!
//! The gate runner is the real `knobler-gates`. The fixer, auditor and
//! performance probe below are test fixtures: the probe's samples are not
//! measurements of anything.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use knobler_learn::compound::contains_bidi_control;
use knobler_learn::routines::*;
use knobler_store::Store;

const PROJECT: &str = "proj-routines";

fn open_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = Store::open(dir.path()).expect("store");
    (dir, store)
}

fn objective(op_id: &str, statement: &str, budget: Budget, quiet: QuietHours) -> ObjectiveInput {
    ObjectiveInput {
        project_id: PROJECT.into(),
        op_id: op_id.into(),
        at: "2026-12-06T10:00:00+02:00".into(),
        statement: statement.into(),
        budget,
        quiet,
    }
}

fn tick_base(op_id: &str, abs_minute: u64) -> TickInput {
    TickInput {
        project_id: PROJECT.into(),
        op_id: op_id.into(),
        at: "2026-12-06T10:15:00+02:00".into(),
        abs_minute,
        metered: false,
        project: None,
        crash: None,
        sources: Vec::new(),
        pins: Vec::new(),
        previous_pins: Vec::new(),
        feed: None,
    }
}

/// Truncates the over-long argument and keeps every other line.
struct GuardFixer(Billing);

impl Fixer for GuardFixer {
    fn executor(&self) -> &str {
        "test-fixer"
    }
    fn provider(&self) -> &str {
        "sim-a"
    }
    fn billing(&self) -> Billing {
        self.0
    }
    fn fix(&mut self, request: &FixRequest) -> std::io::Result<()> {
        if let Some((path, content)) = &request.suggested {
            return std::fs::write(request.checkout.join(path), content);
        }
        let path = request.checkout.join(APP_PROGRAM);
        let source = std::fs::read_to_string(&path)?;
        let start = source.find("if [").expect("guard start");
        let end = source.find("fi\n").expect("guard end") + 3;
        let fixed = format!(
            "{}input=$(printf '%.128s' \"$input\")\n{}",
            &source[..start],
            &source[end..]
        );
        std::fs::write(path, fixed)
    }
}

/// Stops the crash by discarding the program's behaviour.
struct StubFixer;

impl Fixer for StubFixer {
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

struct FixtureProbe;

impl PerformanceProbe for FixtureProbe {
    fn samples(&mut self, _metric: Metric, _phase: Phase) -> std::io::Result<[u64; 3]> {
        Ok([1, 1, 1])
    }
}

struct FixtureAuditor(bool);

impl Auditor for FixtureAuditor {
    fn identity(&self) -> Identity<'_> {
        Identity {
            executor: "test-auditor",
            provider: "sim-b",
        }
    }
    fn review(&mut self, _config: &GateConfig<'_>) -> std::io::Result<Verdict> {
        Ok(if self.0 {
            Verdict::Pass
        } else {
            Verdict::Reject
        })
    }
}

fn command(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

fn with_tools<T>(
    fixer: &mut dyn Fixer,
    accept: bool,
    run: impl FnOnce(&mut Toolbox<'_>) -> T,
) -> T {
    let mut performance = FixtureProbe;
    let mut auditor = FixtureAuditor(accept);
    let mut tools = Toolbox {
        change: Some(ChangeTools {
            fixer,
            performance: &mut performance,
            auditor: &mut auditor,
            auditor_billing: Billing::Free,
            spec: GateSpec {
                test: command(&["/bin/sh", "app/test.sh"]),
                build: command(&["/bin/sh", "-n", "app/main.sh"]),
                lint: command(&["/bin/sh", "-n", "app/test.sh"]),
                allowed_paths: vec!["app".into()],
            },
        }),
        limits: RunLimits::default(),
    };
    run(&mut tools)
}

fn crash_tick(op_id: &str, minute: u64, repo: &Path, work: &Path) -> TickInput {
    let mut tick = tick_base(op_id, minute);
    tick.project = Some(ProjectTarget {
        repo: repo.to_path_buf(),
        work_root: work.to_path_buf(),
    });
    tick.crash = Some(CrashPlan {
        program: APP_PROGRAM.into(),
        corpus: Vec::new(),
        seed: 3,
        rounds: 8,
    });
    tick
}

fn seeded(store: &mut Store, root: &Path, budget: Budget) -> SeededApp {
    let app = Routines::materialize_seeded_app(&root.join("app-repo"), 3).expect("seed app");
    Routines::state_objective(
        store,
        objective(
            "op-objective",
            "keep the app crash-free",
            budget,
            QuietHours::night(),
        ),
    )
    .expect("objective");
    Routines::register_build(
        store,
        BuildInput {
            project_id: PROJECT.into(),
            op_id: "op-build".into(),
            at: "2026-12-06T09:00:00+02:00".into(),
            build_id: "build-seeded-1".into(),
            commit: app.commit.clone(),
        },
    )
    .expect("build");
    app
}

fn dirs_with_prefix(root: &Path, prefix: &str) -> usize {
    std::fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().is_dir())
                .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
                .count()
        })
        .unwrap_or(0)
}

fn dup_and_dead_sources() -> Vec<SourceFile> {
    let card = "\
fn render_card() {
  let title = title();
  let body = body();
  let footer = footer();
  let action = action();
  layout(title, body, footer, action)
}
fn render_panel() {
  let title = title();
  let body = body();
  let footer = footer();
  let action = action_alt();
  layout(title, body, footer, action)
}
fn main() {
  render_card()
}
fn unused_helper() {
  let value = 2;
  value
}
";
    vec![SourceFile {
        path: "src/ui.rs".into(),
        content: card.into(),
    }]
}

fn sample_deps() -> (Vec<PackagePin>, Vec<PackagePin>, FeedSnapshot) {
    let previous = vec![
        PackagePin {
            name: "chrono".into(),
            version: "0.4.38".into(),
            license: "MIT".into(),
        },
        PackagePin {
            name: "leftpad".into(),
            version: "1.0.0".into(),
            license: "MIT".into(),
        },
        PackagePin {
            name: "serde".into(),
            version: "1.0.200".into(),
            license: "MIT".into(),
        },
    ];
    let pins = vec![
        PackagePin {
            name: "chrono".into(),
            version: "1.0.0".into(),
            license: "MIT".into(),
        },
        PackagePin {
            name: "leftpad".into(),
            version: "1.0.0".into(),
            license: "GPL-3.0".into(),
        },
        PackagePin {
            name: "serde".into(),
            version: "1.0.200".into(),
            license: "MIT".into(),
        },
    ];
    let feed = FeedSnapshot {
        etag: "etag-adv-1".into(),
        advisories: vec![Advisory {
            id: "ADV-1".into(),
            package: "serde".into(),
            affected: "1.0.200".into(),
            fixed: "1.0.210".into(),
            summary: "serde denial of service".into(),
        }],
    };
    (previous, pins, feed)
}

fn git_stdout(cwd: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn seeded_crash_is_found_linked_reproduced_and_gated() {
    let (dir, mut store) = open_store();
    let work = dir.path().join("work");
    let again = dir.path().join("again");
    let seeded = seeded(&mut store, dir.path(), Budget::per_day(4, 4));

    let outcome = with_tools(&mut GuardFixer(Billing::Free), true, |tools| {
        let tick = crash_tick("op-tick-crash", 10 * 60 + 15, &seeded.repo, &work);
        Routines::tick(&mut store, tick, tools)
    })
    .expect("tick");
    assert_eq!(outcome.spend_usd, 0);
    assert_eq!(outcome.runs_consumed, 1, "{:?}", outcome.decisions);
    assert_eq!(outcome.proposals.len(), 1, "{:?}", outcome.decisions);
    let proposal = &outcome.proposals[0];
    assert!(proposal.gates_passed);
    assert_eq!(proposal.gate_runner, "knobler-gates");
    assert_eq!(proposal.commit, seeded.commit);
    assert_eq!(proposal.build_id, "build-seeded-1");
    assert!(
        proposal.artifact.contains("+input=$(printf"),
        "{}",
        proposal.artifact
    );
    assert!(!contains_bidi_control(&proposal.artifact));
    assert!(proposal.hebrew.what_failed.contains('\u{2066}'));
    assert!(proposal.hebrew.title.contains("קריסה"));
    let evidence = std::fs::read_to_string(&proposal.gate_evidence_path).expect("gate log");
    assert!(evidence.contains("completion gates passed"), "{evidence}");
    assert!(evidence.contains("test PASS"));

    let report = &outcome.diagnostics[0];
    assert_eq!(report.kind, DiagnosticKind::Crash);
    assert_eq!(report.signature, CRASH_SIGNATURE);
    assert!(report.args[0].len() > SEEDED_LIMIT);

    // The patch applies to the linked commit, stops the crash and keeps behaviour.
    let fix = Path::new(&proposal.fix_worktree);
    assert_eq!(git_stdout(fix, &["rev-parse", "HEAD"]), seeded.commit);
    let run = |args: &[&str]| {
        let output = Command::new("sh")
            .args(args)
            .current_dir(fix)
            .output()
            .expect("run fixed app");
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    };
    assert_eq!(run(&[APP_PROGRAM, &report.args[0]]).0, Some(0));
    assert_eq!(run(&[APP_PROGRAM, "hello"]).1, "session hello\n");
    assert_eq!(
        git_stdout(Path::new(&proposal.repro_worktree), &["rev-parse", "HEAD"]),
        seeded.commit
    );
    assert_eq!(dirs_with_prefix(&work, "fuzz-"), 0);

    let link = Routines::linkage(&store, PROJECT, &report.report_id).expect("link");
    assert_eq!(link.commit, seeded.commit);
    assert_eq!(link.build_id, "build-seeded-1");

    let mut reproduced = None;
    for _ in 0..2 {
        let result = Routines::reproduce(&store, PROJECT, &report.report_id, &seeded.repo, &again)
            .expect("reproduce from the journal, repeatedly");
        assert!(result.reproduced);
        assert_eq!(result.exit_code, 139);
        assert_eq!(
            git_stdout(&result.worktree, &["rev-parse", "HEAD"]),
            seeded.commit
        );
        reproduced = Some(result);
    }
    let reproduced = reproduced.expect("reproduced");

    record_and_reproduce(
        &mut store,
        &seeded,
        &dir.path().join("test-repro"),
        DiagnosticKind::TestFailure,
        "app/failing_test.sh",
        TEST_SIGNATURE,
        "op-test",
        "test-failure-1",
    );
    record_and_reproduce(
        &mut store,
        &seeded,
        &dir.path().join("ci-repro"),
        DiagnosticKind::CiFailure,
        "app/ci.sh",
        CI_SIGNATURE,
        "op-ci",
        "ci-failure-1",
    );

    let replay_root = dir.path().join("replay-should-not-exist");
    let replayed = Routines::tick(
        &mut store,
        crash_tick("op-tick-crash", 10 * 60 + 15, &replay_root, &replay_root),
        &mut Toolbox::observe_only(),
    )
    .expect("replay");
    assert!(replayed.idempotent_replay);
    assert!(!replay_root.exists());

    let second_root = dir.path().join("second");
    let second = with_tools(&mut GuardFixer(Billing::Free), true, |tools| {
        let tick = crash_tick("op-tick-crash-2", 10 * 60 + 20, &seeded.repo, &second_root);
        Routines::tick(&mut store, tick, tools)
    })
    .expect("second tick");
    assert_eq!(
        action(&second, RoutineKind::CrashFuzz),
        ScheduleAction::AlreadyProposed
    );
    assert!(second.proposals.is_empty());
    assert_eq!(dirs_with_prefix(&second_root, ""), 0);

    drop(store);
    let store = Store::open(dir.path()).expect("reopen");
    let state = Routines::load(&store, PROJECT).expect("reload");
    assert_eq!(state.proposals.len(), 1);
    assert_eq!(state.proposals[0].commit, seeded.commit);
    let reloaded = Routines::linkage(&store, PROJECT, &report.report_id).expect("reloaded link");
    assert_eq!(reloaded.commit, seeded.commit);

    println!(
        "ORC-08 PASS commit={} exit=139 gates=pass(fixture probe and auditor) spend_usd=0 proposal={} digest={}",
        seeded.commit, proposal.proposal_id, proposal.gate_evidence_digest
    );
    println!(
        "PRJ-04 PASS build={} commit={} crash_exit=139 test_and_ci_linked=1 worktree_head={}",
        link.build_id, link.commit, reproduced.commit
    );
}

#[allow(clippy::too_many_arguments)]
fn record_and_reproduce(
    store: &mut Store,
    seeded: &SeededApp,
    work_root: &Path,
    kind: DiagnosticKind,
    program: &str,
    signature: &str,
    op_id: &str,
    report_id: &str,
) {
    let report = Routines::record_diagnostic(
        store,
        DiagnosticInput {
            project_id: PROJECT.into(),
            op_id: op_id.into(),
            at: "2026-12-06T09:30:00+02:00".into(),
            report_id: report_id.into(),
            kind,
            build_id: "build-seeded-1".into(),
            signature: signature.into(),
            detail: format!("{kind:?} at {}", seeded.commit),
            program: program.into(),
            args: Vec::new(),
            seed: None,
        },
    )
    .expect("record diagnostic");
    let link = Routines::linkage(store, PROJECT, &report.report_id).expect("link");
    assert_eq!(link.commit, seeded.commit);
    let reproduced =
        Routines::reproduce(store, PROJECT, &report.report_id, &seeded.repo, work_root)
            .expect("reproduce");
    assert!(
        reproduced.reproduced,
        "{kind:?} stderr {}",
        reproduced.stderr
    );
    assert_ne!(reproduced.exit_code, 0);
    assert_eq!(
        git_stdout(&reproduced.worktree, &["rev-parse", "HEAD"]),
        seeded.commit
    );
    println!(
        "PRJ-04 {kind:?} PASS commit={} exit={}",
        link.commit, reproduced.exit_code
    );
}

#[test]
fn routines_respect_quiet_hours_and_do_not_burn_budget() {
    let (_dir, mut store) = open_store();
    Routines::state_objective(
        &mut store,
        objective(
            "op-objective",
            "keep the app crash-free",
            Budget::per_day(1, 1),
            QuietHours::night(),
        ),
    )
    .expect("objective");
    let mut night = tick_base("op-night", 23 * 60 + 30);
    night.sources = dup_and_dead_sources();
    night.pins = vec![PackagePin {
        name: "serde".into(),
        version: "1.0.0".into(),
        license: "MIT".into(),
    }];
    let night =
        Routines::tick(&mut store, night, &mut Toolbox::observe_only()).expect("night tick");
    assert!(night.proposals.is_empty());
    assert_eq!(night.runs_consumed, 0);
    assert_eq!(night.spend_usd, 0);
    assert!(night.decisions.len() == 4);
    assert!(
        night
            .decisions
            .iter()
            .all(|decision| decision.action == ScheduleAction::DeferredQuietHours)
    );

    let mut morning = tick_base("op-morning", 10 * 60 + 15);
    morning.sources = dup_and_dead_sources();
    morning.pins = night_pins();
    let morning =
        Routines::tick(&mut store, morning, &mut Toolbox::observe_only()).expect("morning tick");
    assert_eq!(
        action(&morning, RoutineKind::DuplicateUnification),
        ScheduleAction::Ran
    );
    assert_eq!(morning.proposals.len(), 1);
    assert_eq!(morning.spend_usd, 0);
    println!(
        "QUIET PASS night_deferred={} morning_ran=duplicate_unification spend_usd=0",
        night.decisions.len()
    );
}

fn night_pins() -> Vec<PackagePin> {
    vec![PackagePin {
        name: "serde".into(),
        version: "1.0.0".into(),
        license: "MIT".into(),
    }]
}

#[test]
fn routines_respect_run_budget() {
    let (_dir, mut store) = open_store();
    Routines::state_objective(
        &mut store,
        objective(
            "op-objective",
            "keep the app crash-free",
            Budget::per_day(1, 4),
            QuietHours::night(),
        ),
    )
    .expect("objective");
    let mut tick = tick_base("op-budget", 10 * 60);
    tick.sources = dup_and_dead_sources();
    tick.pins = night_pins();
    let outcome =
        Routines::tick(&mut store, tick, &mut Toolbox::observe_only()).expect("budget tick");
    assert_eq!(
        action(&outcome, RoutineKind::CrashFuzz),
        ScheduleAction::SkippedNoInput
    );
    assert_eq!(
        action(&outcome, RoutineKind::DuplicateUnification),
        ScheduleAction::Ran
    );
    assert_eq!(
        action(&outcome, RoutineKind::DeadCodeRemoval),
        ScheduleAction::DeferredBudget
    );
    assert_eq!(
        action(&outcome, RoutineKind::DependencyWatch),
        ScheduleAction::DeferredBudget
    );
    assert_eq!(outcome.runs_consumed, 1);
    assert_eq!(outcome.proposals.len(), 1);
    assert_eq!(
        outcome.proposals[0].routine,
        RoutineKind::DuplicateUnification
    );
    assert!(!outcome.proposals[0].gates_passed);
    assert_eq!(outcome.proposals[0].gate_runner, "none");
    assert_eq!(outcome.proposals[0].spend_usd, 0);
    assert!(outcome.proposals[0].artifact.contains("render_card"));
    assert!(outcome.proposals[0].artifact.contains("render_panel"));
    assert!(!contains_bidi_control(&outcome.proposals[0].artifact));
    println!("BUDGET PASS ran=1 deferred_budget=2 spend_usd=0");
}

#[test]
fn the_next_window_gives_the_single_run_to_the_next_routine() {
    let (dir, mut store) = open_store();
    let app = seeded(&mut store, dir.path(), Budget::per_day(1, 4));
    let mut first = crash_tick("op-rot-1", 10 * 60, &app.repo, &dir.path().join("w"));
    first.sources = dup_and_dead_sources();
    let first = Routines::tick(&mut store, first, &mut Toolbox::observe_only()).expect("day 1");
    assert_eq!(action(&first, RoutineKind::CrashFuzz), ScheduleAction::Ran);
    assert_eq!(first.proposals.len(), 1, "{:?}", first.decisions);
    assert_eq!(
        action(&first, RoutineKind::DuplicateUnification),
        ScheduleAction::DeferredBudget
    );

    let mut second = crash_tick(
        "op-rot-2",
        10 * 60 + 24 * 60,
        &app.repo,
        &dir.path().join("w"),
    );
    second.sources = dup_and_dead_sources();
    let second = Routines::tick(&mut store, second, &mut Toolbox::observe_only()).expect("day 2");
    assert_eq!(
        action(&second, RoutineKind::DuplicateUnification),
        ScheduleAction::Ran
    );
    assert_eq!(
        action(&second, RoutineKind::CrashFuzz),
        ScheduleAction::DeferredBudget
    );
    assert_eq!(second.runs_consumed, 1);
    assert_eq!(second.spend_usd, 0);
}

#[test]
fn dead_code_note_is_ungated_until_the_gates_pass_on_the_commit() {
    let (dir, mut store) = open_store();
    Routines::state_objective(
        &mut store,
        objective(
            "op-objective",
            "remove dead code",
            Budget::per_day(5, 1),
            QuietHours::night(),
        ),
    )
    .expect("objective");
    let repo = dir.path().join("repo");
    let app = Routines::materialize_seeded_app(&repo, 1).expect("repo");
    let source =
        "fn main() {\n  public_api()\n}\nfn dead_one() {\n  1\n}\npub fn public_api() {\n  2\n}\n";
    std::fs::write(app.repo.join("app/a.rs"), source).expect("write");
    git_stdout(&app.repo, &["add", "-A"]);
    git_stdout(&app.repo, &["commit", "-qm", "rust source"]);
    let input = |op: &str| {
        let mut tick = tick_base(op, 11 * 60);
        tick.sources = vec![SourceFile {
            path: "app/a.rs".into(),
            content: source.into(),
        }];
        tick.project = Some(ProjectTarget {
            repo: app.repo.clone(),
            work_root: dir.path().join("work"),
        });
        tick
    };

    let noted =
        Routines::tick(&mut store, input("op-note"), &mut Toolbox::observe_only()).expect("note");
    let note = &noted.proposals[0];
    assert!(!note.gates_passed);
    assert_eq!(note.gate_runner, "none");
    assert!(note.hebrew.how_it_was_checked.contains("עדיין לא עברה"));

    // The same finding is gated later, under the same id, at no extra budget.
    let gated = with_tools(&mut GuardFixer(Billing::Free), true, |tools| {
        Routines::tick(&mut store, input("op-gate"), tools)
    })
    .expect("gate");
    let proposal = &gated.proposals[0];
    assert!(proposal.gates_passed, "{:?}", gated.decisions);
    assert_eq!(proposal.proposal_id, note.proposal_id);
    assert!(proposal.artifact.contains("-fn dead_one() {"));
    assert!(!proposal.artifact.contains("-pub fn public_api"));
    let state = Routines::load(&store, PROJECT).expect("state");
    assert_eq!(state.proposals.len(), 1);
}

#[test]
fn rejected_or_behaviour_breaking_changes_are_never_filed() {
    let (dir, mut store) = open_store();
    let app = seeded(&mut store, dir.path(), Budget::per_day(10, 10));
    let work = dir.path().join("work");
    let stubbed = with_tools(&mut StubFixer, true, |tools| {
        let tick = crash_tick("op-stub", 600, &app.repo, &work);
        Routines::tick(&mut store, tick, tools)
    })
    .expect("stub tick");
    let rejected = with_tools(&mut GuardFixer(Billing::Free), false, |tools| {
        let tick = crash_tick("op-reject", 601, &app.repo, &work);
        Routines::tick(&mut store, tick, tools)
    })
    .expect("rejected tick");
    for (outcome, gate) in [(&stubbed, "exit status"), (&rejected, "auditor rejected")] {
        assert_eq!(
            action(outcome, RoutineKind::CrashFuzz),
            ScheduleAction::GatesFailed
        );
        assert!(outcome.proposals.is_empty());
        let crash = outcome
            .decisions
            .iter()
            .find(|decision| decision.routine == RoutineKind::CrashFuzz)
            .expect("crash decision");
        assert!(crash.detail.contains(gate), "{:?}", outcome.decisions);
    }
    assert_eq!(dirs_with_prefix(&work, "fix-"), 0);
    assert_eq!(dirs_with_prefix(&work, "crash-"), 0);

    let accepted = with_tools(&mut GuardFixer(Billing::Free), true, |tools| {
        let tick = crash_tick("op-accept", 602, &app.repo, &work);
        Routines::tick(&mut store, tick, tools)
    })
    .expect("accepted tick");
    assert!(accepted.proposals[0].gates_passed);
}

#[test]
fn a_withheld_crash_does_not_block_later_ticks_and_files_next_window() {
    let (dir, mut store) = open_store();
    let app = seeded(&mut store, dir.path(), Budget::per_day(10, 0));
    let work = dir.path().join("work");
    for (op, minute) in [("t1", 600), ("t2", 601)] {
        let mut tick = crash_tick(op, minute, &app.repo, &work);
        tick.pins = night_pins();
        let outcome = Routines::tick(&mut store, tick, &mut Toolbox::observe_only()).expect("tick");
        assert_eq!(
            action(&outcome, RoutineKind::CrashFuzz),
            ScheduleAction::ProposalWithheld
        );
        // The other routines still run: clean pins, then an unchanged poll.
        assert_eq!(
            action(&outcome, RoutineKind::DependencyWatch),
            if op == "t1" {
                ScheduleAction::Ran
            } else {
                ScheduleAction::NotModified
            }
        );
    }
    assert_eq!(dirs_with_prefix(&work, ""), 0);

    Routines::state_objective(
        &mut store,
        objective(
            "op-more",
            "fix every crash",
            Budget::per_day(10, 5),
            QuietHours::night(),
        ),
    )
    .expect("more budget");
    let filed = Routines::tick(
        &mut store,
        crash_tick("t-filed", 601, &app.repo, &work),
        &mut Toolbox::observe_only(),
    )
    .expect("filing tick");
    assert_eq!(filed.proposals.len(), 1, "{:?}", filed.decisions);

    // A broken program fails its own routine only.
    let mut tick = crash_tick("t3", 602, &app.repo, &work);
    tick.crash.as_mut().expect("plan").program = "app/missing.sh".into();
    tick.sources = dup_and_dead_sources();
    let outcome = Routines::tick(&mut store, tick, &mut Toolbox::observe_only()).expect("tick");
    assert_eq!(
        action(&outcome, RoutineKind::CrashFuzz),
        ScheduleAction::Failed
    );
    assert_eq!(
        action(&outcome, RoutineKind::DuplicateUnification),
        ScheduleAction::ProposalWithheld
    );
}

#[test]
fn fuzzing_runs_the_commit_with_a_time_limit_and_a_clean_environment() {
    let (dir, mut store) = open_store();
    let app = seeded(&mut store, dir.path(), Budget::per_day(10, 10));
    // An uncommitted edit hides the crash in the live checkout only.
    std::fs::write(app.repo.join(APP_PROGRAM), "exit 0\n").expect("dirty edit");
    let outcome = Routines::tick(
        &mut store,
        crash_tick("t1", 600, &app.repo, &dir.path().join("work")),
        &mut Toolbox::observe_only(),
    )
    .expect("tick");
    assert_eq!(outcome.diagnostics.len(), 1, "{:?}", outcome.decisions);
    assert_eq!(
        std::fs::read_to_string(app.repo.join(APP_PROGRAM)).expect("owner file"),
        "exit 0\n"
    );

    // HOME is not inherited, and a loop is killed.
    std::fs::write(
        app.repo.join("app/loop.sh"),
        "[ -z \"${HOME-}\" ] || exit 139\nwhile :; do sleep 1; done\n",
    )
    .expect("loop");
    git_stdout(&app.repo, &["add", "app/loop.sh"]);
    git_stdout(&app.repo, &["commit", "-qm", "loop"]);
    let mut tick = crash_tick("t2", 601, &app.repo, &dir.path().join("work"));
    tick.crash.as_mut().expect("plan").program = "app/loop.sh".into();
    let mut tools = Toolbox::observe_only();
    tools.limits.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let outcome = Routines::tick(&mut store, tick, &mut tools).expect("loop tick");
    assert!(started.elapsed() < Duration::from_secs(10));
    let crash = outcome
        .decisions
        .iter()
        .find(|decision| decision.routine == RoutineKind::CrashFuzz)
        .expect("crash decision");
    assert!(
        crash.detail.contains("0 crash signatures, 3 hangs"),
        "{:?}",
        outcome.decisions
    );
}

#[test]
fn a_hanging_gate_command_is_killed() {
    let (dir, mut store) = open_store();
    let app = seeded(&mut store, dir.path(), Budget::per_day(10, 10));
    let started = Instant::now();
    let outcome = with_tools(&mut GuardFixer(Billing::Free), true, |tools| {
        tools.limits.timeout = Duration::from_secs(1);
        tools.change.as_mut().expect("tools").spec.lint =
            command(&["/bin/sh", "-c", "sleep 60 & sleep 60"]);
        let tick = crash_tick("t1", 600, &app.repo, &dir.path().join("work"));
        Routines::tick(&mut store, tick, tools)
    })
    .expect("tick");
    assert!(started.elapsed() < Duration::from_secs(20));
    assert_eq!(
        action(&outcome, RoutineKind::CrashFuzz),
        ScheduleAction::GatesFailed
    );
}

#[test]
fn one_objectives_quiet_hours_defer_the_whole_project() {
    let (_dir, mut store) = open_store();
    for (op, statement, quiet) in [
        ("o1", "keep the app crash-free", QuietHours::night()),
        (
            "o2",
            "watch dependencies",
            QuietHours {
                start_minute: 0,
                end_minute: 0,
            },
        ),
    ] {
        Routines::state_objective(
            &mut store,
            objective(op, statement, Budget::per_day(5, 5), quiet),
        )
        .expect("objective");
    }
    let mut tick = tick_base("t", 23 * 60 + 30);
    tick.pins = night_pins();
    let outcome = Routines::tick(&mut store, tick, &mut Toolbox::observe_only()).expect("tick");
    assert!(
        outcome
            .decisions
            .iter()
            .all(|item| item.action == ScheduleAction::DeferredQuietHours)
    );
}

#[test]
fn a_billed_worker_is_refused_before_anything_is_written() {
    let (dir, mut store) = open_store();
    let app = seeded(&mut store, dir.path(), Budget::per_day(10, 10));
    for billing in [Billing::Metered, Billing::Unknown] {
        let error = with_tools(&mut GuardFixer(billing), true, |tools| {
            let tick = crash_tick("t", 600, &app.repo, &dir.path().join("work"));
            Routines::tick(&mut store, tick, tools)
        })
        .expect_err("billed");
        assert!(matches!(error, RoutineError::SpendBlocked));
    }
    assert!(
        Routines::load(&store, PROJECT)
            .expect("state")
            .ticks
            .is_empty()
    );
    assert!(!dir.path().join("work").exists());
}

#[test]
fn dependency_watch_is_conditional_and_spends_nothing() {
    let (dir, mut store) = open_store();
    Routines::state_objective(
        &mut store,
        objective(
            "op-objective",
            "watch dependencies",
            Budget::per_day(4, 8),
            QuietHours::night(),
        ),
    )
    .expect("objective");
    let (previous, pins, feed) = sample_deps();
    let mut first = tick_base("op-deps-1", 12 * 60);
    first.previous_pins = previous.clone();
    first.pins = pins.clone();
    first.feed = Some(feed.clone());
    let first =
        Routines::tick(&mut store, first, &mut Toolbox::observe_only()).expect("first watch");
    assert_eq!(first.proposals.len(), 3, "findings: {:?}", first.findings);
    assert!(
        first
            .proposals
            .iter()
            .all(|item| !item.gates_passed && item.spend_usd == 0)
    );
    assert!(
        first
            .proposals
            .iter()
            .any(|item| item.dedup_key.contains("advisory"))
    );
    assert!(
        first
            .proposals
            .iter()
            .any(|item| item.dedup_key.contains("license"))
    );
    assert!(
        first
            .proposals
            .iter()
            .any(|item| item.dedup_key.contains("breaking"))
    );
    assert!(
        first
            .proposals
            .iter()
            .all(|item| !contains_bidi_control(&item.artifact))
    );

    let mut second = tick_base("op-deps-2", 12 * 60 + 5);
    second.previous_pins = previous.clone();
    second.pins = pins.clone();
    second.feed = Some(feed.clone());
    let second =
        Routines::tick(&mut store, second, &mut Toolbox::observe_only()).expect("second watch");
    assert_eq!(
        action(&second, RoutineKind::DependencyWatch),
        ScheduleAction::NotModified
    );
    assert!(second.proposals.is_empty());

    let mut third_pins = pins.clone();
    third_pins.push(PackagePin {
        name: "log".into(),
        version: "0.4.0".into(),
        license: "SSPL-1.0".into(),
    });
    let mut third = tick_base("op-deps-3", 12 * 60 + 10);
    third.previous_pins = previous;
    third.pins = third_pins;
    third.feed = Some(feed);
    let third =
        Routines::tick(&mut store, third, &mut Toolbox::observe_only()).expect("third watch");
    assert_eq!(third.proposals.len(), 1);
    assert!(third.proposals[0].dedup_key.contains("log"));
    assert!(third.proposals[0].artifact.contains("SSPL-1.0"));
    assert_eq!(third.spend_usd, 0);

    drop(store);
    let store = Store::open(dir.path()).expect("reopen");
    let state = Routines::load(&store, PROJECT).expect("reload");
    assert_eq!(state.proposals.len(), 4);
    assert_eq!(state.watch_etag.as_deref(), Some("etag-adv-1"));
    println!("DEPS PASS conditional=not_modified proposals=4 spend_usd=0");
}

#[test]
fn metered_exploration_is_refused_and_writes_nothing() {
    let (_dir, mut store) = open_store();
    Routines::state_objective(
        &mut store,
        objective(
            "op-objective",
            "keep the app crash-free",
            Budget::per_day(4, 4),
            QuietHours::night(),
        ),
    )
    .expect("objective");
    let before = store.audit_verify().expect("audit");
    let mut tick = tick_base("op-metered", 10 * 60);
    tick.metered = true;
    tick.sources = dup_and_dead_sources();
    let error =
        Routines::tick(&mut store, tick, &mut Toolbox::observe_only()).expect_err("metered");
    assert!(matches!(
        error,
        knobler_learn::routines::RoutineError::SpendBlocked
    ));
    let after = store.audit_verify().expect("audit after");
    assert_eq!(before, after);
    let state = Routines::load(&store, PROJECT).expect("state");
    assert!(state.proposals.is_empty());
    assert!(state.ticks.is_empty());
}

fn action(outcome: &TickOutcome, routine: RoutineKind) -> ScheduleAction {
    outcome
        .decisions
        .iter()
        .find(|decision| decision.routine == routine)
        .unwrap_or_else(|| panic!("missing {routine:?}"))
        .action
}

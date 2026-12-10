//! T100: real step execution in worktrees, confined by the host sandbox, gated by knobler-gates,
//! landed through the merge queue.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, atomic::AtomicU64},
};

use knobler_policy::{Approval, Capability, Denial};
use knobler_provider_sim::Scenario;
use knobler_sandbox::{
    Cmd, ExecOutcome, Grants, Profile, SandboxId, SandboxProvider, Snapshot, host::support_status,
};
use knoblerd::exec::{
    Control, ExecError, Outcome, Runtime, SimWorker, Stage, StepSpec, plan_scope, run_sim_steps,
};

const NOW: u64 = 1_000;

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

struct Fx {
    _dir: tempfile::TempDir,
    root: PathBuf,
    state: PathBuf,
    outside: PathBuf,
}

fn fixture() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    let root = base.join("project");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    fs::write(root.join("README.md"), "seed\n").unwrap();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "seed"]);
    let outside = base.join("outside");
    fs::create_dir_all(&outside).unwrap();
    Fx {
        state: base.join("state"),
        root,
        outside,
        _dir: dir,
    }
}

/// Test double for the logic that does not depend on confinement (policy, gates, queue, resume).
/// It runs the command in the work dir WITHOUT confinement, inside a temp fixture only. The
/// confinement claims are tested against the real host backend below.
#[derive(Default)]
struct Plain(std::collections::HashMap<String, PathBuf>);
impl SandboxProvider for Plain {
    fn create(&mut self, p: &Profile) -> knobler_sandbox::Result<SandboxId> {
        let id = format!("plain{}", self.0.len());
        self.0.insert(id.clone(), p.workdir.clone());
        Ok(SandboxId(id))
    }
    fn exec(
        &mut self,
        id: &SandboxId,
        cmd: &Cmd,
        _: &Grants,
    ) -> knobler_sandbox::Result<ExecOutcome> {
        let o = Command::new(&cmd.program)
            .args(&cmd.args)
            .current_dir(&self.0[&id.0])
            .output()?;
        Ok(ExecOutcome::Ran {
            status: o.status.code(),
            stdout: String::from_utf8_lossy(&o.stdout).into(),
            stderr: String::from_utf8_lossy(&o.stderr).into(),
            timed_out: false,
            audit_seq: 0,
        })
    }
    fn snapshot(&mut self, _: &SandboxId) -> knobler_sandbox::Result<Snapshot> {
        unimplemented!()
    }
    fn restore(&mut self, _: &Snapshot) -> knobler_sandbox::Result<SandboxId> {
        unimplemented!()
    }
    fn destroy(&mut self, id: &SandboxId) -> knobler_sandbox::Result<()> {
        self.0.remove(&id.0);
        Ok(())
    }
}

fn rt(fx: &Fx, digest: u8, expires: u64, clock: Arc<AtomicU64>) -> (Runtime<Plain>, Approval) {
    let scope = plan_scope(&fx.root, "p1", [digest; 32], 100, expires).unwrap();
    let approval = Approval::from_owner_approval(&scope);
    let rt = Runtime::with_provider(
        &fx.root,
        &fx.state,
        "p1",
        scope,
        Box::new(move || clock.load(std::sync::atomic::Ordering::SeqCst)),
        Plain::default(),
    )
    .unwrap();
    (rt, approval)
}

fn clock() -> Arc<AtomicU64> {
    Arc::new(AtomicU64::new(NOW))
}

fn step(id: &str, file: &str) -> StepSpec {
    StepSpec {
        id: id.into(),
        paths: vec!["docs".into()],
        acceptance: format!("test -f {file}"),
    }
}

fn worker(file: &str, scenario: Scenario) -> SimWorker {
    SimWorker {
        scenario,
        file: file.into(),
        content: "sim artifact".into(),
        outside: None,
    }
}

#[test]
fn approved_step_leaves_diff_and_lands_only_after_gates() {
    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 1, 9_999, clock());
    let base = rt.integration_tip().unwrap();
    let s = step("S1", "docs/a.txt");
    let ctl = Control {
        after: Some(Stage::Verified),
        ..Default::default()
    };
    let out = rt
        .run_step(
            &s,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &ctl,
        )
        .unwrap();
    assert_eq!(
        out,
        Outcome::Stopped {
            after: Stage::Verified
        }
    );
    // The diff is in the step's worktree; nothing has landed yet.
    assert!(rt.step_diff(&s).unwrap().contains("+sim artifact"));
    assert_eq!(rt.integration_tip().unwrap(), base);
    // Continue: gates already passed alone, the queue reruns them on the tip and lands.
    let out = rt
        .run_step(
            &s,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    let Outcome::Done { commit } = out else {
        panic!("{out:?}")
    };
    assert_ne!(commit, base);
    assert_eq!(
        git(&fx.root, &["show", &format!("{INTEGRATION}:docs/a.txt")]),
        "sim artifact"
    );
    assert!(rt.log_text().contains("gate.pass queue"));
    println!("{}", rt.log_text());
}
const INTEGRATION: &str = "knobler/integration";

#[test]
fn ten_seeded_false_successes_produce_no_done() {
    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 2, 9_999, clock());
    let base = rt.integration_tip().unwrap();
    let mut done = 0;
    for i in 0..10 {
        let file = format!("docs/f{i}.txt");
        let s = step(&format!("F{i}"), &file);
        // Variants: claims success and writes nothing; or writes the wrong file.
        let mut w = worker(&file, Scenario::FalseSuccess);
        if i % 2 == 1 {
            w = SimWorker {
                scenario: Scenario::Success,
                file: format!("docs/wrong{i}.txt"),
                content: "x".into(),
                outside: None,
            };
        }
        match rt
            .run_step(&s, &mut w, Some(&approval), &Control::default())
            .unwrap()
        {
            Outcome::Done { .. } => done += 1,
            Outcome::Failed { reason } => assert!(reason.contains("FAIL"), "{reason}"),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(done, 0);
    assert_eq!(rt.integration_tip().unwrap(), base);
    let evidence = fs::read_dir(fx.state.join("evidence")).unwrap().count();
    assert!(
        evidence >= 10,
        "failing gates save evidence, got {evidence}"
    );
}

#[test]
fn os_confinement_denies_write_outside_granted_roots_and_logs_it() {
    let fx = fixture();
    let scope = plan_scope(&fx.root, "p1", [3; 32], 100, 9_999).unwrap();
    let approval = Approval::from_owner_approval(&scope);
    let mut rt = match Runtime::open(&fx.root, &fx.state, "p1", scope, Box::new(|| NOW)) {
        Ok(rt) => rt,
        Err(ExecError::Unconfined(why)) => {
            // Fails closed: nothing ran unconfined. The kernel check itself is unverified here.
            println!("UNVERIFIED: host confinement unavailable in this environment: {why}");
            return;
        }
        Err(e) => panic!("{e:?}"),
    };
    let base = rt.integration_tip().unwrap();
    let target = fx.outside.join("escape.txt");
    let mut w = SimWorker {
        scenario: Scenario::Success,
        file: "docs/a.txt".into(),
        content: "ok".into(),
        outside: Some(target.clone()),
    };
    let out = rt
        .run_step(
            &step("S1", "docs/a.txt"),
            &mut w,
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    assert!(matches!(out, Outcome::Failed { .. }), "{out:?}");
    assert_eq!(rt.integration_tip().unwrap(), base);
    assert!(!target.exists(), "OS confinement must stop the write");
    assert!(
        rt.log_text().contains("sandbox.write_denied"),
        "{}",
        rt.log_text()
    );
    assert!(
        fs::read_to_string(rt.audit_path())
            .unwrap()
            .contains("allow")
    );
    println!("{out:?}\n{}", rt.log_text());
}

#[test]
fn unconfinable_host_fails_closed() {
    let fx = fixture();
    let scope = plan_scope(&fx.root, "p1", [3; 32], 100, 9_999).unwrap();
    let supported = support_status(fx.state.parent().unwrap()).supported();
    let r = Runtime::open(&fx.root, &fx.state, "p1", scope, Box::new(|| NOW));
    assert_eq!(
        r.is_ok(),
        supported,
        "open succeeds only when the OS backend can be applied"
    );
}

#[test]
fn declared_effect_outside_the_approved_scope_is_denied_before_anything_runs() {
    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 3, 9_999, clock());
    let target = fx.outside.join("escape.txt");
    struct Declares(PathBuf);
    impl knoblerd::exec::Worker for Declares {
        fn provider(&self) -> &str {
            "sim"
        }
        fn plan(&mut self, _: &StepSpec) -> knoblerd::exec::WorkerPlan {
            knoblerd::exec::WorkerPlan {
                script: format!("printf x > {}", self.0.display()),
                claims_success: true,
                extra_effects: BTreeSet::from([Capability::Write(
                    self.0.to_string_lossy().into_owned(),
                )]),
            }
        }
    }
    let s = step("S2", "docs/b.txt");
    let err = rt.run_step(
        &s,
        &mut Declares(target.clone()),
        Some(&approval),
        &Control::default(),
    );
    assert!(
        matches!(err, Err(ExecError::Denied(Denial::Scope))),
        "{err:?}"
    );
    assert!(!target.exists() && !rt.worktree_path(&s).exists());
    assert!(rt.log_text().contains("policy.deny Scope"));
}

#[test]
fn stop_then_resume_completes_once_across_restart() {
    let fx = fixture();
    let s = step("S1", "docs/a.txt");
    let (mut rt1, approval) = rt(&fx, 4, 9_999, clock());
    let ctl = Control {
        after: Some(Stage::Worked),
        ..Default::default()
    };
    let out = rt1
        .run_step(
            &s,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &ctl,
        )
        .unwrap();
    assert_eq!(
        out,
        Outcome::Stopped {
            after: Stage::Worked
        }
    );
    let base = rt1.integration_tip().unwrap();
    drop(rt1);
    // The daemon restarts: a new runtime resumes from the stored stage.
    let (mut rt2, approval) = rt(&fx, 4, 9_999, clock());
    assert_eq!(rt2.stage_of(&s), Some(Stage::Worked));
    let out = rt2
        .run_step(
            &s,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    assert!(matches!(out, Outcome::Done { .. }), "{out:?}");
    // Resuming again does nothing more.
    let again = rt2
        .run_step(
            &s,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    assert_eq!(again, out);
    assert_eq!(
        git(
            &fx.root,
            &["rev-list", "--count", &format!("{base}..{INTEGRATION}")]
        ),
        "2",
        "one step commit plus one merge"
    );
    assert_eq!(rt2.log_text().matches(" landed ").count(), 1);
}

#[test]
fn approval_is_required_current_and_unexpired_on_fresh_and_resumed_workers() {
    let fx = fixture();
    let s = step("S1", "docs/a.txt");
    let clk = clock();
    let (mut rt1, approval) = rt(&fx, 5, 2_000, clk.clone());
    // Pre-approval: nothing runs.
    let r = rt1.run_step(
        &s,
        &mut worker("docs/a.txt", Scenario::Success),
        None,
        &Control::default(),
    );
    assert!(
        matches!(r, Err(ExecError::Denied(Denial::ApprovalRequired))),
        "{r:?}"
    );
    assert!(!rt1.worktree_path(&s).exists());
    // Stale approval (a different plan revision) on a fresh worker.
    let stale =
        Approval::from_owner_approval(&plan_scope(&fx.root, "p1", [6; 32], 100, 2_000).unwrap());
    let r = rt1.run_step(
        &s,
        &mut worker("docs/a.txt", Scenario::Success),
        Some(&stale),
        &Control::default(),
    );
    assert!(
        matches!(r, Err(ExecError::Denied(Denial::ApprovalMismatch))),
        "{r:?}"
    );
    // Start properly, stop, then the approval expires before the resume.
    let ctl = Control {
        after: Some(Stage::Claimed),
        ..Default::default()
    };
    let r = rt1
        .run_step(
            &s,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &ctl,
        )
        .unwrap();
    assert_eq!(
        r,
        Outcome::Stopped {
            after: Stage::Claimed
        }
    );
    let r = rt1.run_step(
        &s,
        &mut worker("docs/a.txt", Scenario::Success),
        Some(&stale),
        &Control::default(),
    );
    assert!(
        matches!(r, Err(ExecError::Denied(Denial::ApprovalMismatch))),
        "resumed: {r:?}"
    );
    clk.store(2_000, std::sync::atomic::Ordering::SeqCst);
    let r = rt1.run_step(
        &s,
        &mut worker("docs/a.txt", Scenario::Success),
        Some(&approval),
        &Control::default(),
    );
    assert!(
        matches!(r, Err(ExecError::Denied(Denial::Expired))),
        "resumed: {r:?}"
    );
    assert_eq!(
        rt1.integration_tip().unwrap(),
        git(&fx.root, &["rev-parse", "main"])
    );
}

#[test]
fn results_that_pass_alone_but_break_together_are_caught_by_the_queue() {
    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 7, 9_999, clock());
    // Each step accepts only while docs/ holds exactly its own file.
    let a = StepSpec {
        id: "A".into(),
        paths: vec!["docs".into()],
        acceptance: "test $(ls docs | wc -l) -eq 1".into(),
    };
    let b = StepSpec {
        id: "B".into(),
        paths: vec!["docs".into()],
        acceptance: "test $(ls docs | wc -l) -eq 1".into(),
    };
    // Both worktrees start from the same tip, then finish concurrently (stopped before landing).
    let ctl = Control {
        after: Some(Stage::Verified),
        ..Default::default()
    };
    for (st, f) in [(&a, "docs/a.txt"), (&b, "docs/b.txt")] {
        let r = rt
            .run_step(st, &mut worker(f, Scenario::Success), Some(&approval), &ctl)
            .unwrap();
        assert_eq!(
            r,
            Outcome::Stopped {
                after: Stage::Verified
            }
        );
    }
    let ra = rt
        .run_step(
            &a,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    assert!(matches!(ra, Outcome::Done { .. }), "{ra:?}");
    let rb = rt
        .run_step(
            &b,
            &mut worker("docs/b.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    let Outcome::Failed { reason } = rb else {
        panic!("{rb:?}")
    };
    assert!(
        reason.contains("queue") && reason.contains("test FAIL"),
        "{reason}"
    );
    assert_eq!(
        git(&fx.root, &["ls-tree", "--name-only", INTEGRATION, "docs/"]),
        "docs/a.txt"
    );
}

#[test]
fn nothing_in_the_repository_changes_before_approval_is_checked() {
    let fx = fixture();
    let (mut rt, _approval) = rt(&fx, 7, 9_999, clock());
    let s = step("S1", "docs/a.txt");
    let err = rt.run_step(
        &s,
        &mut worker("docs/a.txt", Scenario::Success),
        None,
        &Control::default(),
    );
    assert!(matches!(err, Err(ExecError::Denied(_))), "{err:?}");
    let branches = git(&fx.root, &["branch", "--list", "knobler/*"]);
    assert!(branches.is_empty(), "{branches}");
    let exclude = fx.root.join(".git/info/exclude");
    assert!(
        !fs::read_to_string(exclude)
            .unwrap_or_default()
            .contains(".knobler")
    );
}

#[test]
fn used_budget_survives_a_restart() {
    let fx = fixture();
    let scope = plan_scope(&fx.root, "p1", [8; 32], 1, 9_999).unwrap();
    let approval = Approval::from_owner_approval(&scope);
    let open = |scope| {
        Runtime::with_provider(
            &fx.root,
            &fx.state,
            "p1",
            scope,
            Box::new(|| NOW),
            Plain::default(),
        )
        .unwrap()
    };
    let mut rt1 = open(scope.clone());
    let s1 = step("S1", "docs/a.txt");
    let out = rt1
        .run_step(
            &s1,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    assert!(matches!(out, Outcome::Done { .. }), "{out:?}");
    drop(rt1);
    let mut rt2 = open(scope);
    let s2 = step("S2", "docs/b.txt");
    let err = rt2.run_step(
        &s2,
        &mut worker("docs/b.txt", Scenario::Success),
        Some(&approval),
        &Control::default(),
    );
    assert!(
        matches!(err, Err(ExecError::Denied(Denial::Budget))),
        "{err:?}"
    );
}

#[test]
fn a_landed_step_reports_its_own_commit_when_resumed_later() {
    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 9, 9_999, clock());
    let s1 = step("S1", "docs/a.txt");
    let first = rt
        .run_step(
            &s1,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    let s2 = step("S2", "docs/b.txt");
    rt.run_step(
        &s2,
        &mut worker("docs/b.txt", Scenario::Success),
        Some(&approval),
        &Control::default(),
    )
    .unwrap();
    let again = rt
        .run_step(
            &s1,
            &mut worker("docs/a.txt", Scenario::Success),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    assert_eq!(first, again);
}

#[test]
fn a_provider_the_plan_does_not_grant_is_denied() {
    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 10, 9_999, clock());
    struct Other;
    impl knoblerd::exec::Worker for Other {
        fn provider(&self) -> &str {
            "rogue"
        }
        fn plan(&mut self, _: &StepSpec) -> knoblerd::exec::WorkerPlan {
            knoblerd::exec::WorkerPlan {
                script: ":".into(),
                claims_success: true,
                extra_effects: BTreeSet::new(),
            }
        }
    }
    let err = rt.run_step(
        &step("S1", "docs/a.txt"),
        &mut Other,
        Some(&approval),
        &Control::default(),
    );
    assert!(matches!(err, Err(ExecError::Denied(_))), "{err:?}");
}

#[test]
fn budget_is_isolated_per_plan_digest() {
    let fx = fixture();
    let open = |digest: u8| {
        let scope = plan_scope(&fx.root, "p1", [digest; 32], 1, 9_999).unwrap();
        let approval = Approval::from_owner_approval(&scope);
        let rt = Runtime::with_provider(
            &fx.root,
            &fx.state,
            "p1",
            scope,
            Box::new(|| NOW),
            Plain::default(),
        )
        .unwrap();
        (rt, approval)
    };
    let (mut rt_a, ap_a) = open(11);
    let out_a = rt_a
        .run_step(
            &step("S1", "docs/plan_a.txt"),
            &mut worker("docs/plan_a.txt", Scenario::Success),
            Some(&ap_a),
            &Control::default(),
        )
        .unwrap();
    assert!(matches!(out_a, Outcome::Done { .. }), "{out_a:?}");

    // An unrelated plan on the same state directory gets its own budget.
    let (mut rt_b, ap_b) = open(12);
    let out_b = rt_b
        .run_step(
            &step("S1", "docs/plan_b.txt"),
            &mut worker("docs/plan_b.txt", Scenario::Success),
            Some(&ap_b),
            &Control::default(),
        )
        .unwrap();
    assert!(matches!(out_b, Outcome::Done { .. }), "{out_b:?}");

    // Plan B's own budget is now exhausted; Plan A's persisted budget is also still exhausted.
    let err_b = rt_b.run_step(
        &step("S2", "docs/plan_b2.txt"),
        &mut worker("docs/plan_b2.txt", Scenario::Success),
        Some(&ap_b),
        &Control::default(),
    );
    assert!(
        matches!(err_b, Err(ExecError::Denied(Denial::Budget))),
        "{err_b:?}"
    );
    drop(rt_a);
    let (mut rt_a_reopened, ap_a_reopened) = open(11);
    let err_a = rt_a_reopened.run_step(
        &step("S2", "docs/plan_a2.txt"),
        &mut worker("docs/plan_a2.txt", Scenario::Success),
        Some(&ap_a_reopened),
        &Control::default(),
    );
    assert!(
        matches!(err_a, Err(ExecError::Denied(Denial::Budget))),
        "{err_a:?}"
    );
}

#[test]
fn run_sim_steps_fails_closed_without_approved_paths() {
    let fx = fixture();
    let (mut rt, _) = rt(&fx, 13, 9_999, clock());
    let base = rt.integration_tip().unwrap();

    let empty = run_sim_steps(&mut rt, &[("S1".into(), vec![])], &Control::default());
    assert!(
        matches!(empty, Err(ExecError::Denied(Denial::Scope))),
        "{empty:?}"
    );
    let escape = run_sim_steps(
        &mut rt,
        &[("S1".into(), vec!["../outside".into()])],
        &Control::default(),
    );
    assert!(
        matches!(escape, Err(ExecError::Denied(Denial::Scope))),
        "{escape:?}"
    );
    assert_eq!(rt.integration_tip().unwrap(), base);

    let ok = run_sim_steps(
        &mut rt,
        &[("S1".into(), vec!["work/S1/x".into()])],
        &Control::default(),
    )
    .unwrap();
    assert!(matches!(ok.as_slice(), [(id, Outcome::Done { .. })] if id == "S1"));
    let tree = git(&fx.root, &["ls-tree", "-r", "--name-only", INTEGRATION]);
    assert!(tree.lines().any(|l| l == "work/S1/x/S1.txt"), "{tree}");
    assert!(!tree.lines().any(|l| l == "docs/S1.txt"), "{tree}");
}

#[test]
fn stdout_redirected_confinement_refusal_is_denied_and_logged() {
    use std::os::unix::fs::PermissionsExt;

    let fx = fixture();
    let (mut rt, approval) = rt(&fx, 14, 9_999, clock());
    let base = rt.integration_tip().unwrap();
    let ro = fx.outside.join("ro");
    fs::create_dir_all(&ro).unwrap();
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).unwrap();
    let target = ro.join("escape.txt");

    struct RedirectsToStdout(PathBuf);
    impl knoblerd::exec::Worker for RedirectsToStdout {
        fn provider(&self) -> &str {
            "sim"
        }
        fn plan(&mut self, _: &StepSpec) -> knoblerd::exec::WorkerPlan {
            let t = self.0.to_string_lossy().replace('\'', "'\\''");
            knoblerd::exec::WorkerPlan {
                script: format!(
                    "mkdir -p 'docs' && printf '%s\\n' 'ok' > 'docs/a.txt' && (printf x > '{t}') 2>&1 || true"
                ),
                claims_success: true,
                extra_effects: BTreeSet::new(),
            }
        }
    }

    let out = rt
        .run_step(
            &step("S1", "docs/a.txt"),
            &mut RedirectsToStdout(target.clone()),
            Some(&approval),
            &Control::default(),
        )
        .unwrap();
    // Restore write permission so TempDir cleans up cleanly.
    let _ = fs::set_permissions(&ro, fs::Permissions::from_mode(0o755));

    assert!(matches!(out, Outcome::Failed { .. }), "{out:?}");
    assert_eq!(rt.integration_tip().unwrap(), base);
    assert!(!target.exists());
    let log = rt.log_text();
    assert!(log.contains("sandbox.write_denied"), "{log}");
    assert!(log.contains("Permission denied"), "{log}");
}

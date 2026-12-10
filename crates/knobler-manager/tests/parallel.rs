//! ORC-03 and ORC-04. Two scoped specialists, the merge queue, and a provider handoff.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use knobler_manager::manager::Dispatch;
use knobler_manager::orchestrate::{
    Assignment, ExecCtx, HistoryEvent, Orchestrator, Report, RunError, ScopedGrant, Spec,
    Specialist, StepStatus, WorkerDone,
};
use knobler_manager::plan::{Acceptance, Boundary, Budget, Plan, Step};
use knobler_manager::queue::{GatePhase, GateRunner};
use knobler_manager::tree::FileTree;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("knobler-t15-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn step(id: &str, paths: &[&str], depends_on: &[&str]) -> Step {
    Step {
        id: id.into(),
        title: format!("צעד {id}"),
        specialist: format!("SPEC-{id}"),
        depends_on: depends_on.iter().map(|d| (*d).to_string()).collect(),
        paths: paths.iter().map(|p| (*p).to_string()).collect(),
        acceptance: Acceptance::Command(format!("check {id}")),
        evidence: format!("evidence/{id}/REPORT.md"),
    }
}

fn plan(steps: Vec<Step>) -> Plan {
    Plan {
        revision: 1,
        goal: "שני מומחים במקביל".into(),
        executor: "claude:sonnet".into(),
        boundary: Boundary {
            write_paths: vec!["work/**".into()],
            network: false,
        },
        steps,
        budget: Budget {
            usd_cents: 0,
            max_sessions: 4,
            max_minutes: 30,
        },
    }
}

fn dispatch_for(plan: &Plan) -> Dispatch {
    Dispatch {
        executor: plan.executor.clone(),
        revision: plan.revision,
        digest: plan.digest(),
        steps: plan.steps.iter().map(|s| s.id.clone()).collect(),
        gates: plan.gates(),
    }
}

fn spec(root: &Path, base: FileTree, assignments: Vec<Assignment>) -> Spec {
    Spec {
        harness_manifest_digest: knobler_manager::sha256_hex(b"t15-harness"),
        eligible_providers: vec!["claude".into(), "codex".into()],
        assignments,
        work_root: root.to_path_buf(),
        base,
    }
}

fn assign(step: &str, provider: &str) -> Assignment {
    Assignment {
        step: step.into(),
        provider: provider.into(),
        executor: format!("{provider}:default"),
    }
}

fn wait_peer(pair: &Arc<(Mutex<usize>, Condvar)>) -> Result<(), RunError> {
    let (lock, cv) = &**pair;
    let mut count = lock.lock().unwrap();
    *count += 1;
    if *count >= 2 {
        cv.notify_all();
        return Ok(());
    }
    let (_count, timeout) = cv.wait_timeout(count, Duration::from_secs(5)).unwrap();
    if timeout.timed_out() {
        Err(RunError::Worker("לא רץ במקביל.".into()))
    } else {
        Ok(())
    }
}

struct Peer {
    provider: String,
    peer: Arc<(Mutex<usize>, Condvar)>,
    writes: Vec<(String, String)>,
    before_wait: Vec<(String, String)>,
    probe: Option<String>,
    saw_probe: Arc<Mutex<Option<bool>>>,
    root: Arc<Mutex<Option<PathBuf>>>,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl Specialist for Peer {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        *self.root.lock().unwrap() = Some(ctx.work_root().to_path_buf());
        for (path, content) in &self.before_wait {
            ctx.write(path, content)?;
        }
        wait_peer(&self.peer)?;
        if let Some(path) = &self.probe {
            *self.saw_probe.lock().unwrap() = Some(ctx.read(path).is_ok());
        }
        for (path, content) in &self.writes {
            ctx.write(path, content)?;
        }
        Ok(WorkerDone { transfer_to: None })
    }
}

struct Shot {
    phase: GatePhase,
    step: String,
    api: String,
    caller_b: Option<String>,
    ok: bool,
}

struct Callers {
    shots: Mutex<Vec<Shot>>,
}

impl GateRunner for Callers {
    fn rerun(&self, phase: GatePhase, step: &Step, tree: &FileTree) -> Result<(), String> {
        let api = tree.get("work/api").cloned().unwrap_or_default();
        let caller_b = tree.get("work/caller_b").cloned();
        let mut bad = vec![];
        for (path, content) in tree {
            let name = path.rsplit('/').next().unwrap_or(path);
            if name.starts_with("caller_") && content != &api {
                bad.push(path.clone());
            }
        }
        let ok = bad.is_empty();
        self.shots.lock().unwrap().push(Shot {
            phase,
            step: step.id.clone(),
            api,
            caller_b,
            ok,
        });
        if ok {
            Ok(())
        } else {
            Err(format!("mismatch {}", bad.join(",")))
        }
    }
}

struct OkGate {
    phases: Mutex<Vec<(GatePhase, String)>>,
}

impl GateRunner for OkGate {
    fn rerun(&self, phase: GatePhase, step: &Step, _tree: &FileTree) -> Result<(), String> {
        self.phases.lock().unwrap().push((phase, step.id.clone()));
        Ok(())
    }
}

struct FailGate;

impl GateRunner for FailGate {
    fn rerun(&self, _phase: GatePhase, _step: &Step, _tree: &FileTree) -> Result<(), String> {
        Err("השער נכשל".into())
    }
}

fn providers_started(report: &Report, step: &str) -> Vec<String> {
    report
        .log
        .iter()
        .filter(|line| line.step == step && line.event == "started")
        .map(|line| line.provider.clone())
        .collect()
}

fn assert_log_names_providers(report: &Report) {
    let text = report.log_text();
    assert!(text.lines().all(|line| line.contains("provider=")));
    assert!(report.log.iter().all(|line| !line.provider.is_empty()));
    for line in &report.log {
        assert!(
            line.render()
                .contains(&format!("provider={}", line.provider))
        );
    }
}

#[test]
fn orc03_parallel_specialists_log_the_provider_and_use_separate_worktrees() {
    let root = scratch("parallel");
    let approved = plan(vec![
        step("A", &["work/only_a", "work/marker_a"], &[]),
        step("B", &["work/only_b"], &[]),
    ]);
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(
            &root,
            FileTree::new(),
            vec![assign("A", "claude"), assign("B", "codex")],
        ),
    )
    .unwrap();
    let peer = Arc::new((Mutex::new(0usize), Condvar::new()));
    let saw_a = Arc::new(Mutex::new(None));
    let root_a = Arc::new(Mutex::new(None));
    let root_b = Arc::new(Mutex::new(None));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    orch.bind(Box::new(Peer {
        provider: "claude".into(),
        peer: Arc::clone(&peer),
        writes: vec![("work/only_a".into(), "a".into())],
        before_wait: vec![("work/marker_a".into(), "from-a".into())],
        probe: None,
        saw_probe: Arc::new(Mutex::new(None)),
        root: Arc::clone(&root_a),
        calls: Arc::clone(&calls),
    }));
    orch.bind(Box::new(Peer {
        provider: "codex".into(),
        peer: Arc::clone(&peer),
        writes: vec![("work/only_b".into(), "b".into())],
        before_wait: vec![],
        probe: Some("work/marker_a".into()),
        saw_probe: Arc::clone(&saw_a),
        root: Arc::clone(&root_b),
        calls: Arc::clone(&calls),
    }));
    let gate = OkGate {
        phases: Mutex::new(vec![]),
    };
    let report = orch.run(&gate).unwrap();
    assert_log_names_providers(&report);
    assert_eq!(providers_started(&report, "A"), vec!["claude".to_string()]);
    assert_eq!(providers_started(&report, "B"), vec!["codex".to_string()]);
    assert!(report.max_in_flight >= 2, "log:\n{}", report.log_text());
    assert_eq!(report.steps["A"].status, StepStatus::Done);
    assert_eq!(report.steps["B"].status, StepStatus::Done);
    assert_eq!(saw_a.lock().unwrap().as_ref(), Some(&false));
    let path_a = root_a.lock().unwrap().clone().unwrap();
    let path_b = root_b.lock().unwrap().clone().unwrap();
    assert_ne!(path_a, path_b);
    assert!(!path_a.starts_with(&path_b) && !path_b.starts_with(&path_a));
    assert_eq!(
        report.steps["A"].grant.as_ref().map(grant_paths),
        Some(vec!["work/only_a".to_string(), "work/marker_a".to_string()])
    );
    assert_ne!(
        report.steps["A"].grant.as_ref().map(grant_paths),
        Some(vec!["work/**".to_string()])
    );
    assert_eq!(
        report.steps["A"].grant.as_ref().map(|g| g.network),
        Some(false)
    );
    assert_eq!(
        report.integration.get("work/only_a").map(String::as_str),
        Some("a")
    );
    assert_eq!(
        report.integration.get("work/only_b").map(String::as_str),
        Some("b")
    );
    let phases = gate.phases.lock().unwrap().clone();
    assert!(phases.contains(&(GatePhase::Alone, "A".into())));
    assert!(phases.contains(&(GatePhase::Queue, "A".into())));
    assert!(phases.contains(&(GatePhase::Queue, "B".into())));
    let _ = std::fs::remove_dir_all(&root);
}

fn grant_paths(grant: &ScopedGrant) -> Vec<String> {
    grant.write_paths.clone()
}

#[test]
fn orc03_overlapping_scopes_are_serialized_onto_the_updated_branch() {
    let root = scratch("overlap");
    let approved = plan(vec![
        step("A", &["work/shared/file"], &[]),
        step("B", &["work/shared/file"], &[]),
    ]);
    let mut base = FileTree::new();
    base.insert("work/shared/file".into(), "base".into());
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(
            &root,
            base,
            vec![assign("A", "claude"), assign("B", "codex")],
        ),
    )
    .unwrap();
    orch.bind(Box::new(WriteOne {
        provider: "claude".into(),
        path: "work/shared/file".into(),
        content: "from-a".into(),
        read_first: false,
        calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
    }));
    orch.bind(Box::new(WriteOne {
        provider: "codex".into(),
        path: "work/shared/file".into(),
        content: "unused".into(),
        read_first: true,
        calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
    }));
    let report = orch
        .run(&OkGate {
            phases: Mutex::new(vec![]),
        })
        .unwrap();
    assert_eq!(report.max_in_flight, 1, "log:\n{}", report.log_text());
    assert!(report.log.iter().any(|line| {
        line.step == "B" && line.event == "serialized" && line.detail.contains("overlaps A")
    }));
    let wave_a = report
        .log
        .iter()
        .find(|line| line.step == "A" && line.event == "started")
        .unwrap()
        .wave;
    let wave_b = report
        .log
        .iter()
        .find(|line| line.step == "B" && line.event == "started")
        .unwrap()
        .wave;
    assert!(wave_b > wave_a);
    assert_eq!(
        report
            .integration
            .get("work/shared/file")
            .map(String::as_str),
        Some("saw:from-a")
    );
    assert_eq!(report.steps["A"].status, StepStatus::Done);
    assert_eq!(report.steps["B"].status, StepStatus::Done);
    assert_eq!(providers_started(&report, "A"), vec!["claude".to_string()]);
    assert_eq!(providers_started(&report, "B"), vec!["codex".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

struct WriteOne {
    provider: String,
    path: String,
    content: String,
    read_first: bool,
    calls: Arc<std::sync::atomic::AtomicUsize>,
}

impl Specialist for WriteOne {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.read_first {
            let current = ctx.read(&self.path)?;
            ctx.write(&self.path, &format!("saw:{current}"))?;
        } else {
            ctx.write(&self.path, &self.content)?;
        }
        Ok(WorkerDone { transfer_to: None })
    }
}

#[test]
fn orc03_queue_catches_results_that_pass_alone_and_break_together() {
    let root = scratch("break");
    let approved = plan(vec![
        step("A", &["work/api", "work/caller_a"], &[]),
        step("B", &["work/caller_b"], &[]),
    ]);
    let mut base = FileTree::new();
    base.insert("work/api".into(), "v1".into());
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(
            &root,
            base,
            vec![assign("A", "claude"), assign("B", "codex")],
        ),
    )
    .unwrap();
    let peer = Arc::new((Mutex::new(0usize), Condvar::new()));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    orch.bind(Box::new(Peer {
        provider: "claude".into(),
        peer: Arc::clone(&peer),
        writes: vec![
            ("work/api".into(), "v2".into()),
            ("work/caller_a".into(), "v2".into()),
        ],
        before_wait: vec![],
        probe: None,
        saw_probe: Arc::new(Mutex::new(None)),
        root: Arc::new(Mutex::new(None)),
        calls: Arc::clone(&calls),
    }));
    orch.bind(Box::new(Peer {
        provider: "codex".into(),
        peer,
        writes: vec![("work/caller_b".into(), "v1".into())],
        before_wait: vec![],
        probe: None,
        saw_probe: Arc::new(Mutex::new(None)),
        root: Arc::new(Mutex::new(None)),
        calls,
    }));
    let gate = Callers {
        shots: Mutex::new(vec![]),
    };
    let report = orch.run(&gate).unwrap();
    assert_log_names_providers(&report);
    assert_eq!(providers_started(&report, "A"), vec!["claude".to_string()]);
    assert_eq!(providers_started(&report, "B"), vec!["codex".to_string()]);
    assert!(report.max_in_flight >= 2);
    let shots = gate.shots.lock().unwrap();
    assert!(shots.iter().any(|s| {
        s.step == "B"
            && s.phase == GatePhase::Alone
            && s.ok
            && s.api == "v1"
            && s.caller_b.as_deref() == Some("v1")
    }));
    assert!(
        shots
            .iter()
            .any(|s| { s.step == "A" && s.phase == GatePhase::Alone && s.ok && s.api == "v2" })
    );
    assert!(shots.iter().any(|s| {
        s.step == "B"
            && s.phase == GatePhase::Queue
            && !s.ok
            && s.api == "v2"
            && s.caller_b.as_deref() == Some("v1")
    }));
    assert_eq!(report.steps["A"].status, StepStatus::Done);
    assert_eq!(report.steps["B"].status, StepStatus::Rejected);
    assert_eq!(
        report.integration.get("work/api").map(String::as_str),
        Some("v2")
    );
    assert_eq!(
        report.integration.get("work/caller_a").map(String::as_str),
        Some("v2")
    );
    assert!(!report.integration.contains_key("work/caller_b"));
    let rebased = report
        .log
        .iter()
        .find(|line| line.step == "B" && line.event == "rebased")
        .unwrap();
    assert!(rebased.detail.contains("from=1") && rebased.detail.contains("onto=2"));
    assert!(
        report.log.iter().any(|line| {
            line.step == "B" && line.event == "gate-fail" && line.provider == "codex"
        })
    );
    assert!(
        report
            .log
            .iter()
            .all(|line| line.event != "landed" || line.step != "B")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn orc03_worker_ok_does_not_set_done_when_the_gate_fails() {
    let root = scratch("gate");
    let approved = plan(vec![step("A", &["work/a"], &[])]);
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(&root, FileTree::new(), vec![assign("A", "claude")]),
    )
    .unwrap();
    orch.bind(Box::new(WriteOne {
        provider: "claude".into(),
        path: "work/a".into(),
        content: "claimed".into(),
        read_first: false,
        calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
    }));
    let report = orch.run(&FailGate).unwrap();
    assert_eq!(report.steps["A"].status, StepStatus::Rejected);
    assert!(!report.integration.contains_key("work/a"));
    assert_eq!(providers_started(&report, "A"), vec!["claude".to_string()]);
    assert!(
        report
            .log
            .iter()
            .any(|line| line.event == "gate-fail" && line.provider == "claude")
    );
    assert!(report.log.iter().all(|line| line.event != "landed"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn orc03_ineligible_provider_is_denied_before_it_runs() {
    let root = scratch("deny");
    let approved = plan(vec![step("A", &["work/a"], &[])]);
    let mut spec = spec(&root, FileTree::new(), vec![assign("A", "router")]);
    spec.eligible_providers = vec!["claude".into()];
    let mut orch = Orchestrator::start(&dispatch_for(&approved), &approved, spec).unwrap();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    orch.bind(Box::new(WriteOne {
        provider: "router".into(),
        path: "work/a".into(),
        content: "no".into(),
        read_first: false,
        calls: Arc::clone(&calls),
    }));
    let report = orch
        .run(&OkGate {
            phases: Mutex::new(vec![]),
        })
        .unwrap();
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(report.steps["A"].status, StepStatus::Rejected);
    assert!(report.steps["A"].grant.is_none());
    let denied = report
        .log
        .iter()
        .find(|line| line.event == "denied")
        .unwrap();
    assert_eq!(denied.provider, "router");
    assert!(denied.detail.contains("אינו כשיר"));
    assert!(providers_started(&report, "A").is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn orc03_confinement_blocks_escape_and_paths_outside_the_grant() {
    let root = scratch("confine");
    let approved = plan(vec![step("A", &["work/note"], &[])]);
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(&root, FileTree::new(), vec![assign("A", "claude")]),
    )
    .unwrap();
    let saw = Arc::new(Mutex::new(Vec::new()));
    orch.bind(Box::new(ProbeWrites {
        provider: "claude".into(),
        saw: Arc::clone(&saw),
    }));
    let report = orch
        .run(&OkGate {
            phases: Mutex::new(vec![]),
        })
        .unwrap();
    assert_eq!(report.steps["A"].status, StepStatus::Rejected);
    let saw = saw.lock().unwrap().clone();
    assert!(saw.iter().any(|e| matches!(
        e,
        RunError::Confine(knobler_manager::confine::ConfineError::EscapesRoot { .. })
    )));
    assert!(saw.iter().any(|e| matches!(
        e,
        RunError::Confine(knobler_manager::confine::ConfineError::OutsideGrant { .. })
    )));
    assert!(
        report
            .log
            .iter()
            .any(|line| line.event == "confine-deny" && line.provider == "claude")
    );
    assert!(report.integration.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

struct ProbeWrites {
    provider: String,
    saw: Arc<Mutex<Vec<RunError>>>,
}

impl Specialist for ProbeWrites {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        if let Err(error) = ctx.write("../outside", "x") {
            self.saw.lock().unwrap().push(error);
        }
        if let Err(error) = ctx.write("work/other", "x") {
            self.saw.lock().unwrap().push(error);
        }
        Err(RunError::Worker("הכתיבה נחסמה.".into()))
    }
}

#[test]
fn orc03_rejected_dependency_blocks_the_next_step() {
    let root = scratch("deps");
    let approved = plan(vec![
        step("A", &["work/a"], &[]),
        step("B", &["work/b"], &["A"]),
    ]);
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(
            &root,
            FileTree::new(),
            vec![assign("A", "claude"), assign("B", "codex")],
        ),
    )
    .unwrap();
    let calls_b = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    orch.bind(Box::new(WriteOne {
        provider: "claude".into(),
        path: "work/a".into(),
        content: "a".into(),
        read_first: false,
        calls: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
    }));
    orch.bind(Box::new(WriteOne {
        provider: "codex".into(),
        path: "work/b".into(),
        content: "b".into(),
        read_first: false,
        calls: Arc::clone(&calls_b),
    }));
    let report = orch.run(&FailGate).unwrap();
    assert_eq!(report.steps["A"].status, StepStatus::Rejected);
    assert_eq!(report.steps["B"].status, StepStatus::Blocked);
    assert_eq!(calls_b.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(
        report
            .log
            .iter()
            .any(|line| line.step == "B" && line.event == "blocked" && line.provider == "codex")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn orc04_handoff_package_is_complete_and_history_shows_the_diff() {
    let root = scratch("handoff");
    let approved = plan(vec![step("S1", &["work/note"], &[])]);
    let digest = approved.digest();
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(&root, FileTree::new(), vec![assign("S1", "claude")]),
    )
    .unwrap();
    let saw_diff = Arc::new(Mutex::new(String::new()));
    orch.bind(Box::new(FirstHalf {
        provider: "claude".into(),
    }));
    orch.bind(Box::new(SecondHalf {
        provider: "codex".into(),
        saw_diff: Arc::clone(&saw_diff),
    }));
    let report = orch.run(&NoteGate).unwrap();
    assert_eq!(report.steps["S1"].status, StepStatus::Done);
    assert_log_names_providers(&report);
    assert_eq!(
        providers_started(&report, "S1"),
        vec!["claude".to_string(), "codex".to_string()]
    );
    let package = &report.steps["S1"].handoffs[0];
    assert!(
        package.incomplete().is_empty(),
        "{:?}",
        package.incomplete()
    );
    assert_eq!(package.plan_digest, digest);
    assert_eq!(package.approved_plan.digest(), digest);
    assert_eq!(package.approved_plan.revision, approved.revision);
    assert!(package.diff.contains("diff --git a/work/note"));
    assert!(package.diff.contains("חלקי"));
    assert_eq!(package.artifacts.len(), 1);
    assert_eq!(package.artifacts[0].path, "work/note");
    assert_eq!(
        package.artifacts[0].sha256,
        knobler_manager::sha256_hex("חלקי\n".as_bytes())
    );
    assert!(
        package
            .transcript
            .iter()
            .any(|entry| entry.provider == "claude" && entry.text.contains("התחלתי"))
    );
    assert!(
        package
            .transcript
            .iter()
            .any(|entry| entry.text == "[סודי]")
    );
    assert!(
        package
            .transcript
            .iter()
            .all(|entry| !entry.text.contains("supersecret"))
    );
    assert_eq!(package.receipts[0].provider, "claude");
    assert_eq!(package.receipts[0].plan_digest, digest);
    assert_eq!(
        package.receipts[0].harness_manifest_digest,
        package.harness_manifest_digest
    );
    assert_eq!(
        package.receipts[0].diff_digest,
        knobler_manager::sha256_hex(package.diff.as_bytes())
    );
    assert_eq!(package.open_questions, vec!["האם לצרף בדיקה?".to_string()]);
    assert_eq!(
        package.harness_manifest_digest,
        knobler_manager::sha256_hex(b"t15-harness")
    );
    let history = report.history("S1");
    assert!(
        history
            .iter()
            .any(|event| event.event == "started" && event.provider == "claude")
    );
    assert!(
        history
            .iter()
            .any(|event| event.event == "started" && event.provider == "codex")
    );
    let handoff = history
        .iter()
        .find(|event: &&HistoryEvent| event.event == "handoff")
        .unwrap();
    assert_eq!(handoff.provider, "claude");
    let diff = handoff.diff.clone().unwrap();
    assert!(diff.contains("חלקי"));
    assert_eq!(saw_diff.lock().unwrap().as_str(), package.diff);
    assert_eq!(
        report.integration.get("work/note").map(String::as_str),
        Some("חלקי\nסופי\n")
    );
    assert_eq!(
        report.steps["S1"].grant.as_ref().map(grant_paths),
        Some(vec!["work/note".to_string()])
    );
    let claude_root = report
        .log
        .iter()
        .find(|line| line.provider == "claude" && line.event == "started")
        .unwrap()
        .detail
        .clone();
    let codex_root = report
        .log
        .iter()
        .find(|line| line.provider == "codex" && line.event == "started")
        .unwrap()
        .detail
        .clone();
    assert_eq!(claude_root, codex_root);

    let mut forged = package.clone();
    forged.plan_digest = "0".repeat(64);
    assert!(forged.incomplete().contains(&"plan digest"));
    let _ = std::fs::remove_dir_all(&root);
}

struct NoteGate;

impl GateRunner for NoteGate {
    fn rerun(&self, _phase: GatePhase, _step: &Step, tree: &FileTree) -> Result<(), String> {
        match tree.get("work/note").map(String::as_str) {
            Some(text) if text.contains("חלקי") && text.contains("סופי") => Ok(()),
            _ => Err("ההערה אינה שלמה".into()),
        }
    }
}

struct FirstHalf {
    provider: String,
}

impl Specialist for FirstHalf {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        ctx.say("התחלתי את ההערה")?;
        ctx.say("api_key=supersecret")?;
        ctx.ask("האם לצרף בדיקה?")?;
        ctx.write("work/note", "חלקי\n")?;
        Ok(WorkerDone {
            transfer_to: Some("codex".into()),
        })
    }
}

struct SecondHalf {
    provider: String,
    saw_diff: Arc<Mutex<String>>,
}

impl Specialist for SecondHalf {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        let package = ctx
            .handoff()
            .ok_or_else(|| RunError::Worker("חבילת ההעברה חסרה.".into()))?;
        *self.saw_diff.lock().unwrap() = package.diff.clone();
        if !package.diff.contains("חלקי") {
            return Err(RunError::Worker("ההפרש אינו מראה את העבודה.".into()));
        }
        let current = ctx.read("work/note")?;
        ctx.write("work/note", &format!("{current}סופי\n"))?;
        ctx.say("סיימתי")?;
        Ok(WorkerDone { transfer_to: None })
    }
}

struct GrantWriter {
    provider: String,
}

impl Specialist for GrantWriter {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        let step = ctx.grant().step.clone();
        let paths = ctx.grant().write_paths.clone();
        for path in paths {
            ctx.write(&path, &step)?;
        }
        Ok(WorkerDone { transfer_to: None })
    }
}

#[test]
fn orc03_one_provider_is_serialized_across_disjoint_steps() {
    let root = scratch("busy");
    let approved = plan(vec![
        step("A", &["work/a"], &[]),
        step("B", &["work/b"], &[]),
    ]);
    let mut orch = Orchestrator::start(
        &dispatch_for(&approved),
        &approved,
        spec(
            &root,
            FileTree::new(),
            vec![assign("A", "claude"), assign("B", "claude")],
        ),
    )
    .unwrap();
    orch.bind(Box::new(GrantWriter {
        provider: "claude".into(),
    }));
    let report = orch
        .run(&OkGate {
            phases: Mutex::new(vec![]),
        })
        .unwrap();
    assert_eq!(report.max_in_flight, 1, "log:\n{}", report.log_text());
    assert!(report.log.iter().any(|line| {
        line.step == "B" && line.event == "serialized" && line.detail.contains("provider-busy")
    }));
    assert_eq!(report.steps["A"].status, StepStatus::Done);
    assert_eq!(report.steps["B"].status, StepStatus::Done);
    assert_eq!(
        report.integration.get("work/a").map(String::as_str),
        Some("A")
    );
    assert_eq!(
        report.integration.get("work/b").map(String::as_str),
        Some("B")
    );
    assert_eq!(providers_started(&report, "A"), vec!["claude".to_string()]);
    assert_eq!(providers_started(&report, "B"), vec!["claude".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn start_rejects_a_dispatch_whose_digest_does_not_match() {
    let approved = plan(vec![step("A", &["work/a"], &[])]);
    let mut dispatch = dispatch_for(&approved);
    dispatch.digest = "deadbeef".into();
    match Orchestrator::start(
        &dispatch,
        &approved,
        spec(Path::new("/tmp/unused-t15"), FileTree::new(), vec![]),
    ) {
        Err(error) => {
            assert_eq!(error, RunError::DigestMismatch);
            assert!(error.hebrew().contains("חתימת"));
        }
        Ok(_) => panic!("start accepted a mismatched digest"),
    }
}

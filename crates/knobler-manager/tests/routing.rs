//! ORC-04, ORC-10 and LRN-03: routing, cascade, race, mid-task switch and statistics, driven by
//! the sim provider.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use knobler_manager::confine::Worktree;
use knobler_manager::manager::Dispatch;
use knobler_manager::models::{self, Selection};
use knobler_manager::orchestrate::{
    Assignment, ExecCtx, Orchestrator, RunError, Spec, Specialist, StepStatus, WorkerDone,
};
use knobler_manager::plan::{Acceptance, Boundary, Budget, Plan, Step};
use knobler_manager::queue::{GatePhase, GateRunner};
use knobler_manager::routing::{
    self, Adequacy, AlternativeState, AttemptError, Attempter, Outcome, RaceError, Racer, Rules,
    StatRow, Stats, SwitchDecision, SwitchError, Tier, UtilityKind,
};
use knobler_manager::tree::FileTree;
use knobler_provider_sim::kcp::{
    GrantSet, ProviderEvent, ProviderTurn, QuotaStatus, SessionSpec, Value, Wire,
};
use knobler_provider_sim::{Scenario, SimProvider};
use knobler_providers::manifest::Manifest;

fn manifest(id: &str, vendor: &str, path: &str, evidence: &str, endpoint: &str) -> Manifest {
    Manifest::parse(&format!(
        r#"{{"id":"{id}","vendor":"{vendor}","binary":"sh","version_argv":["sh","-c","echo 1"],
 "transport":"headless-json","start_argv":["sh","-c","echo x","x","{{prompt}}"],"auth_modes":["none"],
 "billing":{{"path":"{path}","evidence":"{evidence}","evidence_at":"2026-12-06T00:00:00Z"}},
 "quota_signatures":[],"auth_signatures":[],"endpoints":["{endpoint}"],
 "model_deny_suffixes":["-cloud"]}}"#
    ))
    .unwrap()
}

fn fleet() -> Vec<Manifest> {
    vec![
        manifest("cheap", "alpha", "included", "plan", "api.anthropic.com"),
        manifest("strong", "beta", "included", "plan", "api.openai.com"),
        manifest("local", "ollama", "included", "own hardware", "127.0.0.1"),
        manifest("paid", "gamma", "metered", "api", "api.x.ai"),
        manifest("mystery", "delta", "unknown", "", "opencode.ai"),
    ]
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("knobler-t45-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn step(id: &str, family: &str) -> Step {
    Step {
        id: id.into(),
        title: format!("צעד {id}"),
        specialist: family.into(),
        depends_on: vec![],
        paths: vec![format!("work/{id}")],
        acceptance: Acceptance::Command(format!("check {id}")),
        evidence: format!("evidence/{id}/REPORT.md"),
    }
}

/// Run one sim turn and return its events and the artifact it left.
fn drive(scenario: Scenario, seed: u64) -> (Vec<ProviderEvent>, Option<String>) {
    let grants = GrantSet::decode(
        &Value::parse(
            r#"{"sandbox":{"read_roots":[],"write_roots":[],"network_destinations":[],
                "commands":[],"git_operations":[],"expires_at":"2026-12-06T01:00:00Z"}}"#,
        )
        .unwrap(),
    )
    .unwrap();
    let mut sim = SimProvider::new(scenario, seed);
    sim.start_session(SessionSpec {
        grants,
        provider: None,
        model: None,
        context_pack: None,
    })
    .unwrap();
    sim.send(ProviderTurn {
        content: "do the step".into(),
        context_pack: None,
    })
    .unwrap();
    sim.advance(Duration::from_secs(1));
    let events = sim.stream_events();
    let artifact = sim.artifact().map(|a| a.content.clone());
    (events, artifact)
}

fn quota_of(events: &[ProviderEvent]) -> Option<QuotaStatus> {
    events.iter().find_map(|e| e.quota.clone())
}

/// What a sim run leaves in the tree for `path`, or a quota error.
fn run_sim(scenario: Scenario, path: &str, base: &FileTree) -> Result<FileTree, AttemptError> {
    let (events, artifact) = drive(scenario, 7);
    if events.iter().any(|e| e.kind == "quota_exhausted") {
        return Err(AttemptError::Quota);
    }
    let mut tree = base.clone();
    if let Some(content) = artifact {
        tree.insert(path.to_string(), content);
    }
    Ok(tree)
}

struct WorkReady;

impl GateRunner for WorkReady {
    fn rerun(&self, _: GatePhase, step: &Step, tree: &FileTree) -> Result<(), String> {
        match tree.get(&step.paths[0]).map(String::as_str) {
            Some("ready") => Ok(()),
            other => Err(format!("{} is {other:?}", step.paths[0])),
        }
    }
}

/// Scenario per (adapter, step) and a count of the calls made.
struct SimAttempter {
    script: BTreeMap<(String, String), Scenario>,
    calls: Vec<(String, String)>,
}

impl SimAttempter {
    fn new(script: &[(&str, &str, Scenario)]) -> Self {
        Self {
            script: script
                .iter()
                .map(|(a, s, sc)| (((*a).to_string(), (*s).to_string()), *sc))
                .collect(),
            calls: vec![],
        }
    }
}

impl Attempter for SimAttempter {
    fn attempt(
        &mut self,
        selection: &Selection,
        step: &Step,
        base: &FileTree,
    ) -> Result<FileTree, AttemptError> {
        let key = (selection.adapter.clone(), step.id.clone());
        self.calls.push(key.clone());
        let scenario = *self
            .script
            .get(&key)
            .ok_or_else(|| AttemptError::Failed("no script".into()))?;
        run_sim(scenario, &step.paths[0], base)
    }
}

fn tiers(items: &[(&str, u32)]) -> Vec<Tier> {
    items
        .iter()
        .map(|(adapter, cost)| Tier {
            adapter: (*adapter).into(),
            model: None,
            cost: *cost,
        })
        .collect()
}

#[test]
fn rules_offer_only_eligible_rungs() {
    let rules = Rules {
        by_family: BTreeMap::from([(
            "COR".to_string(),
            tiers(&[
                ("paid", 1),
                ("cheap", 1),
                ("mystery", 2),
                ("strong", 5),
                ("ghost", 1),
            ]),
        )]),
        default: tiers(&[("strong", 5)]),
    };
    let ladder: Vec<_> = rules
        .ladder(&fleet(), "COR")
        .into_iter()
        .map(|r| r.selection.adapter)
        .collect();
    assert_eq!(
        ladder,
        ["cheap", "strong"],
        "metered, unknown and absent are dropped"
    );
    let other = rules.ladder(&fleet(), "UI");
    assert_eq!(other.len(), 1, "an unlisted family uses the default rule");

    let cloud = Rules {
        by_family: BTreeMap::new(),
        default: vec![Tier {
            adapter: "local".into(),
            model: Some("qwen-cloud".into()),
            cost: 0,
        }],
    };
    assert!(
        cloud.ladder(&fleet(), "COR").is_empty(),
        "a cloud tag leaves the free path"
    );
}

#[test]
fn orc10_cascade_lowers_quota_use_without_lowering_verified_completion() {
    let rules = Rules {
        by_family: BTreeMap::new(),
        default: tiers(&[("cheap", 1), ("strong", 5)]),
    };
    let strong_only = Rules {
        by_family: BTreeMap::new(),
        default: tiers(&[("strong", 5)]),
    };
    let steps: Vec<Step> = ["S1", "S2", "S3", "S4"]
        .iter()
        .map(|id| step(id, "COR"))
        .collect();
    // The cheap model drafts S1-S3 correctly and claims success falsely on S4.
    let mut script = vec![];
    for s in &steps {
        let cheap = if s.id == "S4" {
            Scenario::FalseSuccess
        } else {
            Scenario::Success
        };
        script.push(("cheap", s.id.as_str(), cheap));
        script.push(("strong", s.id.as_str(), Scenario::Success));
    }
    let run = |rules: &Rules| {
        let mut attempter = SimAttempter::new(&script);
        let mut verified = 0;
        let mut quota = 0;
        let mut escalated = vec![];
        for s in &steps {
            let ladder = rules.ladder(&fleet(), &s.specialist);
            let result = routing::cascade(&ladder, s, &FileTree::new(), &mut attempter, &WorkReady);
            quota += result.quota_units();
            if result.winner.is_some() {
                verified += 1;
            }
            if result.attempts.len() > 1 {
                escalated.push(s.id.clone());
                assert_eq!(
                    result.attempts[0].outcome,
                    Outcome::GateFail("work/S4 is Some(\"broken\")".into())
                );
            }
        }
        (verified, quota, escalated)
    };
    let (cascade_verified, cascade_quota, escalated) = run(&rules);
    let (base_verified, base_quota, _) = run(&strong_only);
    assert_eq!(cascade_verified, 4);
    assert_eq!(base_verified, 4, "same verified completion");
    assert_eq!(
        escalated,
        ["S4"],
        "the gate, not the model's claim, triggers escalation"
    );
    assert_eq!((cascade_quota, base_quota), (9, 20));
    assert!(cascade_quota < base_quota);
}

#[test]
fn quota_error_is_not_retried_and_moves_to_the_next_eligible_rung() {
    let rules = Rules {
        by_family: BTreeMap::new(),
        default: tiers(&[("cheap", 1), ("strong", 5)]),
    };
    let s = step("S1", "COR");
    let mut attempter = SimAttempter::new(&[
        ("cheap", "S1", Scenario::QuotaExhaustion),
        ("strong", "S1", Scenario::Success),
    ]);
    let ladder = rules.ladder(&fleet(), "COR");
    let result = routing::cascade(&ladder, &s, &FileTree::new(), &mut attempter, &WorkReady);
    assert_eq!(attempter.calls.len(), 2, "one call per adapter, no retry");
    assert_eq!(result.attempts[0].outcome, Outcome::Quota);
    assert_eq!(result.quota_units(), 5, "a refused attempt spends nothing");
    assert_eq!(result.winner.unwrap().0.adapter, "strong");

    // With every eligible rung exhausted there is no winner and no paid fallback.
    let mut dry = SimAttempter::new(&[
        ("cheap", "S1", Scenario::QuotaExhaustion),
        ("strong", "S1", Scenario::QuotaExhaustion),
    ]);
    let result = routing::cascade(&ladder, &s, &FileTree::new(), &mut dry, &WorkReady);
    assert!(result.winner.is_none());
    assert!(dry.calls.iter().all(|(a, _)| a != "paid" && a != "mystery"));
}

struct Contender {
    selection: Selection,
    scenario: Scenario,
    delay_ms: u64,
}

impl Racer for Contender {
    fn selection(&self) -> &Selection {
        &self.selection
    }

    fn run(&mut self, worktree: &mut Worktree, step: &Step) -> Result<(), AttemptError> {
        std::thread::sleep(Duration::from_millis(self.delay_ms));
        let tree = run_sim(self.scenario, &step.paths[0], &FileTree::new())?;
        for (path, content) in tree {
            worktree
                .write(&path, &content)
                .map_err(|e| AttemptError::Failed(e.hebrew()))?;
        }
        Ok(())
    }
}

fn contender(adapter: &str, scenario: Scenario, delay_ms: u64) -> Box<dyn Racer> {
    Box::new(Contender {
        selection: models::select(&fleet(), adapter, None).unwrap(),
        scenario,
        delay_ms,
    })
}

#[test]
fn orc10_a_race_yields_exactly_one_done_and_stores_the_others() {
    let root = scratch("race");
    let s = step("S1", "COR");
    let result = routing::race(
        &fleet(),
        &root,
        &s,
        &FileTree::new(),
        vec![
            contender("cheap", Scenario::FalseSuccess, 0),
            contender("strong", Scenario::Success, 120),
            contender("local", Scenario::Success, 400),
        ],
        &WorkReady,
    )
    .unwrap();
    let winner = result.done.expect("one result passes every gate");
    assert_eq!(
        winner.adapter, "strong",
        "the first finisher that passes wins"
    );
    assert_eq!(result.branch.landed, ["S1"], "exactly one DONE lands");
    assert_eq!(
        result.branch.files.get("work/S1").map(String::as_str),
        Some("ready")
    );
    assert_eq!(result.alternatives.len(), 2);
    let state = |adapter: &str| {
        result
            .alternatives
            .iter()
            .find(|a| a.adapter == adapter)
            .unwrap()
            .state
            .clone()
    };
    assert!(matches!(state("cheap"), AlternativeState::GateFail(_)));
    assert_eq!(state("local"), AlternativeState::LatePass);
    let kept = result
        .alternatives
        .iter()
        .find(|a| a.adapter == "local")
        .unwrap();
    assert!(
        kept.diff.contains("+++ b/work/S1"),
        "the alternative keeps its diff"
    );
    for adapter in ["cheap", "strong", "local"] {
        assert!(
            root.join(format!("race-S1-{adapter}")).is_dir(),
            "separate worktrees"
        );
    }

    // No contender passes: nothing is DONE.
    let none = routing::race(
        &fleet(),
        &scratch("race-none"),
        &s,
        &FileTree::new(),
        vec![
            contender("cheap", Scenario::FalseSuccess, 0),
            contender("strong", Scenario::QuotaExhaustion, 0),
        ],
        &WorkReady,
    )
    .unwrap();
    assert!(none.done.is_none() && none.branch.landed.is_empty());
    assert!(
        none.alternatives
            .iter()
            .any(|a| a.state == AlternativeState::Quota)
    );
}

#[test]
fn a_race_refuses_paid_unknown_or_duplicate_contenders() {
    let s = step("S1", "COR");
    let mut manifests = fleet();
    let run = |manifests: &[Manifest], contenders: Vec<Box<dyn Racer>>| {
        routing::race(
            manifests,
            &scratch("race-bad"),
            &s,
            &FileTree::new(),
            contenders,
            &WorkReady,
        )
        .map(|_| ())
    };
    // A selection made while the adapter was eligible is rechecked against the manifests.
    let before = contender("cheap", Scenario::Success, 0);
    manifests
        .iter_mut()
        .find(|m| m.id == "cheap")
        .unwrap()
        .billing
        .path = knobler_proto::BillingPath::Metered;
    assert_eq!(
        run(
            &manifests,
            vec![before, contender("strong", Scenario::Success, 0)]
        )
        .unwrap_err(),
        RaceError::Ineligible("cheap".into())
    );
    assert_eq!(
        run(&fleet(), vec![contender("cheap", Scenario::Success, 0)]).unwrap_err(),
        RaceError::TooFewContenders
    );
    assert_eq!(
        run(
            &fleet(),
            vec![
                contender("cheap", Scenario::Success, 0),
                contender("cheap", Scenario::Success, 0)
            ]
        )
        .unwrap_err(),
        RaceError::DuplicateAdapter("cheap".into())
    );
}

// ---- mid-task switch -----------------------------------------------------------------------

fn plan_of(steps: Vec<Step>) -> Plan {
    Plan {
        revision: 1,
        goal: "מעבר באמצע משימה".into(),
        executor: "cheap:default".into(),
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

/// Starts the step, runs out of quota on the sim provider, and lets routing pick the successor.
struct RunsDry {
    manifests: Vec<Manifest>,
    switched_to: Mutex<Option<SwitchDecision>>,
}

impl Specialist for RunsDry {
    fn provider(&self) -> &str {
        "cheap"
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        let path = ctx.grant().write_paths[0].clone();
        ctx.write(&path, "partial")?;
        ctx.say("מתחיל")?;
        let (events, _) = drive(Scenario::QuotaExhaustion, 3);
        let status = quota_of(&events).expect("quota event");
        let decision = routing::switch_on_quota(
            &self.manifests,
            "cheap",
            &[
                "cheap".to_string(),
                "paid".to_string(),
                "strong".to_string(),
            ],
            &status,
        )
        .unwrap();
        *self.switched_to.lock().unwrap() = Some(decision.clone());
        ctx.ask("האם להמשיך מהקובץ החלקי?")?;
        match decision {
            SwitchDecision::Switch { to, .. } => Ok(WorkerDone {
                transfer_to: Some(to),
            }),
            SwitchDecision::Pause { .. } => Err(RunError::Worker("מושהה".into())),
        }
    }
}

struct Resumes {
    saw_partial: AtomicUsize,
}

impl Specialist for Resumes {
    fn provider(&self) -> &str {
        "strong"
    }

    fn execute(&mut self, ctx: &mut ExecCtx<'_>) -> Result<WorkerDone, RunError> {
        let path = ctx.grant().write_paths[0].clone();
        let Some(package) = ctx.handoff() else {
            // A step assigned here from the start, with nothing handed over.
            ctx.write(&path, "own work")?;
            return Ok(WorkerDone { transfer_to: None });
        };
        assert!(package.diff.contains("partial"));
        if ctx.read(&path)? == "partial" {
            self.saw_partial.fetch_add(1, Ordering::SeqCst);
        }
        let (_, artifact) = drive(Scenario::Success, 4);
        ctx.write(&path, &artifact.unwrap())?;
        ctx.say("סיימתי")?;
        Ok(WorkerDone { transfer_to: None })
    }
}

fn harness_digest() -> String {
    knobler_manager::sha256_hex(b"compiled-harness-for-strong")
}

#[test]
fn orc04_switch_after_quota_preserves_plan_diff_and_receipts_and_records_statistics() {
    let manifests = fleet();
    let plan = plan_of(vec![step("S1", "COR"), step("S2", "COR")]);
    let spec = Spec {
        harness_manifest_digest: harness_digest(),
        eligible_providers: vec!["cheap".into(), "strong".into()],
        assignments: vec![
            Assignment {
                step: "S1".into(),
                provider: "cheap".into(),
                executor: "cheap:default".into(),
            },
            Assignment {
                step: "S2".into(),
                provider: "strong".into(),
                executor: "strong:default".into(),
            },
        ],
        work_root: scratch("switch"),
        base: FileTree::new(),
    };
    let mut orchestrator = Orchestrator::start(&dispatch_for(&plan), &plan, spec).unwrap();
    let dry = RunsDry {
        manifests: manifests.clone(),
        switched_to: Mutex::new(None),
    };
    orchestrator.bind(Box::new(dry));
    orchestrator.bind(Box::new(Resumes {
        saw_partial: AtomicUsize::new(0),
    }));

    // S2 has a gate-failing result so statistics must record a rejected row too.
    struct Gate;
    impl GateRunner for Gate {
        fn rerun(&self, _: GatePhase, step: &Step, tree: &FileTree) -> Result<(), String> {
            if step.id == "S2" {
                return Err("S2 fails its gate".into());
            }
            WorkReady.rerun(GatePhase::Alone, step, tree)
        }
    }
    let report = orchestrator.run(&Gate).unwrap();

    let record = &report.steps["S1"];
    assert_eq!(record.status, StepStatus::Done);
    assert_eq!(record.handoffs.len(), 1);
    let package = &record.handoffs[0];
    routing::verify_switch(package, &plan, &harness_digest()).unwrap();
    assert_eq!(package.approved_plan, plan, "plan preserved");
    assert!(package.diff.contains("+partial"), "diff preserved");
    assert_eq!(
        package.receipts[0].provider, "cheap",
        "receipt of the first provider"
    );
    assert_eq!(package.open_questions, ["האם להמשיך מהקובץ החלקי?"]);
    assert_eq!(
        report.integration.get("work/S1").map(String::as_str),
        Some("ready")
    );

    // Wrong harness or plan: the switch is refused.
    assert_eq!(
        routing::verify_switch(package, &plan, &knobler_manager::sha256_hex(b"other")),
        Err(SwitchError::HarnessMismatch)
    );
    let mut other = plan.clone();
    other.revision = 2;
    assert!(routing::verify_switch(package, &other, &harness_digest()).is_err());
    let mut broken = package.clone();
    broken.diff = "not a diff".into();
    assert!(matches!(
        routing::verify_switch(&broken, &plan, &harness_digest()),
        Err(SwitchError::Incomplete(_))
    ));

    // Statistics: a row for every step that ran to a verdict.
    let costs = BTreeMap::from([("cheap".to_string(), 1), ("strong".to_string(), 5)]);
    let rows = routing::rows_from_report(&plan, &report, &costs);
    assert_eq!(rows.len(), 2);
    let s1 = rows.iter().find(|r| r.step == "S1").unwrap();
    assert_eq!(s1.provider, "strong");
    assert_eq!(s1.family, "COR");
    assert!(s1.verified);
    assert_eq!(s1.failure_mode, "handoff");
    assert_eq!(s1.quota_units, 6, "both providers' attempts are counted");
    let s2 = rows.iter().find(|r| r.step == "S2").unwrap();
    assert!(!s2.verified);
    assert_eq!(s2.failure_mode, "gate-fail");
    assert!(s1.render().contains("verified=true"));
    let done = report
        .steps
        .values()
        .filter(|r| r.status == StepStatus::Done)
        .count();
    assert_eq!(rows.iter().filter(|r| r.verified).count(), done);
}

#[test]
fn switch_pauses_when_no_eligible_allowed_adapter_has_quota() {
    let status = QuotaStatus {
        window: Some("daily".into()),
        reset_at: Some("2026-12-07T00:00:00Z".into()),
        ..quota_of(&drive(Scenario::QuotaExhaustion, 1).0).unwrap()
    };
    // The owner allowed only paid and unknown adapters besides the exhausted one.
    let decision = routing::switch_on_quota(
        &fleet(),
        "cheap",
        &["cheap".into(), "paid".into(), "mystery".into()],
        &status,
    )
    .unwrap();
    assert_eq!(
        decision,
        SwitchDecision::Pause {
            window: Some("daily".into()),
            reset_at: Some("2026-12-07T00:00:00Z".into())
        }
    );
    assert!(routing::switch_on_quota(&fleet(), "ghost", &[], &status).is_none());
}

#[test]
fn critique_goes_to_a_different_family() {
    let reviewer = routing::reviewer_for(&fleet(), &models::Family::of_vendor("Alpha")).unwrap();
    assert_eq!(reviewer.adapter, "strong");
    assert_ne!(reviewer.family, models::Family::of_vendor("alpha"));
}

#[test]
fn utility_calls_go_local_only_where_measured_adequate() {
    let adequacy = Adequacy {
        measured: BTreeMap::from([
            (UtilityKind::Classification, 0.97),
            (UtilityKind::Summary, 0.62),
        ]),
        threshold: 0.9,
    };
    let local = routing::utility_route(&fleet(), UtilityKind::Classification, &adequacy).unwrap();
    assert_eq!(local.adapter, "local");
    assert!(routing::utility_route(&fleet(), UtilityKind::Summary, &adequacy).is_none());
    assert!(
        routing::utility_route(&fleet(), UtilityKind::Triage, &adequacy).is_none(),
        "an unmeasured kind is not routed locally"
    );
    let mut metered = fleet();
    metered
        .iter_mut()
        .find(|m| m.id == "local")
        .unwrap()
        .billing
        .path = knobler_proto::BillingPath::Metered;
    assert!(routing::utility_route(&metered, UtilityKind::Classification, &adequacy).is_none());
}

fn row(provider: &str, verified: bool) -> StatRow {
    StatRow {
        step: "S".into(),
        provider: provider.into(),
        family: "COR".into(),
        verified,
        attempts: 1,
        quota_units: 1,
        failure_mode: "-".into(),
    }
}

#[test]
fn lrn03_router_follows_verified_outcomes_or_stays_on_the_baseline() {
    let eligible = vec!["cheap".to_string(), "strong".to_string()];
    let mut stats = Stats::default();
    // Too few samples: stay on the baseline.
    stats.record([row("strong", true), row("strong", true)]);
    assert_eq!(
        routing::learned_choice(&stats, "COR", &eligible, "cheap", 4),
        "cheap"
    );
    // Enough samples and a strictly better rate: follow the data.
    stats.record([row("strong", true), row("strong", true)]);
    stats.record([
        row("cheap", true),
        row("cheap", false),
        row("cheap", false),
        row("cheap", true),
    ]);
    assert_eq!(
        routing::learned_choice(&stats, "COR", &eligible, "cheap", 4),
        "strong"
    );
    // An ineligible provider with a perfect record is never chosen.
    stats.record((0..8).map(|_| row("paid", true)));
    assert_eq!(
        routing::learned_choice(&stats, "COR", &eligible, "cheap", 4),
        "strong"
    );
    // A tie stays on the baseline.
    let mut tie = Stats::default();
    tie.record([row("cheap", true), row("strong", true)]);
    assert_eq!(
        routing::learned_choice(&tie, "COR", &eligible, "cheap", 1),
        "cheap"
    );
    // A family with no rows stays on the baseline.
    assert_eq!(
        routing::learned_choice(&stats, "UI", &eligible, "cheap", 1),
        "cheap"
    );
    // Exploration picks the least sampled provider among the eligible only.
    assert_eq!(
        routing::explore(&stats, "UI", &eligible).as_deref(),
        Some("cheap")
    );
    assert_eq!(
        routing::explore(&stats, "COR", &eligible).as_deref(),
        Some("cheap")
    );
    assert!(routing::explore(&stats, "COR", &[]).is_none());
}

#[test]
fn learned_choice_never_returns_an_ineligible_baseline() {
    let eligible = vec!["cheap".to_string(), "strong".to_string()];
    // The baseline is a metered adapter that must never be returned.
    let mut stats = Stats::default();
    stats.record([
        row("paid", true),
        row("paid", true),
        row("paid", true),
        row("paid", true),
    ]);
    stats.record([row("cheap", true), row("strong", false)]);
    // The ineligible baseline's perfect record is not enough: the best eligible wins.
    assert_eq!(
        routing::learned_choice(&stats, "COR", &eligible, "paid", 1),
        "cheap"
    );
    // With no eligible samples at all, the first eligible adapter is returned, not the baseline.
    let empty = Stats::default();
    assert_eq!(
        routing::learned_choice(&empty, "COR", &eligible, "paid", 1),
        "cheap"
    );
    // An eligible baseline is still honoured when nothing strictly beats it.
    assert_eq!(
        routing::learned_choice(&stats, "COR", &eligible, "cheap", 1),
        "cheap"
    );
}

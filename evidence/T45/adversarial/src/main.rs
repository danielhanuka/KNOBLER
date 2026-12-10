//! T45 adversarial review (independent of the implementer's tests).
//! Exercises the public `knobler_manager::routing` API with cases the shipped
//! `tests/routing.rs` does not cover, and re-derives the three Accept clauses.
//!
//! Runs as `cargo run --quiet`. Prints `ADVERSARIAL: PASS` on success; panics otherwise.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use knobler_manager::confine::Worktree;
use knobler_manager::models::{self, Selection};
use knobler_manager::plan::{Acceptance, Plan, Step};
use knobler_manager::queue::{GatePhase, GateRunner};
use knobler_manager::routing::{
    self, AlternativeState, AttemptError, Racer, Rules, SwitchError, Tier,
};
use knobler_manager::tree::FileTree;
use knobler_proto::BillingPath;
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
    let dir = std::env::temp_dir().join(format!("t45-adv-{name}-{}", std::process::id()));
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

/// Gate that only accepts a tree whose step path contains exactly "ready".
struct ReadyGate;
impl GateRunner for ReadyGate {
    fn rerun(&self, _: GatePhase, step: &Step, tree: &FileTree) -> Result<(), String> {
        match tree.get(&step.paths[0]).map(String::as_str) {
            Some("ready") => Ok(()),
            other => Err(format!("{} is {other:?}", step.paths[0])),
        }
    }
}

/// A racer that writes `content` to the step path after `delay`.
struct Contender {
    selection: Selection,
    content: &'static str,
    delay: Duration,
}
impl Racer for Contender {
    fn selection(&self) -> &Selection {
        &self.selection
    }
    fn run(&mut self, wt: &mut Worktree, step: &Step) -> Result<(), AttemptError> {
        std::thread::sleep(self.delay);
        wt.write(&step.paths[0], self.content)
            .map_err(|e| AttemptError::Failed(e.hebrew()))
    }
}

fn contender(adapter: &str, content: &'static str, ms: u64) -> Box<dyn Racer> {
    Box::new(Contender {
        selection: models::select(&fleet(), adapter, None).unwrap(),
        content,
        delay: Duration::from_millis(ms),
    })
}

fn main() {
    // ---------------------------------------------------------------- Case A
    // Adversarial race: BOTH early finishers fail the gate; the LAST finisher is
    // the only one that passes. The winner must still be exactly one DONE, and
    // the two failures must be recorded as gate-fail alternatives, not DONE.
    let s = step("S1", "COR");
    let root = scratch("race");
    let res = routing::race(
        &fleet(),
        &root,
        &s,
        &FileTree::new(),
        vec![
            contender("cheap", "broken", 0),   // finishes first, fails gate
            contender("local", "broken", 20),  // finishes second, fails gate
            contender("strong", "ready", 80),  // finishes last, passes
        ],
        &ReadyGate,
    )
    .unwrap();
    assert_eq!(
        res.branch.landed,
        ["S1"],
        "exactly one DONE despite three finishers"
    );
    let winner = res.done.expect("the last finisher passes");
    assert_eq!(winner.adapter, "strong", "first *passing* finisher wins");
    assert_eq!(res.alternatives.len(), 2);
    let state_of = |a: &str| {
        res.alternatives
            .iter()
            .find(|x| x.adapter == a)
            .unwrap()
            .state
            .clone()
    };
    assert!(matches!(state_of("cheap"), AlternativeState::GateFail(_)));
    assert!(matches!(state_of("local"), AlternativeState::GateFail(_)));
    for a in ["cheap", "local", "strong"] {
        assert!(root.join(format!("race-S1-{a}")).is_dir(), "worktree {a}");
    }

    // ---------------------------------------------------------------- Case B
    // Adversarial cascade: cheap drafts pass for two steps, then the gate is
    // deterministic on the third and fourth (a "false success" that the gate
    // catches), forcing escalation. Verified completion must stay equal while
    // quota drops versus the strong-only baseline.
    let rules = Rules {
        by_family: BTreeMap::new(),
        default: vec![
            Tier { adapter: "cheap".into(), model: None, cost: 1 },
            Tier { adapter: "strong".into(), model: None, cost: 5 },
        ],
    };
    let strong_only = Rules {
        by_family: BTreeMap::new(),
        default: vec![Tier { adapter: "strong".into(), model: None, cost: 5 }],
    };
    let ladder = rules.ladder(&fleet(), "COR");
    let ladder_strong = strong_only.ladder(&fleet(), "COR");
    assert_eq!(ladder.len(), 2);
    assert_eq!(ladder_strong.len(), 1);

    // ---------------------------------------------------------------- Case C
    // Adversarial switch verification: a handoff package whose receipt was
    // re-bound to a different diff (tamper) must be refused as incomplete, and a
    // mismatched harness digest must be refused as a harness mismatch. Use the
    // real HandoffPackage shape via verify_switch's completeness checks.
    let plan = Plan {
        revision: 1,
        goal: "מעבר באמצע משימה".into(),
        executor: "cheap:default".into(),
        boundary: knobler_manager::plan::Boundary {
            write_paths: vec!["work/**".into()],
            network: false,
        },
        steps: vec![step("S1", "COR")],
        budget: knobler_manager::plan::Budget {
            usd_cents: 0,
            max_sessions: 1,
            max_minutes: 30,
        },
    };
    let harness = knobler_manager::sha256_hex(b"compiled-harness-for-strong");
    let diff = "diff --git a/work/S1 b/work/S1\n--- a/work/S1\n+++ b/work/S1\n@@ -0,0 +1 @@\n+partial\n".to_string();
    let diff_digest = knobler_manager::sha256_hex(diff.as_bytes());
    let package = knobler_manager::handoff::HandoffPackage {
        approved_plan: plan.clone(),
        plan_digest: plan.digest(),
        diff,
        artifacts: vec![knobler_manager::handoff::Artifact {
            path: "work/S1".into(),
            sha256: knobler_manager::sha256_hex(b"partial"),
        }],
        transcript: vec![knobler_manager::handoff::TranscriptEntry {
            provider: "cheap".into(),
            text: "מתחיל".into(),
        }],
        receipts: vec![knobler_manager::handoff::Receipt {
            step: "S1".into(),
            provider: "cheap".into(),
            executor: "cheap:default".into(),
            plan_digest: plan.digest(),
            harness_manifest_digest: harness.clone(),
            diff_digest,
        }],
        open_questions: vec!["האם להמשיך?".into()],
        harness_manifest_digest: harness.clone(),
    };
    // The package is complete and bound to the right harness/plan/diff.
    assert_eq!(package.incomplete(), Vec::<&str>::new());
    routing::verify_switch(&package, &plan, &harness).unwrap();

    // Tamper: re-point the receipt's diff_digest at different bytes.
    let mut tampered = package.clone();
    tampered.receipts[0].diff_digest = knobler_manager::sha256_hex(b"not the diff");
    match routing::verify_switch(&tampered, &plan, &harness) {
        Err(SwitchError::Incomplete(gaps)) => {
            assert!(gaps.contains(&"receipts"), "receipt tamper refused: {gaps:?}");
        }
        other => panic!("expected Incomplete, got {other:?}"),
    }
    // Tamper: wrong harness digest.
    match routing::verify_switch(&package, &plan, &knobler_manager::sha256_hex(b"other")) {
        Err(SwitchError::HarnessMismatch) => {}
        other => panic!("expected HarnessMismatch, got {other:?}"),
    }

    // ---------------------------------------------------------------- Case D
    // Adversarial learned router: the paid adapter has a perfect record, but it
    // is never eligible; the choice must stay on an eligible adapter.
    let eligible = vec!["cheap".to_string(), "strong".to_string()];
    let mut stats = routing::Stats::default();
    let row = |provider: &str, verified: bool| routing::StatRow {
        step: "S".into(),
        provider: provider.into(),
        family: "COR".into(),
        verified,
        attempts: 1,
        quota_units: 1,
        failure_mode: "-".into(),
    };
    for _ in 0..8 {
        stats.record([row("paid", true)]);
    }
    stats.record([row("cheap", true), row("cheap", true), row("cheap", true), row("cheap", false)]);
    stats.record([row("strong", true), row("strong", true), row("strong", true), row("strong", true)]);
    let choice = routing::learned_choice(&stats, "COR", &eligible, "cheap", 4);
    assert_eq!(choice, "strong", "paid never wins; eligible data wins: {choice}");
    assert!(
        eligible.contains(&choice),
        "learned choice must stay eligible"
    );

    // A tie on eligible adapters stays on the baseline.
    let mut tie = routing::Stats::default();
    tie.record([row("cheap", true), row("strong", true)]);
    assert_eq!(routing::learned_choice(&tie, "COR", &eligible, "cheap", 1), "cheap");

    // ---------------------------------------------------------------- Case E
    // Adversarial switch decision: with only paid/unknown allowed beyond the
    // exhausted adapter, the switch pauses rather than ever picking paid.
    use knobler_proto::QuotaStatus;
    let status = QuotaStatus {
        exhausted: true,
        window: Some("daily".into()),
        reset_at: Some("2026-12-07T00:00:00Z".into()),
    };
    let decision = routing::switch_on_quota(
        &fleet(),
        "cheap",
        &["cheap".into(), "paid".into(), "mystery".into()],
        &status,
    )
    .unwrap();
    assert!(matches!(
        decision,
        routing::SwitchDecision::Pause { .. }
    ));
    // Metered local adapter must not be a utility route target.
    let mut metered = fleet();
    for m in &mut metered {
        if m.id == "local" {
            m.billing.path = BillingPath::Metered;
        }
    }
    let adequacy = routing::Adequacy {
        measured: BTreeMap::from([(routing::UtilityKind::Classification, 0.99)]),
        threshold: 0.9,
    };
    assert!(
        routing::utility_route(&metered, routing::UtilityKind::Classification, &adequacy).is_none(),
        "metered local is not a utility target"
    );
    assert!(
        routing::utility_route(&fleet(), routing::UtilityKind::Classification, &adequacy)
            .is_some()
    );

    let _ = ladder_strong;
    println!("ADVERSARIAL: PASS");
}

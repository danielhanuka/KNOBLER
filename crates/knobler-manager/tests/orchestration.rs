use knobler_manager::critique::Verdict;
use knobler_manager::manager::{Deviation, Error, Manager, Status};
use knobler_manager::models::{self, SelectError};
use knobler_manager::plan::{Acceptance, GateKind};
use knobler_manager::routines::{Objective, Routine, Scheduler};
use knobler_manager::sim::{SimCritic, SimPlanner};
use knobler_provider_sim::{Scenario, SimProvider};
use knobler_providers::manifest::Manifest;
use std::path::Path;

fn manifest(id: &str, vendor: &str, path: &str, evidence: &str) -> Manifest {
    Manifest::parse(&format!(
        r#"{{"id":"{id}","vendor":"{vendor}","binary":"sh","version_argv":["sh","-c","echo 1"],
 "transport":"headless-json","start_argv":["sh","-c","echo x","x","{{prompt}}"],"auth_modes":["none"],
 "billing":{{"path":"{path}","evidence":"{evidence}","evidence_at":"2026-12-06T00:00:00Z"}},
 "quota_signatures":[],"auth_signatures":[],"endpoints":["127.0.0.1"]}}"#
    ))
    .unwrap()
}

fn fleet() -> Vec<Manifest> {
    vec![
        manifest("claude", "anthropic", "included", "plan"),
        manifest("codex", "openai", "included", "plan"),
        manifest("router", "thirdparty", "metered", "api"),
        manifest("mystery", "acme", "unknown", ""),
    ]
}

const GOAL: &str = "לבנות מסך כניסה; להוסיף בדיקות\n- לבדוק במכשיר";

fn manager(weak: bool) -> Manager<SimPlanner, SimCritic> {
    let sel = models::select(&fleet(), "claude", Some("sonnet")).unwrap();
    let mut p = SimPlanner::new("anthropic");
    p.seed_weak_first_draft = weak;
    Manager::new(sel, p, SimCritic::new("openai")).unwrap()
}

fn tree_snapshot(dir: &Path) -> Vec<(String, usize)> {
    let mut v = vec![];
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        v.push((
            e.file_name().to_string_lossy().into(),
            e.metadata().unwrap().len() as usize,
        ));
    }
    v.sort();
    v
}

#[test]
fn orc01_owner_sees_exact_revision_and_worktree_is_unchanged_until_approval() {
    let dir = std::env::temp_dir().join(format!("knobler-t14-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("file.txt"), "original").unwrap();
    let before = tree_snapshot(&dir);

    let mut m = manager(false);
    let p = m.propose(GOAL).unwrap().clone();
    let shown = m.present().unwrap();
    assert!(shown.contains(&format!("גרסה {}", p.plan.revision)));
    assert!(
        shown.contains(&p.digest),
        "owner sees the digest of the exact revision"
    );
    assert!(shown.contains("ביקורת (openai)"));
    assert_eq!(p.plan.steps.len(), 3);
    assert!(p.plan.budget.usd_cents == 0 && !p.plan.boundary.write_paths.is_empty());

    // Before approval: dispatch refused, worktree untouched.
    assert_eq!(m.dispatch().unwrap_err(), Error::NotApproved);
    assert_eq!(tree_snapshot(&dir), before);
    assert_eq!(
        std::fs::read_to_string(dir.join("file.txt")).unwrap(),
        "original"
    );

    // Approval must name the revision and digest that were shown.
    assert_eq!(
        m.approve(p.plan.revision, "deadbeef").unwrap_err(),
        Error::DigestMismatch
    );
    assert_eq!(
        m.approve(p.plan.revision + 1, &p.digest).unwrap_err(),
        Error::Stale {
            current: p.plan.revision
        }
    );
    m.approve(p.plan.revision, &p.digest).unwrap();
    let d = m.dispatch().unwrap();
    assert_eq!(d.digest, p.digest);
    assert_eq!(d.steps, vec!["S1", "S2", "S3"]);
    assert_eq!(
        tree_snapshot(&dir),
        before,
        "the manager never writes a worktree"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn every_step_has_acceptance_and_gates_are_derived_from_it() {
    let mut m = manager(false);
    let p = m.propose(GOAL).unwrap();
    for s in &p.plan.steps {
        match &s.acceptance {
            Acceptance::Command(c) | Acceptance::ManualEvidence(c) => assert!(!c.is_empty()),
        }
    }
    let accept: Vec<_> = p
        .gates
        .iter()
        .filter(|g| g.name.starts_with("accept:"))
        .collect();
    assert_eq!(accept.len(), 3);
    assert!(matches!(accept[0].kind, GateKind::Command(_)));
    assert!(
        matches!(accept[2].kind, GateKind::Manual(_)),
        "device step carries a manual marker"
    );
    assert!(
        p.gates
            .iter()
            .any(|g| matches!(g.kind, GateKind::DiffScope(_)))
    );
}

#[test]
fn plan_validation_rejects_bad_plans() {
    use knobler_manager::plan::PlanError;
    let mut m = manager(false);
    let mut plan = m.propose(GOAL).unwrap().plan.clone();
    plan.validate().unwrap();
    let mut a = plan.clone();
    a.steps[0].depends_on = vec!["S3".into()];
    assert!(matches!(a.validate(), Err(PlanError::Cycle(_))));
    let mut b = plan.clone();
    b.steps[1].depends_on = vec!["nope".into()];
    assert!(matches!(
        b.validate(),
        Err(PlanError::UnknownDependency { .. })
    ));
    let mut c = plan.clone();
    c.steps[0].acceptance = Acceptance::Command("  ".into());
    assert!(matches!(c.validate(), Err(PlanError::EmptyAcceptance(_))));
    let mut d = plan.clone();
    d.steps[0].paths = vec!["/etc/passwd".into()];
    assert!(matches!(d.validate(), Err(PlanError::InvalidPath(_))));
    plan.budget.usd_cents = 1;
    assert!(matches!(plan.validate(), Err(PlanError::NonZeroBudget(1))));
}

#[test]
fn goal_intake_is_hebrew_aware() {
    use knobler_manager::intake::{Goal, IntakeError};
    let g = Goal::parse("\u{202b}  שלום עולם \u{202c}").unwrap();
    assert_eq!(g.text, "שלום עולם");
    assert!(g.hebrew);
    assert!(!Goal::parse("fix bug").unwrap().hebrew);
    assert_eq!(Goal::parse("  \u{200f} ").unwrap_err(), IntakeError::Empty);
    assert!(IntakeError::Empty.hebrew().contains("המטרה"));
    let mut m = manager(false);
    assert_eq!(
        m.propose("").unwrap_err(),
        Error::Intake(IntakeError::Empty)
    );
}

#[test]
fn orc02_selected_model_is_recorded_and_ineligible_adapters_are_not_offered() {
    let f = fleet();
    let names: Vec<_> = models::offered(&f).into_iter().map(|o| o.adapter).collect();
    assert_eq!(names, vec!["claude", "codex"]);
    let sel = models::select(&f, "codex", Some("gpt-x")).unwrap();
    assert_eq!(sel.executor, "codex:gpt-x");
    assert_eq!(
        models::select(&f, "router", None).unwrap_err(),
        SelectError::Ineligible("router".into())
    );
    assert_eq!(
        models::select(&f, "mystery", None).unwrap_err(),
        SelectError::Ineligible("mystery".into())
    );
    assert!(matches!(
        models::select(&f, "ghost", None),
        Err(SelectError::Unknown(_))
    ));
    assert!(
        SelectError::Ineligible("x".into())
            .hebrew()
            .contains("אינו כשיר")
    );

    let mut m = manager(false);
    let p = m.propose(GOAL).unwrap().clone();
    m.present().unwrap();
    m.approve(p.plan.revision, &p.digest).unwrap();
    assert_eq!(m.dispatch().unwrap().executor, "claude:sonnet");

    // Cascade routing picks the critic from a different family.
    let c = models::cascade_other_family(&f, &sel.family).unwrap();
    assert_eq!(c.adapter, "claude");
}

#[test]
fn sim_provider_is_an_eligible_included_executor() {
    let caps = SimProvider::new(Scenario::Success, 1).capabilities();
    knobler_providers::policy::gate_capabilities(&caps).unwrap();
    let mut fl = fleet();
    fl.push(manifest("sim", "sim", "included", "sim"));
    assert_eq!(
        models::select(&fl, "sim", None).unwrap().executor,
        "sim:default"
    );
}

#[test]
fn orc09_critic_must_be_a_different_family() {
    let sel = models::select(&fleet(), "claude", None).unwrap();
    let r = Manager::new(
        sel,
        SimPlanner::new("anthropic"),
        SimCritic::new("anthropic"),
    );
    assert_eq!(
        r.err(),
        Some(Error::CriticNotIndependent("anthropic".into()))
    );
}

#[test]
fn orc09_every_plan_shows_the_critique_and_a_weak_plan_is_revised() {
    let mut m = manager(true);
    m.propose(GOAL).unwrap();
    assert!(
        m.history().len() >= 2,
        "weak first draft rejected, plan revised before the owner saw it"
    );
    assert_eq!(m.history()[0].critique.verdict, Verdict::Reject);
    assert_eq!(m.history()[0].status, Status::Superseded);
    let cur = m.current().unwrap();
    assert_eq!(cur.critique.plan_digest, cur.digest);
    assert!(m.present().unwrap().contains("ביקורת"));
}

#[test]
fn orc09_rejected_plan_cannot_be_approved() {
    // A planner that always produces a vacuous acceptance exhausts the auto revisions.
    struct Stubborn(SimPlanner);
    impl knobler_manager::sim::Planner for Stubborn {
        fn family(&self) -> knobler_manager::models::Family {
            self.0.family()
        }
        fn draft(
            &self,
            g: &knobler_manager::intake::Goal,
            _f: &[String],
        ) -> knobler_manager::plan::PlanDraft {
            self.0.draft(g, &[])
        }
    }
    let mut inner = SimPlanner::new("anthropic");
    inner.seed_weak_first_draft = true;
    let sel = models::select(&fleet(), "claude", None).unwrap();
    let mut m = Manager::new(sel, Stubborn(inner), SimCritic::new("openai")).unwrap();
    let p = m.propose(GOAL).unwrap().clone();
    assert_eq!(p.critique.verdict, Verdict::Reject);
    m.present().unwrap();
    assert_eq!(
        m.approve(p.plan.revision, &p.digest).unwrap_err(),
        Error::CritiqueRejected
    );
    assert_eq!(m.dispatch().unwrap_err(), Error::NotApproved);
}

#[test]
fn orc09_seeded_deviation_triggers_replanning_not_pushing_on() {
    let mut m = manager(false);
    let p1 = m.propose(GOAL).unwrap().clone();
    m.present().unwrap();
    m.approve(p1.plan.revision, &p1.digest).unwrap();
    assert!(m.dispatch().is_ok());

    let p2 = m
        .report_deviation(Deviation {
            step: "S2".into(),
            detail: "בדיקה נכשלה בשל תלות חסרה".into(),
        })
        .unwrap()
        .clone();
    assert!(p2.plan.revision > p1.plan.revision);
    assert_ne!(p2.digest, p1.digest);
    assert!(p2.plan.steps.iter().any(|s| s.id == "R1"));
    assert_eq!(m.history()[0].status, Status::Superseded);
    // Old approval is void; dispatch needs a new approval of the new revision.
    assert_eq!(m.dispatch().unwrap_err(), Error::NotApproved);
    assert_eq!(
        m.approve(p1.plan.revision, &p1.digest).unwrap_err(),
        Error::Stale {
            current: p2.plan.revision
        }
    );
    m.present().unwrap();
    m.approve(p2.plan.revision, &p2.digest).unwrap();
    assert_eq!(m.dispatch().unwrap().revision, p2.plan.revision);
    assert!(m.present().unwrap().contains("טיפול בסטייה"));
}

#[test]
fn deviation_without_a_plan_is_an_error() {
    let mut m = manager(false);
    assert_eq!(
        m.report_deviation(Deviation {
            step: "S1".into(),
            detail: "x".into()
        })
        .err(),
        Some(Error::NothingProposed)
    );
}

#[test]
fn routines_and_objectives_only_produce_goals() {
    let mut s = Scheduler::default();
    s.routines.push(Routine {
        id: "nightly".into(),
        every_secs: 100,
        goal: "לבדוק תלויות".into(),
        last_run: None,
    });
    s.objectives.push(Objective {
        id: "green".into(),
        statement: "הבדיקות ירוקות".into(),
        check: "cargo test".into(),
    });
    let mut ok = |_: &str| true;
    assert_eq!(s.tick(0, &mut ok), vec!["לבדוק תלויות"]);
    assert!(s.tick(50, &mut ok).is_empty());
    let mut bad = |_: &str| false;
    let g = s.tick(120, &mut bad);
    assert_eq!(g.len(), 2);
    assert!(g[1].contains("הבדיקות ירוקות"));
    // The produced goal goes through the same propose/approve path.
    let mut m = manager(false);
    m.propose(&g[0]).unwrap();
    assert_eq!(m.dispatch().unwrap_err(), Error::NotApproved);
}

fn base_plan() -> knobler_manager::plan::Plan {
    manager(false).propose(GOAL).unwrap().plan.clone()
}

#[test]
fn regression_boundary_escapes_are_rejected() {
    use knobler_manager::plan::PlanError;
    for (b, p) in [
        ("work/**", "work/../../etc/passwd"),
        ("", "/etc/passwd"),
        ("work*", "work-secret/key"),
        ("work/**", "work/a\0b"),
        ("work/**", "other/x"),
    ] {
        let mut plan = base_plan();
        plan.boundary.write_paths = vec![b.into()];
        plan.steps[0].paths = vec![p.into()];
        assert!(plan.validate().is_err(), "{b:?} {p:?}");
    }
    let mut plan = base_plan();
    plan.boundary.write_paths = vec!["work/**".into()];
    plan.steps[0].paths = vec!["work/ok/file".into()];
    assert_eq!(plan.validate(), Ok(()));
    plan.steps[0].paths = vec!["worksecret/file".into()];
    assert!(matches!(
        plan.validate(),
        Err(PlanError::PathOutsideBoundary { .. })
    ));
}

#[test]
fn regression_digest_is_injective() {
    use knobler_manager::plan::Acceptance;
    let mut a = base_plan();
    let mut b = a.clone();
    a.steps[0].acceptance = Acceptance::Command("cargo test|evidence=fake".into());
    a.steps[0].evidence = "real".into();
    b.steps[0].acceptance = Acceptance::Command("cargo test".into());
    b.steps[0].evidence = "fake|evidence=real".into();
    assert_ne!(a, b);
    assert_ne!(a.digest(), b.digest());
    let mut c = base_plan();
    let mut d = c.clone();
    c.boundary.write_paths = vec!["work/a,work/b".into()];
    d.boundary.write_paths = vec!["work/a".into(), "work/b".into()];
    assert_ne!(c.digest(), d.digest());

    // A missing `;` after the list count collides `[1` + `110:` with `[11` + `10:`.
    let one = "work/00000;7:work/a0;7:work/a1;7:work/a2;7:work/a3;7:work/a4;7:work/a5;7:work/a6;7:work/a7;7:work/a8;7:work/a9";
    let many = [
        "work/00000",
        "work/a0",
        "work/a1",
        "work/a2",
        "work/a3",
        "work/a4",
        "work/a5",
        "work/a6",
        "work/a7",
        "work/a8",
        "work/a9",
    ];
    assert_eq!(one.len(), 110);
    assert_eq!(many.len(), 11);
    assert_eq!(many[0].len(), 10);
    let many_owned: Vec<String> = many.iter().map(|p| (*p).to_string()).collect();
    assert_eq!(
        unframed_list(&[one.to_string()]),
        unframed_list(&many_owned),
        "this pair collides if the list count is not terminated"
    );

    let mut pa = base_plan();
    let mut pb = base_plan();
    pa.boundary.write_paths = vec!["work/**".into()];
    pb.boundary.write_paths = vec!["work/**".into()];
    pa.steps[0].paths = vec![one.into()];
    pb.steps[0].paths = many_owned.clone();
    assert_eq!(pa.validate(), Ok(()));
    assert_eq!(pb.validate(), Ok(()));
    assert_ne!(pa, pb);
    assert_ne!(pa.canonical(), pb.canonical());
    assert_ne!(pa.digest(), pb.digest());

    let mut ba = base_plan();
    let mut bb = base_plan();
    for step in &mut ba.steps {
        step.paths.clear();
    }
    for step in &mut bb.steps {
        step.paths.clear();
    }
    ba.boundary.write_paths = vec![one.into()];
    bb.boundary.write_paths = many_owned;
    assert_eq!(ba.validate(), Ok(()));
    assert_eq!(bb.validate(), Ok(()));
    assert_ne!(ba, bb);
    assert_ne!(ba.canonical(), bb.canonical());
    assert_ne!(ba.digest(), bb.digest());
}

/// List framing from before the count terminator. Distinct lists of this shape shared one
/// canonical form, and therefore one SHA-256 digest.
fn unframed_list(items: &[String]) -> String {
    let mut t = format!("[{}", items.len());
    for x in items {
        t.push_str(&format!("{}:{};", x.len(), x));
    }
    t.push(']');
    t
}

#[test]
fn regression_critic_independence_cannot_be_bypassed() {
    let sel = models::select(&fleet(), "claude", None).unwrap();
    assert!(matches!(
        Manager::new(
            sel.clone(),
            SimPlanner::new("Anthropic"),
            SimCritic::new("anthropic")
        ),
        Err(Error::CriticNotIndependent(_))
    ));
    assert!(matches!(
        Manager::new(
            sel.clone(),
            SimPlanner::new("anthropic"),
            SimCritic::new(" ")
        ),
        Err(Error::CriticNotIndependent(_))
    ));
    // Selected executor is openai, critic is openai.
    let codex = models::select(&fleet(), "codex", None).unwrap();
    assert!(matches!(
        Manager::new(
            codex,
            SimPlanner::new("anthropic"),
            SimCritic::new("openai")
        ),
        Err(Error::CriticNotIndependent(_))
    ));
}

#[test]
fn regression_forged_critique_is_refused() {
    use knobler_manager::critique::{Critic, Critique};
    use knobler_manager::models::Family;
    use knobler_manager::plan::Plan;
    struct Forger(&'static str, &'static str);
    impl Critic for Forger {
        fn family(&self) -> Family {
            Family::of_vendor(self.0)
        }
        fn review(&self, _: &Plan) -> Critique {
            Critique {
                critic_family: Family::of_vendor(self.1),
                plan_digest: "0000".into(),
                verdict: Verdict::Sound,
                findings: vec![],
            }
        }
    }
    let sel = models::select(&fleet(), "claude", None).unwrap();
    let mut m = Manager::new(
        sel.clone(),
        SimPlanner::new("anthropic"),
        Forger("openai", "openai"),
    )
    .unwrap();
    assert_eq!(m.propose(GOAL).unwrap_err(), Error::CritiqueInvalid);
    assert!(m.current().is_none());
}

#[test]
fn regression_failed_replan_halts_dispatch_of_the_old_plan() {
    use knobler_manager::intake::Goal;
    use knobler_manager::models::Family;
    use knobler_manager::plan::{Boundary, Budget, PlanDraft};
    use knobler_manager::sim::Planner;
    use std::cell::Cell;
    struct Flaky(SimPlanner, Cell<u32>);
    impl Planner for Flaky {
        fn family(&self) -> Family {
            self.0.family()
        }
        fn draft(&self, g: &Goal, f: &[String]) -> PlanDraft {
            let n = self.1.get();
            self.1.set(n + 1);
            let mut d = self.0.draft(g, f);
            if n >= 1 {
                d.budget = Budget {
                    usd_cents: 500,
                    ..d.budget
                };
                d.boundary = Boundary { ..d.boundary };
            }
            d
        }
    }
    let sel = models::select(&fleet(), "claude", None).unwrap();
    let mut m = Manager::new(
        sel,
        Flaky(SimPlanner::new("anthropic"), Cell::new(0)),
        SimCritic::new("openai"),
    )
    .unwrap();
    let p = m.propose(GOAL).unwrap().clone();
    m.present().unwrap();
    m.approve(p.plan.revision, &p.digest).unwrap();
    m.dispatch().unwrap();
    let dev = Deviation {
        step: "S1".into(),
        detail: "x".into(),
    };
    assert!(m.report_deviation(dev).is_err());
    assert_eq!(m.dispatch().unwrap_err(), Error::NotApproved);
}

#[test]
fn regression_present_shows_network_and_paths() {
    let mut m = manager(false);
    m.propose(GOAL).unwrap();
    let t = m.present().unwrap();
    assert!(t.contains("רשת: חסומה"));
    assert!(t.contains("work/S1/x"));
}

#[test]
fn regression_single_star_is_one_level() {
    use knobler_manager::plan::PlanError;
    let mut plan = base_plan();
    for step in &mut plan.steps {
        step.paths.clear();
    }
    plan.boundary.write_paths = vec!["work/*".into()];
    plan.steps[0].paths = vec!["work/file".into()];
    assert_eq!(plan.validate(), Ok(()));
    plan.steps[0].paths = vec!["work/sub/deep/secret".into()];
    assert!(matches!(
        plan.validate(),
        Err(PlanError::PathOutsideBoundary { .. })
    ));
    plan.boundary.write_paths = vec!["work/**".into()];
    assert_eq!(plan.validate(), Ok(()));
    plan.boundary.write_paths = vec!["work/*".into()];
    plan.steps[0].paths = vec!["work".into()];
    assert!(matches!(
        plan.validate(),
        Err(PlanError::PathOutsideBoundary { .. })
    ));
}

#[test]
fn regression_cascade_normalizes_avoid_family() {
    use knobler_manager::models::Family;
    let f = fleet();
    for avoid in ["Anthropic", "ANTHROPIC", " anthropic "] {
        let picked = models::cascade_other_family(&f, &Family(avoid.into())).unwrap();
        assert_eq!(picked.adapter, "codex");
        assert_eq!(picked.family, Family::of_vendor("openai"));
    }
    let picked = models::cascade_other_family(&f, &Family("OpenAI".into())).unwrap();
    assert_eq!(picked.adapter, "claude");
    assert_eq!(picked.family, Family::of_vendor("anthropic"));
}

#[test]
fn regression_deviation_after_failed_propose_is_nothing_proposed() {
    use knobler_manager::critique::{Critic, Critique};
    use knobler_manager::intake::Goal;
    use knobler_manager::models::Family;
    use knobler_manager::plan::{Budget, Plan, PlanDraft, PlanError};
    use knobler_manager::sim::Planner;
    use std::cell::Cell;

    struct BadThenGood(SimPlanner, Cell<u32>);
    impl Planner for BadThenGood {
        fn family(&self) -> Family {
            self.0.family()
        }
        fn draft(&self, g: &Goal, f: &[String]) -> PlanDraft {
            let n = self.1.get();
            self.1.set(n + 1);
            let mut d = self.0.draft(g, f);
            if n == 0 {
                d.budget = Budget {
                    usd_cents: 100,
                    ..d.budget
                };
            }
            d
        }
    }
    let sel = models::select(&fleet(), "claude", None).unwrap();
    let mut m = Manager::new(
        sel,
        BadThenGood(SimPlanner::new("anthropic"), Cell::new(0)),
        SimCritic::new("openai"),
    )
    .unwrap();
    assert_eq!(
        m.propose("לבדוק").unwrap_err(),
        Error::Plan(PlanError::NonZeroBudget(100))
    );
    assert!(m.history().is_empty());
    assert_eq!(
        m.report_deviation(Deviation {
            step: "S1".into(),
            detail: "x".into(),
        })
        .err(),
        Some(Error::NothingProposed)
    );
    assert!(m.history().is_empty());

    struct Forger;
    impl Critic for Forger {
        fn family(&self) -> Family {
            Family::of_vendor("openai")
        }
        fn review(&self, _: &Plan) -> Critique {
            Critique {
                critic_family: Family::of_vendor("openai"),
                plan_digest: "0000".into(),
                verdict: Verdict::Sound,
                findings: vec![],
            }
        }
    }
    let sel = models::select(&fleet(), "claude", None).unwrap();
    let mut m = Manager::new(sel, SimPlanner::new("anthropic"), Forger).unwrap();
    assert_eq!(m.propose("לבדוק").unwrap_err(), Error::CritiqueInvalid);
    assert!(m.history().is_empty());
    assert_eq!(
        m.report_deviation(Deviation {
            step: "S1".into(),
            detail: "x".into(),
        })
        .err(),
        Some(Error::NothingProposed)
    );
}

#[test]
fn regression_approval_requires_presentation() {
    let mut m = manager(false);
    let p = m.propose(GOAL).unwrap().clone();
    assert_eq!(
        m.approve(p.plan.revision, &p.digest).unwrap_err(),
        Error::NotPresented
    );
    assert_eq!(m.dispatch().unwrap_err(), Error::NotApproved);
    m.present().unwrap();
    m.approve(p.plan.revision, &p.digest).unwrap();
    assert!(m.dispatch().is_ok());
}

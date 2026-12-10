use knobler_manager::manager::Manager;
use knobler_manager::models;
use knobler_manager::quota::{
    QuotaEvent, QuotaManager, QuotaReceipt, SchedulePolicy, parse_utc_epoch,
};
use knobler_manager::sim::{SimCritic, SimPlanner};
use knobler_proto::{ErrorKind, GrantSet, ProviderTurn, SessionSpec, Value, Wire};
use knobler_provider_sim::{Scenario, SimProvider};
use knobler_providers::manifest::Manifest;
use std::time::Duration;

fn manifest() -> Manifest {
    Manifest::parse(
        r#"{"id":"sim","vendor":"sim","binary":"sh","version_argv":["sh","-c","echo 1"],
        "transport":"headless-json","start_argv":["sh","-c","echo x","x","{{prompt}}"],
        "auth_modes":["none"],"billing":{"path":"included","evidence":"sim","evidence_at":"2026-12-06T00:00:00Z"},
        "quota_signatures":[],"auth_signatures":[],"endpoints":["127.0.0.1"]}"#,
    )
    .unwrap()
}

fn quota_manager() -> QuotaManager<SimPlanner, SimCritic> {
    let selected = models::select(&[manifest()], "sim", None).unwrap();
    QuotaManager::new(
        Manager::new(
            selected,
            SimPlanner::new("sim"),
            SimCritic::new("independent"),
        )
        .unwrap(),
    )
}

fn sim_quota_event() -> (knobler_proto::ProviderEvent, SimProvider) {
    let mut sim = SimProvider::new(Scenario::QuotaExhaustion, 1);
    let grants = GrantSet::decode(
        &Value::parse(
            r#"{"sandbox":{"read_roots":["/sim"],"write_roots":[],"network_destinations":[],
            "commands":[],"git_operations":[],"expires_at":"2026-12-07T01:00:00Z"}}"#,
        )
        .unwrap(),
    )
    .unwrap();
    sim.start_session(SessionSpec {
        grants,
        provider: None,
        model: None,
        context_pack: None,
    })
    .unwrap();
    sim.send(ProviderTurn {
        content: "test quota".into(),
        context_pack: None,
    })
    .unwrap();
    sim.advance(Duration::from_secs(1));
    let event = sim
        .stream_events()
        .into_iter()
        .find(|event| event.kind == "quota_exhausted")
        .unwrap();
    (event, sim)
}

#[test]
fn sim_typed_event_and_receipts_learn_window_and_reset() {
    let mut manager = quota_manager();
    let (event, mut sim) = sim_quota_event();
    assert_eq!(
        sim.send(ProviderTurn {
            content: "must not spend".into(),
            context_pack: None,
        }),
        Err(ErrorKind::QuotaExhausted)
    );
    assert!(manager.observe_event(
        "sim",
        parse_utc_epoch("2026-12-06T12:00:00Z").unwrap(),
        &event,
        Some(4),
        Some(86_400)
    ));
    let learned = manager.ledger().snapshot("sim").unwrap().clone();
    assert_eq!(learned.window, "daily");
    assert_eq!(
        learned.reset_at,
        parse_utc_epoch("2026-12-07T00:00:00Z").unwrap()
    );
    assert_eq!(learned.consumed, 4);
    assert!(learned.exhausted);

    manager.observe_receipt(QuotaReceipt {
        adapter: "sim".into(),
        observed_at: learned.reset_at,
        window: "next-daily".into(),
        reset_at: learned.reset_at + 86_400,
        included_limit: 4,
        consumed: 1,
        period_secs: Some(86_400),
    });
    let learned = manager.ledger().snapshot("sim").unwrap();
    assert_eq!(learned.window, "next-daily");
    assert_eq!(learned.consumed, 1);
    assert!(!learned.exhausted);
}

/// End-to-end acceptance: a plan larger than the sim provider's scripted window is deferred as
/// the proposal said, and queued work resumes after the reset with no owner action and no
/// duplicate step. The window and reset are learned from the sim provider's typed
/// `quota_exhausted` event (its only scripted window), not from a hand-built snapshot.
#[test]
fn sim_scripted_window_defers_and_resumes_without_owner_action_or_duplicate() {
    let mut manager = quota_manager();
    let (event, _sim) = sim_quota_event();
    let observed_at = parse_utc_epoch("2026-12-06T23:00:00Z").unwrap();
    let reset = parse_utc_epoch("2026-12-07T00:00:00Z").unwrap();
    assert!(manager.observe_event("sim", observed_at, &event, Some(2), Some(86_400)));
    assert!(manager.ledger().snapshot("sim").unwrap().exhausted);

    // A four-step plan is larger than the learned two-unit window. The exhausted window has no
    // immediate capacity, so the proposal says: nothing immediate, all four deferred, two batches,
    // the second scheduled at the next reset.
    let proposal = manager
        .propose("שלב ראשון; שלב שני; שלב שלישי; שלב רביעי")
        .unwrap();
    assert_eq!(proposal.forecast.available_units, Some(0));
    assert!(proposal.forecast.immediate_steps.is_empty());
    assert_eq!(proposal.forecast.deferred_steps.len(), 4);
    assert_eq!(proposal.forecast.estimated_batches, 2);
    assert_eq!(
        proposal
            .forecast
            .deferred_schedule
            .iter()
            .map(|(_, at)| *at)
            .collect::<Vec<_>>(),
        vec![reset, reset, reset + 86_400, reset + 86_400]
    );

    let revision = proposal.proposal.plan.revision;
    let digest = proposal.proposal.digest.clone();
    manager.present().unwrap();
    manager.approve(revision, &digest).unwrap();
    assert!(manager.dispatch().unwrap().steps.is_empty());

    // The daemon's reset tick resumes the queued work with no new owner approval, one window at a
    // time, and never hands out the same step twice.
    assert_eq!(
        manager.resume_after_reset(reset),
        vec![(revision, "S1".into()), (revision, "S2".into())]
    );
    assert!(manager.resume_after_reset(reset + 1).is_empty());
    assert_eq!(
        manager.resume_after_reset(reset + 86_400),
        vec![(revision, "S3".into()), (revision, "S4".into())]
    );
    assert!(manager.resume_after_reset(reset + 86_401).is_empty());
}

#[test]
fn oversized_proposal_splits_and_resumes_once_after_reset_without_owner_action() {
    let mut manager = quota_manager();
    let reset = parse_utc_epoch("2027-01-15T00:00:00Z").unwrap();
    manager.record_window(QuotaEvent {
        adapter: "sim".into(),
        observed_at: reset - 3_600,
        window: "scripted-daily".into(),
        reset_at: reset,
        included_limit: 2,
        consumed: 0,
        period_secs: Some(86_400),
        exhausted: false,
    });
    manager.record_benchmark("sim", 4, 5);
    let proposal = manager
        .propose("שלב ראשון; שלב שני; שלב שלישי; שלב רביעי")
        .unwrap();
    assert_eq!(proposal.forecast.projected_units, 4);
    assert_eq!(proposal.forecast.available_units, Some(2));
    assert_eq!(proposal.forecast.immediate_steps, vec!["S1", "S2"]);
    assert_eq!(proposal.forecast.deferred_steps, vec!["S3", "S4"]);
    assert_eq!(proposal.forecast.estimated_batches, 2);
    assert_eq!(proposal.forecast.benchmark_error_percent, Some(20));

    let shown = manager.present().unwrap();
    assert!(shown.contains("לתור אחרי איפוס"));
    assert!(shown.contains("שגיאה 20%"));
    let revision = proposal.proposal.plan.revision;
    let digest = proposal.proposal.digest.clone();
    manager.approve(revision, &digest).unwrap();
    let dispatch = manager.dispatch().unwrap();
    assert_eq!(dispatch.steps, vec!["S1", "S2"]);
    assert_eq!(manager.scheduler().queued_count(), 2);

    // This is the daemon's reset tick. It requires no new owner approval and emits each
    // deferred plan step at most once.
    assert_eq!(
        manager.resume_after_reset(reset),
        vec![(revision, "S3".into()), (revision, "S4".into())]
    );
    assert!(manager.resume_after_reset(reset + 1).is_empty());
}

#[test]
fn overnight_reset_respects_quiet_hours_and_keep_awake_setting() {
    let mut manager = quota_manager();
    let reset = parse_utc_epoch("2027-01-15T00:00:00Z").unwrap();
    manager.record_window(QuotaEvent {
        adapter: "sim".into(),
        observed_at: reset - 3_600,
        window: "small".into(),
        reset_at: reset,
        included_limit: 1,
        consumed: 0,
        period_secs: Some(86_400),
        exhausted: false,
    });
    let proposal = manager.propose("שלב ראשון; שלב שני").unwrap();
    let revision = proposal.proposal.plan.revision;
    let digest = proposal.proposal.digest.clone();
    manager.set_schedule_policy(SchedulePolicy {
        quiet_hours: Some((0, 7)),
        keep_awake: false,
    });
    manager.present().unwrap();
    manager.approve(revision, &digest).unwrap();
    manager.dispatch().unwrap();
    let inside_quiet_hours = reset + 2 * 3600;
    assert!(manager.resume_after_reset(inside_quiet_hours).is_empty());
    let quiet_end = reset + 7 * 3600;
    assert_eq!(
        manager.resume_after_reset(quiet_end),
        vec![(revision, "S2".into())]
    );
    assert!(manager.resume_after_reset(quiet_end + 1).is_empty());

    let mut awake = quota_manager();
    awake.record_window(QuotaEvent {
        adapter: "sim".into(),
        observed_at: reset - 3_600,
        window: "small".into(),
        reset_at: reset,
        included_limit: 1,
        consumed: 0,
        period_secs: Some(86_400),
        exhausted: false,
    });
    let proposal = awake.propose("שלב ראשון; שלב שני").unwrap();
    let revision = proposal.proposal.plan.revision;
    let digest = proposal.proposal.digest.clone();
    awake.set_schedule_policy(SchedulePolicy {
        quiet_hours: Some((0, 7)),
        keep_awake: true,
    });
    awake.present().unwrap();
    awake.approve(revision, &digest).unwrap();
    awake.dispatch().unwrap();
    assert_eq!(
        awake.resume_after_reset(inside_quiet_hours),
        vec![(revision, "S2".into())]
    );
}

fn window(limit: u64, period: Option<u64>, reset: u64, exhausted: bool) -> QuotaEvent {
    QuotaEvent {
        adapter: "sim".into(),
        observed_at: reset - 3_600,
        window: "w".into(),
        reset_at: reset,
        included_limit: limit,
        consumed: 0,
        period_secs: period,
        exhausted,
    }
}

const R: u64 = 1_800_000_000 - 1_800_000_000 % 86_400;
const SIX: &str = "a one; b two; c three; d four; e five; f six";

fn approved(
    m: &mut QuotaManager<SimPlanner, SimCritic>,
    goal: &str,
) -> (u32, knobler_manager::quota::QuotaForecast) {
    let p = m.propose(goal).unwrap();
    m.present().unwrap();
    m.approve(p.proposal.plan.revision, &p.proposal.digest)
        .unwrap();
    (p.proposal.plan.revision, p.forecast)
}

#[test]
fn unknown_period_releases_one_window_then_waits_for_a_learned_reset() {
    let mut m = quota_manager();
    m.record_window(window(2, None, R, false));
    let (rev, f) = approved(&mut m, SIX);
    assert_eq!(f.estimated_batches, 3);
    m.dispatch().unwrap();
    let first = m.resume_after_reset(R);
    assert_eq!(first, vec![(rev, "S3".into()), (rev, "S4".into())]);
    assert!(m.resume_after_reset(R + 90_000).is_empty());
    // The provider reports the next window: only now is more released, and only one window.
    m.record_window(window(2, None, R + 86_400, false));
    assert_eq!(m.resume_after_reset(R + 86_400).len(), 2);
    assert!(m.resume_after_reset(R + 86_401).is_empty());
}

#[test]
fn a_late_tick_never_releases_more_than_one_window() {
    let mut m = quota_manager();
    m.record_window(window(2, Some(86_400), R, false));
    approved(&mut m, SIX);
    m.dispatch().unwrap();
    assert_eq!(m.resume_after_reset(R + 86_400).len(), 2);
    assert_eq!(m.resume_after_reset(R + 86_400 + 5).len(), 0);
    assert_eq!(m.resume_after_reset(R + 2 * 86_400).len(), 2);
}

#[test]
fn repeated_dispatch_and_completion_never_duplicate_a_step() {
    let mut m = quota_manager();
    m.record_window(window(2, Some(86_400), R, false));
    let (rev, _) = approved(&mut m, "a one; b two; c three; d four");
    assert_eq!(m.dispatch().unwrap().steps, vec!["S1", "S2"]);
    assert!(m.dispatch().unwrap().steps.is_empty());
    let released = m.resume_after_reset(R);
    assert_eq!(released.len(), 2);
    m.mark_complete(rev, "S3");
    m.mark_complete(rev, "S4");
    assert!(m.dispatch().unwrap().steps.is_empty());
    assert!(m.resume_after_reset(R + 1).is_empty());
    assert!(m.resume_after_reset(R + 86_400 + 1).is_empty());
}

#[test]
fn a_superseded_plan_is_never_released() {
    let mut m = quota_manager();
    m.record_window(window(1, Some(86_400), R, false));
    approved(&mut m, "a one; b two");
    m.dispatch().unwrap();
    // The owner asks for a new proposal; the old revision is superseded.
    m.propose("c three").unwrap();
    assert!(m.resume_after_reset(R).is_empty());
    assert_eq!(m.scheduler().queued_count(), 0);
}

#[test]
fn a_quota_miss_requeues_for_the_next_reset_without_retry() {
    let mut m = quota_manager();
    m.record_window(window(2, Some(86_400), R, false));
    let (rev, _) = approved(&mut m, "a one; b two; c three");
    assert_eq!(m.dispatch().unwrap().steps, vec!["S1", "S2"]);
    assert!(m.report_quota_miss(rev, "S2", R - 100, None));
    assert_eq!(m.scheduler().queued_count(), 2);
    assert!(m.resume_after_reset(R - 50).is_empty());
    let released = m.resume_after_reset(R);
    assert_eq!(released, vec![(rev, "S2".into()), (rev, "S3".into())]);
}

#[test]
fn a_ledger_exhaustion_with_a_later_reset_holds_queued_work() {
    let mut m = quota_manager();
    m.record_window(window(1, Some(86_400), R, false));
    let (rev, _) = approved(&mut m, "a one; b two");
    m.dispatch().unwrap();
    m.record_window(QuotaEvent {
        consumed: 1,
        ..window(1, Some(86_400), R + 7_200, true)
    });
    assert!(m.resume_after_reset(R).is_empty());
    assert_eq!(m.resume_after_reset(R + 7_200), vec![(rev, "S2".into())]);
}

#[test]
fn timestamps_accept_fractions_and_reject_impossible_dates() {
    assert_eq!(
        parse_utc_epoch("2026-12-07T00:00:00.250Z"),
        parse_utc_epoch("2026-12-07T00:00:00Z")
    );
    assert_eq!(parse_utc_epoch("2027-02-31T00:00:00Z"), None);
    assert!(parse_utc_epoch("2028-02-29T00:00:00Z").is_some());
}

/// Recorded benchmark: `tests/fixtures/forecast_benchmark.txt` lists goals. For each, the
/// forecaster's projection is compared with the units the sim provider accepted when every
/// planned step was sent as one turn.
#[test]
fn forecast_error_on_the_recorded_benchmark_is_reported() {
    let raw = include_str!("fixtures/forecast_benchmark.txt");
    let mut m = quota_manager();
    let mut rows = 0;
    for goal in raw.lines().filter(|l| !l.trim().is_empty()) {
        let proposal = m.propose(goal).unwrap();
        let forecast = proposal.forecast.projected_units;
        let steps = proposal.proposal.plan.steps.len();
        let mut actual = 0;
        for _ in 0..steps {
            // One session per step: the sim accepts one included turn per session.
            let mut sim = SimProvider::new(Scenario::Success, 7);
            let grants = GrantSet::decode(
                &Value::parse(
                    r#"{"sandbox":{"read_roots":["/sim"],"write_roots":[],"network_destinations":[],
                    "commands":[],"git_operations":[],"expires_at":"2026-12-07T01:00:00Z"}}"#,
                )
                .unwrap(),
            )
            .unwrap();
            sim.start_session(SessionSpec {
                grants,
                provider: None,
                model: None,
                context_pack: None,
            })
            .unwrap();
            if sim
                .send(ProviderTurn {
                    content: "step".into(),
                    context_pack: None,
                })
                .is_ok()
            {
                actual += 1;
            }
        }
        m.record_benchmark("sim", forecast, actual);
        rows += 1;
    }
    let b = m.ledger().benchmark("sim").unwrap();
    println!(
        "BENCHMARK rows={rows} samples={} abs_error_units={} actual_units={} error_percent={:?}",
        b.samples,
        b.absolute_error_units,
        b.actual_units,
        b.error_percent()
    );
    assert_eq!(b.samples, rows);
    assert!(b.error_percent().is_some());
}

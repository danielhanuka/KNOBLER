use knobler_manager::manager::Manager;
use knobler_manager::models;
use knobler_manager::quota::*;
use knobler_manager::sim::{SimCritic, SimPlanner};
use knobler_providers::manifest::Manifest;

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


const R: u64 = 1_800_000_000 - 1_800_000_000 % 86_400;
fn win(limit: u64, period: Option<u64>, reset: u64, exhausted: bool) -> QuotaEvent {
    QuotaEvent { adapter: "sim".into(), observed_at: reset - 3600, window: "w".into(), reset_at: reset,
        included_limit: limit, consumed: 0, period_secs: period, exhausted }
}
fn go(m: &mut QuotaManager<SimPlanner, SimCritic>, goal: &str) -> (u32, QuotaForecast) {
    let p = m.propose(goal).unwrap();
    m.present().unwrap();
    m.approve(p.proposal.plan.revision, &p.proposal.digest).unwrap();
    (p.proposal.plan.revision, p.forecast)
}
const SIX: &str = "a one; b two; c three; d four; e five; f six";

#[test] fn p1_no_period() {
    let mut m = quota_manager(); m.record_window(win(2, None, R, false));
    let (_, f) = go(&mut m, SIX); m.dispatch().unwrap();
    println!("P1 limit=2 period=None batches={} schedule={:?}", f.estimated_batches, f.deferred_schedule.iter().map(|(s,t)|(s.clone(),t-R)).collect::<Vec<_>>());
    println!("P1 released at reset: {:?}", m.resume_after_reset(R));
}
#[test] fn p2_late_tick() {
    let mut m = quota_manager(); m.record_window(win(2, Some(86_400), R, false));
    let (_, f) = go(&mut m, SIX); m.dispatch().unwrap();
    println!("P2 batches={} released on one late tick (limit 2): {:?}", f.estimated_batches, m.resume_after_reset(R + 86_400));
}
#[test] fn p3_duplicate_after_redispatch() {
    let mut m = quota_manager(); m.record_window(win(2, Some(86_400), R, false));
    let (rev, _) = go(&mut m, "a one; b two; c three; d four");
    println!("P3 first dispatch {:?}", m.dispatch().unwrap().steps);
    println!("P3 second dispatch {:?}", m.dispatch().unwrap().steps);
    println!("P3 resume {:?}", m.resume_after_reset(R));
    m.mark_complete(rev, "S3"); m.mark_complete(rev, "S4");
    m.dispatch().unwrap();
    println!("P3 resume after completion + dispatch {:?}", m.resume_after_reset(R + 1));
}
#[test] fn p4_superseded_plan_still_runs() {
    let mut m = quota_manager(); m.record_window(win(1, Some(86_400), R, false));
    go(&mut m, "a one; b two"); m.dispatch().unwrap();
    m.propose("c other; d other").unwrap();
    println!("P4 old status={:?} current={:?}", m.manager().history()[0].status, m.manager().current().unwrap().status);
    println!("P4 released from superseded plan: {:?}", m.resume_after_reset(R));
}
#[test] fn p5_quota_miss_after_resume() {
    let mut m = quota_manager(); m.record_window(win(1, Some(86_400), R, false));
    let (_, _) = go(&mut m, "a one; b two"); m.dispatch().unwrap();
    println!("P5 resume {:?}", m.resume_after_reset(R));
    m.record_window(win(1, Some(86_400), R + 86_400, true));
    println!("P5 after quota miss, next reset: {:?} queue={:?}", m.resume_after_reset(R + 86_400), m.scheduler().queue().iter().map(|q|(q.step.clone(),q.dispatched)).collect::<Vec<_>>());
}
#[test] fn p6_later_reset_learned() {
    let mut m = quota_manager(); m.record_window(win(1, Some(86_400), R, false));
    go(&mut m, "a one; b two"); m.dispatch().unwrap();
    m.record_window(win(1, Some(86_400), R + 7200, true));
    println!("P6 ledger says exhausted until R+7200; released at R: {:?}", m.resume_after_reset(R));
}
#[test] fn p7_immediate_step_miss() {
    let mut m = quota_manager(); m.record_window(win(4, Some(86_400), R, false));
    go(&mut m, "a one; b two"); println!("P7 dispatched {:?}", m.dispatch().unwrap().steps);
    m.record_window(win(4, Some(86_400), R, true));
    println!("P7 queue after miss on immediate step: {} released: {:?}", m.scheduler().queue().len(), m.resume_after_reset(R));
}
#[test] fn p8_misc() {
    let mut m = quota_manager(); m.record_benchmark("sim", 1000, 1); m.record_window(win(9, None, R, false));
    let a = m.propose("a one; b two").unwrap().forecast;
    println!("P8 projected={} error%={:?}", a.projected_units, a.benchmark_error_percent);
    println!("P8 fractional={:?} feb31={:?}", parse_utc_epoch("2026-12-07T00:00:00.000Z"), parse_utc_epoch("2026-02-31T00:00:00Z"));
}

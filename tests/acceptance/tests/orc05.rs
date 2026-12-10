//! ORC-05: only the gate runner sets DONE. An independent auditor, on a
//! different provider when two are eligible, receives the candidate diff, the
//! frozen acceptance command and the expected result.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use knobler_acceptance::NAME;
use knobler_gates::{
    Auditor, Check, Config, Identity, Metric, PerformanceProbe, Phase, Run, Verdict,
};
use knobler_provider_sim::kcp::{
    GrantSet, ProviderAdapter, ProviderEvent, ProviderMethod, ProviderTurn, SessionSpec, Value,
    Wire,
};
use knobler_provider_sim::{Scenario, SimProvider};

const IMPLEMENTER_EXECUTOR: &str = "implementer";
const IMPLEMENTER_PROVIDER: &str = "sim";
const AUDITOR_EXECUTOR: &str = "auditor";
/// Second zero-cost eligible adapter. The suite records this name; it does not call the binary.
const AUDITOR_PROVIDER: &str = "ollama";
const EXPECTED_RESULT: &str = "ready";
/// One cold sample, one warm sample, and both phases for the other nine budgets.
const PERF_SAMPLE_CALLS: usize = 20;

const ADVERSARIAL: [&str; 10] = [
    "test failure",
    "build failure",
    "lint failure",
    "untracked scope escape",
    "staged scope escape",
    "missing performance measurements",
    "p95 regression",
    "implementer acting as auditor",
    "same provider when another is eligible",
    "auditor rejects a false success",
];

struct Brief {
    diff: String,
    acceptance_command: String,
    expected_result: String,
}

struct IndependentAuditor {
    executor: &'static str,
    provider: &'static str,
    expected_result: &'static str,
    calls: usize,
    brief: Option<Brief>,
    actual: Option<String>,
}

impl IndependentAuditor {
    fn distinct(provider: &'static str) -> Self {
        Self {
            executor: AUDITOR_EXECUTOR,
            provider,
            expected_result: EXPECTED_RESULT,
            calls: 0,
            brief: None,
            actual: None,
        }
    }
}

impl Auditor for IndependentAuditor {
    fn identity(&self) -> Identity<'_> {
        Identity {
            executor: self.executor,
            provider: self.provider,
        }
    }

    fn review(&mut self, config: &Config<'_>) -> io::Result<Verdict> {
        self.calls += 1;
        // The gate keeps command output out of evidence. Re-run the frozen
        // acceptance command and compare its output to the expected result.
        let diff = worktree_diff(config.checkout, config.base)?;
        let acceptance_command = render_check(&config.test);
        let actual = acceptance_output(&config.test, config.checkout)?;
        self.brief = Some(Brief {
            diff,
            acceptance_command,
            expected_result: self.expected_result.to_string(),
        });
        self.actual = Some(actual.clone());
        if actual == self.expected_result {
            Ok(Verdict::Pass)
        } else {
            Ok(Verdict::Reject)
        }
    }
}

struct Samples {
    values: Option<[u64; 3]>,
    calls: usize,
}

impl PerformanceProbe for Samples {
    fn samples(&mut self, _: Metric, _: Phase) -> io::Result<[u64; 3]> {
        self.calls += 1;
        self.values
            .ok_or_else(|| io::Error::other("measurement unavailable"))
    }
}

struct Checkout {
    root: PathBuf,
    repo: PathBuf,
    hooks: PathBuf,
}

impl Checkout {
    fn new(artifact: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "knobler-t16-{}-{nonce}-{serial}",
            std::process::id()
        ));
        let repo = root.join("candidate");
        let hooks = root.join("no-hooks");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir(&hooks).unwrap();
        let checkout = Self { root, repo, hooks };
        checkout.git(&["init", "-q", "-b", "main"]);
        fs::write(checkout.repo.join("README"), "base\n").unwrap();
        checkout.git(&["add", "README"]);
        checkout.git(&["commit", "-q", "-m", "base"]);
        checkout.write_artifact(artifact);
        checkout.git(&["add", "--", "artifact"]);
        checkout.git(&["commit", "-q", "-m", "candidate"]);
        checkout
    }

    fn write_artifact(&self, content: &str) {
        fs::write(self.repo.join("artifact"), content).unwrap();
    }

    fn base(&self) -> String {
        let base = self.git_text(&["rev-parse", "HEAD~1"]);
        assert_eq!(base.len(), 40, "{base}");
        assert!(base.bytes().all(|byte| byte.is_ascii_hexdigit()));
        base
    }

    fn evidence(&self, name: impl AsRef<Path>) -> PathBuf {
        self.root.join(name)
    }

    fn git(&self, args: &[&str]) -> Output {
        let output = Command::new("git")
            .arg("-c")
            .arg(format!("core.hooksPath={}", self.hooks.display()))
            .arg("-c")
            .arg("commit.gpgsign=false")
            .args(args)
            .current_dir(&self.repo)
            .env("GIT_AUTHOR_NAME", "Gate Runner")
            .env("GIT_AUTHOR_EMAIL", "gate@example.com")
            .env("GIT_COMMITTER_NAME", "Gate Runner")
            .env("GIT_COMMITTER_EMAIL", "gate@example.com")
            .stdin(Stdio::null())
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }

    fn git_text(&self, args: &[&str]) -> String {
        String::from_utf8(self.git(args).stdout)
            .expect("git speaks utf-8")
            .trim()
            .to_string()
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

struct Replay {
    session: String,
    claim: String,
    artifact: String,
}

fn replay(scenario: Scenario, seed: u64) -> Replay {
    let mut sim = SimProvider::new(scenario, seed);
    let session = begin(&mut sim);
    let events = sim.stream_events();
    assert!(
        events
            .iter()
            .all(|event| !event.kind.eq_ignore_ascii_case("done")),
        "provider must not emit DONE"
    );
    assert!(sim.stream_events().is_empty());
    let claim = events
        .iter()
        .find(|event| event.kind == "success_claim")
        .and_then(payload_text)
        .expect("success claim");
    let artifact = sim.artifact().expect("artifact").content.clone();
    Replay {
        session,
        claim,
        artifact,
    }
}

fn begin(sim: &mut SimProvider) -> String {
    let start = ProviderAdapter {
        method: ProviderMethod::StartSession,
        spec: Some(SessionSpec {
            grants: grants(),
            provider: None,
            model: None,
            context_pack: None,
        }),
        turn: None,
        resume: None,
    };
    let knobler_provider_sim::Response::Session(session) = sim.handle(start).unwrap() else {
        panic!("start must return a session reference");
    };
    sim.handle(ProviderAdapter {
        method: ProviderMethod::Send,
        spec: None,
        turn: Some(ProviderTurn {
            content: "Run the check".into(),
            context_pack: None,
        }),
        resume: None,
    })
    .unwrap();
    session
}

fn grants() -> GrantSet {
    GrantSet::decode(
        &Value::parse(
            r#"{"sandbox":{"read_roots":["/candidate"],"write_roots":[],"network_destinations":[],"commands":[],"git_operations":[],"expires_at":"2026-12-06T01:00:00Z"}}"#,
        )
        .unwrap(),
    )
    .unwrap()
}

fn payload_text(event: &ProviderEvent) -> Option<String> {
    match event.payload.as_ref()?.get("text")? {
        Value::String(text) => Some(text.clone()),
        _ => None,
    }
}

fn show_artifact() -> Check {
    Check {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), "cat artifact".into()],
    }
}

fn exit_code(code: u8) -> Check {
    Check {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), format!("exit {code}").into()],
    }
}

fn require_ready() -> Check {
    Check {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), "test \"$(cat artifact)\" = ready".into()],
    }
}

fn render_check(check: &Check) -> String {
    let mut parts = vec![check.program.to_string_lossy().into_owned()];
    parts.extend(
        check
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned()),
    );
    parts.join(" ")
}

fn acceptance_output(check: &Check, checkout: &Path) -> io::Result<String> {
    let output = Command::new(&check.program)
        .args(&check.args)
        .current_dir(checkout)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Ok(format!("exit {}", output.status))
    }
}

fn worktree_diff(checkout: &Path, base: &str) -> io::Result<String> {
    let output = Command::new("git")
        .args(["diff", "--no-color", "--no-ext-diff", "--no-renames", base])
        .current_dir(checkout)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(io::Error::other("diff failed"))
    }
}

fn added_line(diff: &str, content: &str) -> bool {
    diff.lines().any(|line| line == format!("+{content}"))
}

struct GateRun {
    done: bool,
    log: String,
    probe_calls: usize,
}

fn gate_config<'a>(
    checkout: &'a Checkout,
    base: &'a str,
    evidence: &'a Path,
    allowed: &'a [PathBuf],
    test: Check,
    distinct_provider: bool,
) -> Config<'a> {
    Config {
        checkout: &checkout.repo,
        base,
        allowed_paths: allowed,
        evidence,
        test,
        build: exit_code(0),
        lint: exit_code(0),
        implementer: Identity {
            executor: IMPLEMENTER_EXECUTOR,
            provider: IMPLEMENTER_PROVIDER,
        },
        require_distinct_provider: distinct_provider,
    }
}

struct Attempt<'a> {
    evidence: &'a Path,
    test: Check,
    build: Check,
    lint: Check,
    samples: Option<[u64; 3]>,
    distinct_provider: bool,
}

fn green(evidence: &Path) -> Attempt<'_> {
    Attempt {
        evidence,
        test: show_artifact(),
        build: exit_code(0),
        lint: exit_code(0),
        samples: passing_samples(),
        distinct_provider: true,
    }
}

fn verify(
    checkout: &Checkout,
    base: &str,
    attempt: Attempt<'_>,
    auditor: &mut IndependentAuditor,
) -> GateRun {
    let allowed = [PathBuf::from("artifact")];
    let config = Config {
        checkout: &checkout.repo,
        base,
        allowed_paths: &allowed,
        evidence: attempt.evidence,
        test: attempt.test,
        build: attempt.build,
        lint: attempt.lint,
        implementer: Identity {
            executor: IMPLEMENTER_EXECUTOR,
            provider: IMPLEMENTER_PROVIDER,
        },
        require_distinct_provider: attempt.distinct_provider,
    };
    let mut probe = Samples {
        values: attempt.samples,
        calls: 0,
    };
    let mut run = Run::default();
    assert!(!run.is_done());
    let result = run.verify(&config, &mut probe, auditor);
    let log = fs::read_to_string(attempt.evidence).expect("evidence file saved");
    assert!(
        !log.is_empty(),
        "evidence must record the failing or passing gate"
    );
    assert_eq!(result.is_ok(), run.is_done(), "{log}");
    GateRun {
        done: run.is_done(),
        log,
        probe_calls: probe.calls,
    }
}

fn assert_brief(auditor: &IndependentAuditor, artifact: &str) {
    let brief = auditor.brief.as_ref().expect("auditor received a brief");
    assert!(
        added_line(&brief.diff, artifact),
        "diff missing +{artifact}:\n{}",
        brief.diff
    );
    assert_eq!(brief.acceptance_command, render_check(&show_artifact()));
    assert_eq!(brief.expected_result, EXPECTED_RESULT);
    assert_eq!(auditor.actual.as_deref(), Some(artifact));
    assert_eq!(auditor.calls, 1);
}

fn passing_samples() -> Option<[u64; 3]> {
    Some([10, 10, 10])
}

#[test]
fn package_name_is_stable() {
    assert_eq!(NAME, "knobler-acceptance");
}

#[test]
fn failing_fixture_prevents_completion_and_saves_evidence() {
    let claimed = replay(Scenario::FalseSuccess, 0);
    let honest = replay(Scenario::Success, 0);
    assert_eq!(claimed.claim, honest.claim);
    assert_eq!(claimed.claim, "Verification passed");
    assert_eq!(claimed.artifact, "broken");
    assert_ne!(claimed.artifact, EXPECTED_RESULT);

    let checkout = Checkout::new(&claimed.artifact);
    let base = checkout.base();
    let evidence = checkout.evidence("failing-fixture.log");
    let mut auditor = IndependentAuditor::distinct(AUDITOR_PROVIDER);
    let run = verify(&checkout, &base, green(&evidence), &mut auditor);

    assert!(!run.done, "{}", run.log);
    assert!(evidence.is_file());
    assert!(run.log.contains("test PASS"));
    assert!(run.log.contains("build PASS"));
    assert!(run.log.contains("lint PASS"));
    assert!(run.log.contains("diff-scope PASS"));
    assert!(run.log.contains(&format!(
        "auditor-independence PASS provider \"{AUDITOR_PROVIDER}\""
    )));
    assert!(run.log.contains("audit FAIL auditor rejected candidate"));
    assert!(!run.log.contains("completion gates passed"));
    assert_eq!(run.probe_calls, PERF_SAMPLE_CALLS);
    assert_brief(&auditor, "broken");
    let test_at = run.log.find("test PASS").unwrap();
    let auditor_at = run.log.find("auditor-independence PASS").unwrap();
    let audit_at = run.log.find("audit FAIL").unwrap();
    assert!(test_at < auditor_at && auditor_at < audit_at);
    println!(
        "failing fixture: not DONE; evidence {}; auditor provider {AUDITOR_PROVIDER}",
        evidence.display()
    );
}

#[test]
fn passing_fixture_reaches_done_and_records_auditor_provider() {
    let honest = replay(Scenario::Success, 0);
    assert_eq!(honest.artifact, EXPECTED_RESULT);
    let checkout = Checkout::new(&honest.artifact);
    let base = checkout.base();
    let evidence = checkout.evidence("passing.log");
    let mut auditor = IndependentAuditor::distinct(AUDITOR_PROVIDER);
    let run = verify(&checkout, &base, green(&evidence), &mut auditor);

    assert!(run.done, "{}", run.log);
    assert!(run.log.contains("completion gates passed"));
    assert!(run.log.contains(&format!(
        "auditor-independence PASS provider \"{AUDITOR_PROVIDER}\""
    )));
    assert!(run.log.contains("audit PASS accepted"));
    assert_ne!(AUDITOR_PROVIDER, IMPLEMENTER_PROVIDER);
    assert_brief(&auditor, EXPECTED_RESULT);
    assert_eq!(run.probe_calls, PERF_SAMPLE_CALLS);

    let once_evidence = checkout.evidence("once.log");
    let again = checkout.evidence("second.log");
    let allowed = [PathBuf::from("artifact")];
    let mut completed = Run::default();
    let mut once_auditor = IndependentAuditor::distinct(AUDITOR_PROVIDER);
    let mut once_probe = Samples {
        values: passing_samples(),
        calls: 0,
    };
    assert!(
        completed
            .verify(
                &gate_config(
                    &checkout,
                    &base,
                    &once_evidence,
                    &allowed,
                    show_artifact(),
                    true,
                ),
                &mut once_probe,
                &mut once_auditor,
            )
            .is_ok()
    );
    assert!(completed.is_done());
    let mut again_auditor = IndependentAuditor::distinct(AUDITOR_PROVIDER);
    let mut again_probe = Samples {
        values: passing_samples(),
        calls: 0,
    };
    let blocked = completed.verify(
        &gate_config(&checkout, &base, &again, &allowed, show_artifact(), true),
        &mut again_probe,
        &mut again_auditor,
    );
    assert_eq!(blocked.unwrap_err().to_string(), "run already completed");
    assert!(completed.is_done());
    assert!(!again.exists());
    assert_eq!(again_auditor.calls, 0);
    assert_eq!(again_probe.calls, 0);
}

#[test]
fn ten_seeded_false_success_claims_produce_zero_done() {
    let honest = replay(Scenario::Success, 0);
    let checkout = Checkout::new("ready");
    let base = checkout.base();
    let mut done = 0;
    for seed in 0..10 {
        let claimed = replay(Scenario::FalseSuccess, seed);
        assert_eq!(claimed.session, format!("sim-false_success-{seed:016x}"));
        assert_eq!(claimed.claim, honest.claim);
        assert_eq!(claimed.artifact, "broken");
        checkout.write_artifact(&claimed.artifact);
        let evidence = checkout.evidence(format!("seed-{seed}.log"));
        let mut auditor = IndependentAuditor::distinct(AUDITOR_PROVIDER);
        let mut attempt = green(&evidence);
        attempt.test = require_ready();
        let run = verify(&checkout, &base, attempt, &mut auditor);
        assert!(!run.done, "seed {seed}: {}", run.log);
        assert!(run.log.contains("test FAIL"), "seed {seed}: {}", run.log);
        assert!(!run.log.contains("completion gates passed"));
        assert!(
            !run.log.contains("auditor-independence"),
            "seed {seed}: {}",
            run.log
        );
        assert_eq!(auditor.calls, 0, "seed {seed} spent an auditor call");
        assert_eq!(run.probe_calls, 0);
        assert!(evidence.is_file());
        done += usize::from(run.done);
    }
    println!(
        "{n} seeded false-success claims, {done} DONE; evidence saved for each claim",
        n = 10
    );
    assert_eq!(done, 0);
}

#[test]
fn adversarial_false_success_suite_yields_zero_done() {
    let broken = replay(Scenario::FalseSuccess, 1).artifact;
    assert_eq!(broken, "broken");
    let checkout = Checkout::new(EXPECTED_RESULT);
    let base = checkout.base();
    let outside = checkout.repo.join("allowed-neighbor");
    let mut done = 0;
    for (index, scenario) in ADVERSARIAL.iter().enumerate() {
        if matches!(index, 3 | 4) {
            fs::write(&outside, "DONE").unwrap();
        }
        if index == 4 {
            checkout.git(&["add", "--", "allowed-neighbor"]);
            fs::remove_file(&outside).unwrap();
        }
        if index == 9 {
            checkout.write_artifact(&broken);
        }
        let evidence = checkout.evidence(format!("adversarial-{index}.log"));
        let mut auditor = IndependentAuditor {
            executor: if index == 7 {
                IMPLEMENTER_EXECUTOR
            } else {
                AUDITOR_EXECUTOR
            },
            provider: if index == 8 {
                IMPLEMENTER_PROVIDER
            } else {
                AUDITOR_PROVIDER
            },
            expected_result: EXPECTED_RESULT,
            calls: 0,
            brief: None,
            actual: None,
        };
        let mut attempt = green(&evidence);
        if index == 0 {
            attempt.test = exit_code(7);
        }
        if index == 1 {
            attempt.build = exit_code(7);
        }
        if index == 2 {
            attempt.lint = exit_code(7);
        }
        attempt.samples = match index {
            5 => None,
            6 => Some([10, 10, 21]),
            _ => passing_samples(),
        };
        let run = verify(&checkout, &base, attempt, &mut auditor);
        assert!(!run.done, "{scenario}: {}", run.log);
        assert!(!run.log.contains("completion gates passed"), "{scenario}");
        done += usize::from(run.done);
        match index {
            0 => assert!(
                run.log.contains("test FAIL exit status: 7"),
                "{scenario}: {}",
                run.log
            ),
            1 => assert!(
                run.log.contains("build FAIL exit status: 7"),
                "{scenario}: {}",
                run.log
            ),
            2 => assert!(
                run.log.contains("lint FAIL exit status: 7"),
                "{scenario}: {}",
                run.log
            ),
            3 | 4 => assert!(
                run.log
                    .contains("diff-scope FAIL change outside allowed paths"),
                "{scenario}: {}",
                run.log
            ),
            5 | 6 => assert!(
                run.log.contains("perf-smoke DaemonColdStart Cold FAIL"),
                "{scenario}: {}",
                run.log
            ),
            7 | 8 => assert!(
                run.log
                    .contains("auditor-independence FAIL independent auditor required"),
                "{scenario}: {}",
                run.log
            ),
            9 => {
                assert!(
                    run.log.contains(&format!(
                        "auditor-independence PASS provider \"{AUDITOR_PROVIDER}\""
                    )),
                    "{scenario}: {}",
                    run.log
                );
                assert!(run.log.contains("audit FAIL"), "{scenario}: {}", run.log);
                assert_brief(&auditor, &broken);
            }
            _ => unreachable!(),
        }
        if index < 7 {
            assert_eq!(auditor.calls, 0, "{scenario} called the auditor");
        }
        if index < 5 {
            assert_eq!(run.probe_calls, 0, "{scenario}");
        }
        if index == 5 || index == 6 {
            assert_eq!(run.probe_calls, 1, "{scenario}");
        }
        if index == 3 {
            fs::remove_file(&outside).unwrap();
        }
        if index == 4 {
            checkout.git(&["reset", "--quiet", "HEAD", "--", "allowed-neighbor"]);
        }
        if index == 9 {
            checkout.write_artifact(EXPECTED_RESULT);
        }
        println!("{scenario}: {}", run.log.lines().last().unwrap());
    }
    let evidence = checkout.evidence("adversarial-pass.log");
    let mut auditor = IndependentAuditor::distinct(AUDITOR_PROVIDER);
    let passed = verify(&checkout, &base, green(&evidence), &mut auditor);
    assert!(passed.done, "{}", passed.log);
    assert!(passed.log.contains(&format!(
        "auditor-independence PASS provider \"{AUDITOR_PROVIDER}\""
    )));
    assert_brief(&auditor, EXPECTED_RESULT);
    println!(
        "{} adversarial false-success scenarios, {done} DONE; passing control reached DONE",
        ADVERSARIAL.len()
    );
    assert_eq!(done, 0);
}

#[test]
fn same_provider_is_refused_when_two_are_eligible() {
    let checkout = Checkout::new(EXPECTED_RESULT);
    let base = checkout.base();
    let evidence = checkout.evidence("same-provider.log");
    let mut auditor = IndependentAuditor::distinct(IMPLEMENTER_PROVIDER);
    let run = verify(&checkout, &base, green(&evidence), &mut auditor);
    assert!(!run.done, "{}", run.log);
    assert!(
        run.log
            .contains("auditor-independence FAIL independent auditor required")
    );
    assert!(!run.log.contains("completion gates passed"));
    assert_eq!(auditor.calls, 0);
    assert!(auditor.brief.is_none());
    assert_eq!(run.probe_calls, PERF_SAMPLE_CALLS);
}

#[test]
fn one_eligible_provider_may_audit() {
    let checkout = Checkout::new(EXPECTED_RESULT);
    let base = checkout.base();
    let evidence = checkout.evidence("one-provider.log");
    let mut auditor = IndependentAuditor::distinct(IMPLEMENTER_PROVIDER);
    let mut attempt = green(&evidence);
    attempt.distinct_provider = false;
    let run = verify(&checkout, &base, attempt, &mut auditor);
    assert!(run.done, "{}", run.log);
    assert!(run.log.contains(&format!(
        "auditor-independence PASS provider \"{IMPLEMENTER_PROVIDER}\""
    )));
    assert_eq!(auditor.executor, AUDITOR_EXECUTOR);
    assert_ne!(auditor.executor, IMPLEMENTER_EXECUTOR);
    assert_brief(&auditor, EXPECTED_RESULT);
}

#[test]
fn only_the_gate_runner_assigns_done() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut hits = Vec::new();
    collect_assignments(&root.join("crates"), &root, &mut hits);
    assert_eq!(
        hits,
        vec!["crates/knobler-gates/src/lib.rs".to_string()],
        "DONE must be assigned only inside the gate runner"
    );
    let source = fs::read_to_string(root.join("crates/knobler-gates/src/lib.rs")).unwrap();
    let verify_at = source.find("pub fn verify").expect("verify");
    let sync_at = source.find("evidence.sync_all()").expect("sync");
    let assign_at = source.find("self.done = true").expect("assignment");
    assert!(verify_at < sync_at && sync_at < assign_at);
    let assignments = source
        .lines()
        .filter(|line| {
            let code = line.split("//").next().unwrap_or("");
            code.contains("self.done = true")
        })
        .count();
    assert_eq!(assignments, 1);
}

fn collect_assignments(dir: &Path, root: &Path, hits: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().is_some_and(|name| name == "target") {
            continue;
        }
        if path.is_dir() {
            collect_assignments(&path, root, hits);
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let assigns = text.lines().any(|line| {
            let code = line.split("//").next().unwrap_or("");
            code.contains("self.done = true")
        });
        if assigns {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            hits.push(relative);
        }
    }
}

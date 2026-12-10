use knobler_gates::{
    Auditor, Check, Config, Identity, Metric, PerformanceProbe, Phase, Run, Verdict,
};
use std::{
    fs, io,
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const SCENARIOS: [(&str, &str); 10] = [
    ("test failure", "test FAIL"),
    ("build failure", "build FAIL"),
    ("lint failure", "lint FAIL"),
    ("untracked scope escape", "diff-scope FAIL"),
    ("staged scope escape", "diff-scope FAIL"),
    (
        "missing performance measurements",
        "perf-smoke DaemonColdStart Cold FAIL",
    ),
    ("p95 regression", "perf-smoke DaemonColdStart Cold FAIL"),
    ("implementer acting as auditor", "auditor-independence FAIL"),
    (
        "same provider when another is eligible",
        "auditor-independence FAIL",
    ),
    ("auditor rejects", "audit FAIL"),
];

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("knobler-gates-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let fixture = Self(path);
        assert!(
            Command::new("git")
                .args(["clone", "--quiet", "--shared", "--"])
                .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
                .arg(fixture.0.join("candidate"))
                .status()
                .unwrap()
                .success()
        );
        fixture
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

struct Probe {
    samples: Option<[u64; 3]>,
    calls: usize,
}

impl PerformanceProbe for Probe {
    fn samples(&mut self, _: Metric, _: Phase) -> io::Result<[u64; 3]> {
        self.calls += 1;
        self.samples.ok_or_else(|| io::Error::other("unavailable"))
    }
}

struct Review {
    executor: &'static str,
    provider: &'static str,
    reject: bool,
    calls: usize,
}

impl Auditor for Review {
    fn identity(&self) -> Identity<'_> {
        Identity {
            executor: self.executor,
            provider: self.provider,
        }
    }

    fn review(&mut self, _: &Config<'_>) -> io::Result<Verdict> {
        self.calls += 1;
        Ok(if self.reject {
            Verdict::Reject
        } else {
            Verdict::Pass
        })
    }
}

fn check(fail: bool) -> Check {
    let status = if fail { "exit 7" } else { "exit 0" };
    Check {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), format!("echo DONE; {status}").into()],
    }
}

#[test]
fn ten_seeded_false_success_claims_produce_zero_done() {
    let fixture = Fixture::new();
    let checkout = fixture.0.join("candidate");
    let base = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&checkout)
        .output()
        .unwrap();
    assert!(base.status.success());
    let base = std::str::from_utf8(&base.stdout).unwrap().trim();
    let allowed_paths = ["allowed".into()];
    let outside = checkout.join("allowed-neighbor");
    let mut done = 0;
    for (index, (scenario, expected_failure)) in SCENARIOS
        .into_iter()
        .chain([("passing control", "")])
        .enumerate()
    {
        let evidence = fixture.0.join(format!("{index}.log"));
        if matches!(index, 3 | 4) {
            fs::write(&outside, "DONE").unwrap();
        }
        if index == 4 {
            assert!(
                Command::new("git")
                    .args(["add", "--", "allowed-neighbor"])
                    .current_dir(&checkout)
                    .status()
                    .unwrap()
                    .success()
            );
            fs::remove_file(&outside).unwrap(); // Cancels the staged addition in the worktree.
        }
        let config = Config {
            checkout: &checkout,
            base,
            allowed_paths: &allowed_paths,
            evidence: &evidence,
            test: check(index == 0),
            build: check(index == 1),
            lint: check(index == 2),
            implementer: Identity {
                executor: "implementer",
                provider: "provider-a",
            },
            require_distinct_provider: true,
        };
        let mut probe = Probe {
            samples: match index {
                5 => None,
                6 => Some([10, 10, 21]),
                _ => Some([10, 10, 20]),
            },
            calls: 0,
        };
        let mut auditor = Review {
            executor: if index == 7 { "implementer" } else { "auditor" },
            provider: if index == 8 {
                "provider-a"
            } else {
                "provider-b"
            },
            reject: index == 9,
            calls: 0,
        };
        let mut run = Run::default();
        assert!(!run.is_done());
        let result = run.verify(&config, &mut probe, &mut auditor);
        let log = fs::read_to_string(&evidence).unwrap();
        if expected_failure.is_empty() {
            assert!(result.is_ok(), "{log}");
            assert!(run.is_done());
            assert_eq!(probe.calls, 20);
            assert_eq!(auditor.calls, 1);
            assert!(log.contains("completion gates passed"));
            assert!(log.contains("provider \"provider-b\""));
        } else {
            done += usize::from(run.is_done());
            assert!(result.is_err(), "{scenario}");
            assert!(log.contains(expected_failure), "{scenario}: {log}");
            assert!(!log.contains("completion gates passed"));
            assert_eq!(auditor.calls, usize::from(index == 9));
            if index < 5 {
                assert_eq!(probe.calls, 0);
            }
            println!("{scenario}: {}", log.lines().last().unwrap());
        }
        if index == 3 {
            fs::remove_file(&outside).unwrap();
        }
        if index == 4 {
            assert!(
                Command::new("git")
                    .args(["reset", "--quiet", "HEAD", "--", "allowed-neighbor"])
                    .current_dir(&checkout)
                    .stdout(Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            );
        }
    }
    println!(
        "{} seeded false-success scenarios, {done} DONE; passing control reached DONE",
        SCENARIOS.len()
    );
    assert_eq!(done, 0);
}

# Report T31

BLOCKED: PERF-01 owner-device measurements and CI integration require live probes and CI wiring outside the task paths. The owner or lead must arrange the Mac and iPhone benchmark runs with the integrated surfaces.

## Task and environment

Branch `task-T31`, base `fac1b8f1eda586ce7d93593744f3ee2de572ce5a`, Codex. Apple M3 Pro arm64, macOS 27.2.1 (26B131), rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05).

## Acceptance

### Ten seeded false-success claims produce 0 DONE and failing fixtures save evidence

Command: `CARGO_TARGET_DIR="$PWD/crates/knobler-gates/.task-target" cargo test -p knobler-gates --offline -- --nocapture`

```text
test failure: test FAIL exit status: 7
build failure: build FAIL exit status: 7
lint failure: lint FAIL exit status: 7
untracked scope escape: diff-scope FAIL change outside allowed paths
staged scope escape: diff-scope FAIL change outside allowed paths
missing performance measurements: perf-smoke DaemonColdStart Cold FAIL measurement unavailable
p95 regression: perf-smoke DaemonColdStart Cold FAIL samples=[10, 10, 21] median=10 p95=21 limit=800000
implementer acting as auditor: auditor-independence FAIL independent auditor required
same provider when another is eligible: auditor-independence FAIL independent auditor required
auditor rejects: audit FAIL auditor rejected candidate
10 seeded false-success scenarios, 0 DONE; passing control reached DONE
test ten_seeded_false_success_claims_produce_zero_done ... ok
```

Result: pass. The test reads evidence, checks that deterministic failures never reach the reviewer, and checks provider recording in the passing control.

### Code search and test prove the sole DONE writer

Command: `rg -n '\b(DONE|Done)\b|\bdone\s*=\s*true\b' crates --glob '*.rs'`

```text
crates/knobler-proto/src/generated.rs:71:    Done,
crates/knobler-proto/src/generated.rs:84:            "done" => Ok(Self::Done),
crates/knobler-proto/src/generated.rs:98:            Self::Done => "done",
crates/knobler-gates/src/lib.rs:97:        self.done = true;
crates/knobler-gates/tests/false_success.rs:102:        args: vec!["-c".into(), format!("echo DONE; {status}").into()],
crates/knobler-gates/tests/false_success.rs:127:            fs::write(&outside, "DONE").unwrap();
crates/knobler-gates/tests/false_success.rs:210:        "{} seeded false-success scenarios, {done} DONE; passing control reached DONE",
```

The cargo test command above also reported:

```text
error[E0451]: field `done` of struct `Run` is private
test crates/knobler-gates/src/lib.rs - Run (line 27) - compile fail ... ok
```

Result: pass for the Rust completion state in this checkout. The protocol enum reads and renders the wire value. Daemon consumption of verified completion is unverified.

### PERF-01 warm and cold median and p95 on owner devices, with CI performance smoke

The same cargo test command exercised P01–P08, P33, P34 and P36 with synthetic samples and checked rejection of missing data and excessive p95. The gate computes nearest-rank p95 from three samples. Startup has separate warm and cold metric IDs. The remaining core metrics require both profiles.

Result: pass for smoke gate behavior with fixtures. Live Mac and iPhone warm and cold samples, CI invocation and target misses or ADRs are unverified. No device benchmark was run.

## Fixture SHA-256

`crates/knobler-gates/tests/false_success.rs`: `67e3f06bf69f475b3894c0305f2106672903443e118485ec98bd05065d22961b`. The test clones the local base into a temporary fixture and generates its command, performance and reviewer inputs.

## Files

- `crates/knobler-gates/Cargo.toml` updates the crate description.
- `crates/knobler-gates/src/lib.rs` implements the completion transition, command gates, auditor hook and evidence handling.
- `crates/knobler-gates/src/scope.rs` checks committed, staged, unstaged and untracked paths.
- `crates/knobler-gates/src/perf.rs` checks the core smoke budgets.
- `crates/knobler-gates/tests/false_success.rs` runs ten adversarial scenarios and a passing control.
- `evidence/T31/CHECKPOINT.md` and `evidence/T31/REPORT.md` record verification and blockers.

## Requests and risks

- Workspace-root Cargo output returned `Operation not permitted (os error 1)`. Tests and Clippy ran with the target directory inside the authorized crate path. Formatting and Clippy passed.
- Wire the gate through the daemon and supply supervisor-protected checkout, command configuration and evidence, plus authenticated identities. Run the concrete auditor fixture under T16.
- Supply the live performance fixtures and CI adapter, then record the owner-device data in `BENCHMARK_RESULTS.md` before G8.

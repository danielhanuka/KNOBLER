# Review T48 — OpenCode GPT-6 Luna (implementer: deepseek:deepseek/deepseek-v4-pro)

## 1. Rebuilt from the task branch

Revision: `a1e47cd473a703c2d577516f6489eb92cff18edd` (`task-T48`). Toolchain observed: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`.

Command: `cargo test -p knobler-manager`

Observed deciding output (verbatim):

```text
running 9 tests
... test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 22 tests
... test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 10 tests
... test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 12 tests
... test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
running 11 tests
... test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

All 64 manager tests passed. `cargo clippy -p knobler-manager --all-targets -- -D warnings` exited 0 (`Finished dev profile`); `cargo fmt -p knobler-manager -- --check` exited 0 (no output).

## 2. Acceptance clauses rerun

### Clause 1: scripted sim window, oversized plan split/deferred as proposal says — PASS

Command: `cargo test -p knobler-manager --test quota -- --nocapture` (also reran the package suite above).

Observed output (verbatim deciding lines):

```text
test sim_scripted_window_defers_and_resumes_without_owner_action_or_duplicate ... ok
test oversized_proposal_splits_and_resumes_once_after_reset_without_owner_action ... ok
```

The end-to-end sim test ingests the sim provider's typed exhaustion event, checks the proposal says four steps are deferred in two batches at the reset and following reset, then verifies each batch is released on its scheduled reset.

### Clause 2: queued work resumes after reset with no owner action or duplicate step — PASS

Command: `cargo test -p knobler-manager --test quota -- --nocapture`

Observed output (verbatim deciding lines):

```text
test sim_scripted_window_defers_and_resumes_without_owner_action_or_duplicate ... ok
test repeated_dispatch_and_completion_never_duplicate_a_step ... ok
test a_quota_miss_requeues_for_the_next_reset_without_retry ... ok
test a_superseded_plan_is_never_released ... ok
```

The sim scenario itself checks successive scheduled resets without a second approval, then checks repeated ticks return empty. Focused adversarial reruns are listed in section 4.

### Clause 3: forecast error on recorded benchmark is reported — PASS

Command: `cargo test -p knobler-manager --test quota forecast_error_on_the_recorded_benchmark_is_reported -- --exact --nocapture && shasum -a 256 crates/knobler-manager/tests/fixtures/forecast_benchmark.txt`

Observed output (verbatim):

```text
BENCHMARK rows=5 samples=5 abs_error_units=0 actual_units=16 error_percent=Some(0)
test forecast_error_on_the_recorded_benchmark_is_reported ... ok

428d0589d12dc984c51c05b451599dc473ca19fcfa5872fc298e5c8e65bbda92  crates/knobler-manager/tests/fixtures/forecast_benchmark.txt
```

The fixture contains five recorded goals; test execution runs the sim provider and records forecast versus accepted usage. Reported aggregate error is 0% (0 absolute units / 16 actual units). This is a deterministic sim benchmark, not evidence of real-provider forecast accuracy.

The work-text assertion “a quota miss is never turned into spend” was also checked: `sim_typed_event_and_receipts_learn_window_and_reset` verifies the exhausted sim returns `Err(ErrorKind::QuotaExhausted)` for another send; `a_quota_miss_requeues_for_the_next_reset_without_retry` passes. The reviewed quota module has no provider-selection or billing fallback path.

## 3. Scope

Command: `python3 scripts/plan.py scope T48`

Output (verbatim):

```text
9 files changed, 0 out of scope
```

## 4. Adversarial probe

Tried duplicate dispatch/completion and a delayed scheduler tick attempting to release multiple missed windows, plus a quota-miss requeue:

Commands:

```text
cargo test -p knobler-manager --test quota repeated_dispatch_and_completion_never_duplicate_a_step -- --exact --nocapture
cargo test -p knobler-manager --test quota a_late_tick_never_releases_more_than_one_window -- --exact --nocapture
cargo test -p knobler-manager --test quota a_quota_miss_requeues_for_the_next_reset_without_retry -- --exact --nocapture
```

Each command returned `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 11 filtered out`. The repeated-dispatch test returned no already released or completed step; the late-tick test released only one window's two steps and no steps on an immediate repeated tick; quota miss waits for reset and requeues without retry.

## 5. Defects

No defect found in the task's acceptance clauses or task paths. The benchmark is sim-only and deterministic; its 0% error should not be read as validated accuracy against non-sim provider receipts.

### Open at requirement level

- This task adds a quota facade/module, but it is not wired into the daemon scheduler/tick, `quota.status`, durable queue persistence or actual host keep-awake behavior.
- Forecast is exposed through `QuotaProposal`; it is not added to the existing `Manager::Proposal` surface.
- These integration items are outside this task's acceptance/write paths and do not change this task verdict.

VERDICT: PASS

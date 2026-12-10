# Report T48 (attempt 3)

1. Task T48, branch `task-T48`, base revision `175f7cf` (after attempt 2; attempt 1 `75cdbce`, review `f8805dc`, attempt 2 `d5a84bf`). Tool and model: OpenCode, DeepSeek V4 Pro (deepseek:deepseek/deepseek-v4-pro).

2. Environment: Darwin (macOS), `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`. Build and tests ran in this worktree (no sandbox denial this session).

3. Acceptance

   - Clause: **"on the sim provider with scripted windows, a plan larger than the window is split or deferred as the proposal said"**
     - Command: `cargo test -p knobler-manager --test quota`
     - Deciding tests: `sim_scripted_window_defers_and_resumes_without_owner_action_or_duplicate` (new this attempt; drives the sim provider's typed `quota_exhausted` event), `oversized_proposal_splits_and_resumes_once_after_reset_without_owner_action` (split), `unknown_period_releases_one_window_then_waits_for_a_learned_reset`, `a_late_tick_never_releases_more_than_one_window`.
     - Output (verbatim tail):
       ```text
       running 12 tests
       test sim_scripted_window_defers_and_resumes_without_owner_action_or_duplicate ... ok
       test oversized_proposal_splits_and_resumes_once_after_reset_without_owner_action ... ok
       ...
       test result: ok. 12 passed; 0 failed
       ```
     - Result: **pass**

   - Clause: **"queued work resumes after the reset with no owner action and no duplicate step"**
     - Command: `cargo test -p knobler-manager --test quota`
     - Deciding tests: `repeated_dispatch_and_completion_never_duplicate_a_step`, `a_superseded_plan_is_never_released`, `a_quota_miss_requeues_for_the_next_reset_without_retry`, `a_ledger_exhaustion_with_a_later_reset_holds_queued_work`, and the resume half of the new sim test.
     - Output: `test result: ok. 12 passed; 0 failed`
     - Result: **pass**

   - Clause: **"forecast error on the recorded benchmark is reported"**
     - Command: `cargo test -p knobler-manager --test quota -- --nocapture`
     - Deciding test: `forecast_error_on_the_recorded_benchmark_is_reported` (fixture `tests/fixtures/forecast_benchmark.txt`, 5 goals; the forecaster's projection is scored against units the sim provider actually accepted).
     - Output (verbatim):
       ```text
       BENCHMARK rows=5 samples=5 abs_error_units=0 actual_units=16 error_percent=Some(0)
       test forecast_error_on_the_recorded_benchmark_is_reported ... ok
       ```
     - Result: **pass** (0% error / 0 absolute units over 16 actual units — honest for the sim, which accepts exactly one included turn per step; the recorder reports non-zero error when receipts diverge, and the figure is surfaced in the proposal forecast and Hebrew summary).

   - Work text: **"a quota miss is never turned into spend"**
     - `sim_typed_event_and_receipts_learn_window_and_reset` asserts the sim returns `Err(ErrorKind::QuotaExhausted)` on a send after exhaustion; `report_quota_miss` requeues to the next reset with no retry and no fallback provider; the module contains no provider-selection, billing or retry code.
     - Result: **pass**

   - Whole-crate regression: `cargo test -p knobler-manager` -> unit 9, orchestration 22, parallel 10, quota 12, routing 11 (64 tests) all pass; `cargo clippy -p knobler-manager --all-targets -- -D warnings` clean; `cargo fmt -p knobler-manager -- --check` clean.

4. Fixture hashes (sha256):
   - `crates/knobler-manager/tests/fixtures/forecast_benchmark.txt` = `428d0589d12dc984c51c05b451599dc473ca19fcfa5872fc298e5c8e65bbda92`

5. Files added or changed (vs main merge-base):
   - `crates/knobler-manager/src/lib.rs` (+1: `pub mod quota;`)
   - `crates/knobler-manager/src/quota/mod.rs` (new, 841 lines: `QuotaLedger`, `QuotaScheduler`, `QuotaManager`, `QuotaForecast`, `SchedulePolicy`, `parse_utc_epoch`)
   - `crates/knobler-manager/tests/quota.rs` (new, 12 tests; +53 this attempt)
   - `crates/knobler-manager/tests/fixtures/forecast_benchmark.txt` (new)
   - `evidence/T48/{CHECKPOINT.md,CHECKS.txt,REPORT.md,REVIEW.md,probe.rs}`

6. Requests (outside the task's paths — no `Operation not permitted` this session):
   - Daemon wiring: the quota facade is not yet driven by a daemon tick, a `quota.status` endpoint, real keep-awake or persistence; and the forecast is not added to `Manager::Proposal` (manager.rs / daemon are outside T48 paths). Suggest a follow-up task.
   - Ledger/queue are memory-only (a daemon restart loses queued work); `forecast` reserves nothing (two concurrent proposals can be promised the same remaining units). Both are outside ORC-11 and the `Accept:` clause; listed for the record.
   - `CHECKS.txt` (supervisor's `sh scripts/ci.sh --fast`) ends `ci: FAIL` at `-p knobler-learn --test intel` — a crate outside T48's write paths and unrelated to this task.

7. Open risks and next action:
   - Quiet hours are evaluated in UTC and `keep_awake: true` overrides them (documented on `SchedulePolicy`).
   - Next: independent review of this branch (a different agent/model), then supervisor checks/merge.

8. Attempt 4: no code change. Re-ran manager tests (64 pass), clippy, fmt, scope: all clean. The `CHECKS.txt` failure in `knobler-policy --test redact_acceptance` (outside T48 paths) passed 6/6 when rerun alone; likely a load-sensitive performance test. The review in `REVIEW.md` is of attempt 1 and is superseded.

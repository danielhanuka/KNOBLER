# Report T45

1. Task T45 (role orchestration: ORC-04 mid-task switch, ORC-10 cascade/critique/race, LRN-03 learned router), branch `task-T45`, base main `ab19b6d`. Attempt 3, DeepSeek V4 Pro (deepseek/deepseek-v4-pro). Original implementer: Claude Sonnet 5.5 (continued from a cut-off Grok session); attempt 2 reviewer DeepSeek V4 Pro returned `VERDICT: PASS` with one non-blocking robustness defect. This attempt keeps that work, fixes the defect, and re-verifies.

2. Environment: macOS (Darwin 27.2.0), rustc 1.100.1 (2026-11-25), cargo 1.100.1. `ci.sh --fast` needs `KNOBLER_PROBE_SCRATCH` under `$HOME` for an unrelated knobler-sandbox test.

3. Acceptance

 - Clause: "mid-task switch preserves plan, diff and receipts."
   Command: `cargo test -p knobler-manager --test routing`
   Output: `test orc04_switch_after_quota_preserves_plan_diff_and_receipts_and_records_statistics ... ok` and `test result: ok. 11 passed; 0 failed`.
   The sim provider runs dry, `routing::switch_on_quota` picks the eligible successor (never the paid or unknown adapter), the package is checked for the approved plan, diff, receipts, open questions and the compiled harness digest (`verify_switch`; wrong digest, wrong plan and a broken diff are refused). Result: pass.

 - Clause: "a race yields exactly one DONE."
   Same command. `test orc10_a_race_yields_exactly_one_done_and_stores_the_others ... ok`, `test a_race_refuses_paid_unknown_or_duplicate_contenders ... ok`. Three contenders in separate worktrees; the first finisher that passes every gate lands (`branch.landed == ["S1"]`); the others are stored as alternatives with diffs; no passing contender gives no DONE. Result: pass.

 - Clause: "statistics rows exist for every completed step."
   Same command, asserted inside the orc04 test (`rows_from_report`): a row per step that ran to a verdict; verified rows equal the Done count, the rejected step carries `failure=gate-fail`. Result: pass.

 - Requirement checks (all `ok` in the same suite): `orc10_cascade_lowers_quota_use_without_lowering_verified_completion` (quota 9 vs 20, 4/4 verified both; the gate, not the model's claim, triggers escalation), `quota_error_is_not_retried_and_moves_to_the_next_eligible_rung`, `lrn03_router_follows_verified_outcomes_or_stays_on_the_baseline`, `utility_calls_go_local_only_where_measured_adequate`, `rules_offer_only_eligible_rungs`, `critique_goes_to_a_different_family`, `switch_pauses_when_no_eligible_allowed_adapter_has_quota`.

 - New in this attempt (fix for the reviewer's §5 defect): `learned_choice_never_returns_an_ineligible_baseline` — `test result: ok` (11th test). The learned router now always returns an eligible adapter even when the baseline is itself ineligible.

 - `cargo test -p knobler-manager`: 7 (lib) + 22 (orchestration) + 10 (parallel) + 11 (routing) passed, 0 failed. `cargo clippy -p knobler-manager --all-targets -- -D warnings`: `Finished`, no warnings. `python3 scripts/plan.py scope T45`: `12 files changed, 0 out of scope`.

 - Limits (not claimed, marked unverified): LRN-03 "beats the fixed-rule baseline on the internal benchmark" is exercised only on a synthetic stats table, not a real benchmark; local-model adequacy numbers are inputs, not measured here.

4. Fixtures: none beyond the sim provider's own scenarios.

5. Files:
 - `crates/knobler-manager/src/routing.rs` (new; 617→~628 lines incl. the `learned_choice` fix)
 - `crates/knobler-manager/src/lib.rs` (module), `crates/knobler-manager/Cargo.toml` (knobler-proto dep)
 - `crates/knobler-manager/tests/routing.rs` (new; 775→~810 lines incl. one added test)
 - `Cargo.lock` (one line, regenerated)
 - `evidence/T45/{CHECKPOINT,CHECKS.txt,REPORT,REVIEW}.md`, `evidence/T45/adversarial/**`

6. Requests:
 - `Cargo.lock` gained `knobler-proto` under knobler-manager; regenerate at merge.
 - MEMORY: `sh scripts/ci.sh --fast` fails intermittently under full `cargo test --workspace` parallel load in timing-sensitive tests of crates T45 does not touch — `crates/knobler-learn/tests/intel.rs::pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew` (baselined 0 under load) and `crates/knobler-policy/tests/redact_acceptance.rs::one_megabyte_scan_meets_p37_performance_target` (P37 timing target missed under load). Both pass in isolation. A supervisor re-check that lands on one of these is a flake, not a per-task defect.

7. Open risks:
 - The race finish order depends on thread timing (test uses 120/400 ms delays).
 - The learned router, cascade and utility routing are library functions not yet wired to a daemon call site.

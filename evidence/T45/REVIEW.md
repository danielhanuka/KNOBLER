# Review T45 — Claude Sonnet 5.5 (implementer: deepseek/deepseek-v4-pro), attempt 3 review
1. Rebuilt from branch task-T45 at fcf90df. `cargo test -p knobler-manager` -> 7 + 22 + 10 + 11 passed, 0 failed. `cargo clippy -p knobler-manager --all-targets -- -D warnings` -> Finished, no warnings. CHECKS.txt: `ci: PASS in 130s (--fast)`.
2. Accept clauses, rerun by me (`cargo test -p knobler-manager --test routing`, 11 passed):
   - mid-task switch preserves plan, diff, receipts: `orc04_switch_after_quota_preserves_plan_diff_and_receipts_and_records_statistics ... ok`, plus `orc04_handoff_package_is_complete_and_history_shows_the_diff ... ok` (parallel suite). pass.
   - race yields exactly one DONE: `orc10_a_race_yields_exactly_one_done_and_stores_the_others ... ok`, `a_race_refuses_paid_unknown_or_duplicate_contenders ... ok`. pass.
   - statistics rows for every completed step: asserted in the orc04 test. pass.
   - Cascade quota < baseline at equal verified completion: `orc10_cascade_lowers_quota_use_without_lowering_verified_completion ... ok`. LRN-03: `lrn03_router_follows_verified_outcomes_or_stays_on_the_baseline ... ok`.
3. Scope: `python3 scripts/plan.py scope T45` -> `12 files changed, 0 out of scope`.
4. Adversarial: `cd evidence/T45/adversarial && cargo run --quiet` -> `ADVERSARIAL: PASS`. It covers a race where early finishers fail and only the last passes (one DONE, others stored as alternatives), tampered receipt digest and harness digest (rejected), learned router with a perfect ineligible paid record (never chosen), quota switch with only paid/unknown adapters (Pause, no paid fallback), and metered local adapter (not used for utility calls). I also read `learned_choice` (routing.rs:578-614): the ineligible-baseline gap from the earlier review is fixed, and an eligible provider is always returned.
5. Defects: none blocking.
   - Open at requirement level: LRN-03 "beats baseline on the internal benchmark" is shown only on a synthetic stats table. Local-model adequacy numbers are inputs.
   - Race finish order depends on thread timing (120/400 ms delays in the test). The exactly-one-DONE invariant does not depend on order.
VERDICT: PASS

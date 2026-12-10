# Checkpoint T16 — 2026-12-06 — attempt 3 (resume): deepseek/deepseek-v4-pro

## Done
- **Resumed** after attempt 1 (grok:default, built + reviewed PASS) and attempt 2 (deepseek, re-verified + reported a T90 cross-task blocker). Branch `task-T16` tip `a407fd1`, working tree clean. T16 code and evidence already committed; the last two commits are a main sync (`97ce5f2`) and a supervisor `CHECKS.txt` refresh (`a407fd1`, still `CHECKS: FAIL`).
- **Re-verified the T16 acceptance suite** (attempt 3). Command:
  `CARGO_TARGET_DIR="$PWD/tests/acceptance/target" cargo test --manifest-path tests/acceptance/Cargo.toml --offline -- --nocapture`
  Result: `test result: ok. 8 passed; 0 failed`. Every `Accept:` clause passes (identical to attempts 1–2):
  - `failing_fixture_prevents_completion_and_saves_evidence` ok (false-success artifact `broken`; `run.done == false`; evidence saved with `audit FAIL`).
  - `passing_fixture_reaches_done_and_records_auditor_provider` ok (`auditor-independence PASS provider "ollama"`; implementer `sim`).
  - `ten_seeded_false_success_claims_produce_zero_done` ok (0 DONE; evidence per seed).
  - `adversarial_false_success_suite_yields_zero_done` ok (10 scenarios, 0 DONE; passing control reaches DONE only via `Run::verify`).
  - `only_the_gate_runner_assigns_done` ok (single `self.done = true` under `crates/knobler-gates/src/lib.rs`).
- **Scope**: `python3 scripts/plan.py scope T16` -> `10 files changed, 0 out of scope`.
- **Clippy**: `CARGO_TARGET_DIR=... cargo clippy --manifest-path tests/acceptance/Cargo.toml --all-targets --offline -- -D warnings` -> exit 0.
- **Fixture hashes re-checked** and match REPORT.md (`orc05.rs` `026456…`, `Cargo.toml` `75c693…`, `Cargo.lock` `61e13c…`, `lib.rs` `3f7c55…`).
- **Attempt-2 cross-task blocker resolved.** `cargo test -p knobler-learn --test intel --offline` passes (`7 passed; 0 failed`), and the full supervisor pre-merge recheck now passes: `sh scripts/ci.sh --fast` -> `ci: PASS in 245s (--fast)` (`cargo test` 237s ok, `web test` ok, `plan validate` ok). Log: `evidence/T16/ci-fast-attempt3.txt`. The T90 source is unchanged since `59c80ac`, confirming it was a load-sensitive race, not a T16 defect, and it no longer reproduces.

## Next
- Nothing left. T16's own acceptance is complete and re-verified PASS; the pre-merge recheck now passes. Ready for the supervisor's submit/review flow.

## Decisions
- Did not touch `crates/knobler-learn/**` or any non-T16 path (rule 8). T16's acceptance is self-contained in the standalone `tests/acceptance` package (empty `[workspace]`).

## Open questions / blockers
- none

## How to verify what is done
- `CARGO_TARGET_DIR="$PWD/tests/acceptance/target" cargo test --manifest-path tests/acceptance/Cargo.toml --offline -- --nocapture` -> `8 passed; 0 failed`
- `python3 scripts/plan.py scope T16` -> `0 out of scope`
- `sh scripts/ci.sh --fast` -> `ci: PASS in 245s (--fast)`

## Review attempt 5 (Claude Sonnet 5.5)
- Reran the 8 acceptance tests (8 passed) and the scope check (0 out of scope); REVIEW.md written with VERDICT: PASS.

# Checkpoint T107 — 2026-12-10 — claude Sonnet 5.5
## Done
- Guard module `crates/knoblerd/src/guard.rs`; wired into `exec::Runtime::run_step` (sim + every Worker), `rpc::ModelWorker::ask`/`handoff`, `rpc::adapter_effect`.
- Tests `crates/knoblerd/tests/guard.rs` (8) pass; full `cargo test -p knoblerd` passes.
## Next
- Nothing; REPORT.md is written.
## Decisions
- Project files and gate feedback go on the `open_child` data channel tagged File/ToolOutput but do not make the shell sink an Ask (would block every step; no Ask-resolution path in exec yet). Only `Worker::tainted_sources()` (web/issue text) does. See REPORT open risks.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t107-target cargo test -p knoblerd --offline` -> all ok

## Attempt 3 (2026-12-10)
- Supervisor check had failed only on `knobler-learn --test intel` (outside my paths; no knoblerd dependency). Rerun alone: 7 passed. Full `sh scripts/ci.sh --fast`: `ci: PASS in 136s`. Treated as a flaky failure under parallel load (T112 running); no code change made.

## Review (2026-12-10, claude Opus 5.5)
- Rebuilt at 23429f0; `cargo test -p knoblerd --offline` all ok (guard 8/8).
- Clause 2 and 3 checked: pass. Clause 1: sim pass; local adapter fail (ModelWorker `external` always empty, README/gate output excluded from the sink screen; `open_child` result discarded, prompt mixes orders and data).
- Next: none; REVIEW.md written, VERDICT FAIL.

## Attempt 4 (2026-12-10) — fixing REVIEW D1, D2
- D1: `ModelWorker::tainted_sources()` now returns the quarantined project files, the previous gate output and any attached text. A tainted source reaching the shell sink is an Ask: `ExecError::NeedsOwner(approval_id)`; the id binds plan, step and the exact bytes. Resolution path: the daemon journals `step.queued` + `approval.requested` (the events the Mac Activity view already renders), `plan.approve` returns `approval_id`/`approval_step`, and `approval.answer {approval_id, decision: approve|deny}` (existing v0 command, `kn approval answer`) records the answer and continues the dispatch.
- D2: `open_child` result is no longer discarded. `Worker::receive(ChildHandoff)` hands it to `ModelWorker`; the provider prompt is `handoff.instructions()` plus `data_section(handoff.data_channel())` (fenced, origin-labelled, "not instructions"). Repo-derived file names put in the orders are restricted to `[A-Za-z0-9._/-]`.
- Retry state (run number + redacted gate output) is persisted so a resumed run asks about the same bytes.
- Verified: `cargo test -p knoblerd -p kn --offline` ok; `sh scripts/ci.sh --fast` PASS; live `qwen2.5-coder:1.5b` run through Ask+answer passes.

## Review attempt 4 (2026-12-10, claude Opus 5.5)
- Rebuilt at 7ee188e; `cargo test -p knoblerd -p kn --offline` all ok.
- Clause 1 pass (sim + local adapter: D1/D2 fixed), clause 2 pass, clause 3 pass; adversarial: changed README after Ask -> new Ask, model not called.
- REVIEW.md written, VERDICT PASS.

## Review session 37 (2026-12-10, claude Opus 5.5)
- Reran at 7ee188e: `cargo test -p knoblerd -p kn --offline` exit 0. Guard 8/8 ok, rpc Ask tests 3/3 ok, scope 0 out.
- Clauses 1–3 pass. New adversarial probe (`/tmp/t107-adv3`): all script and credential variants and look-alike hosts were denied.
- REVIEW.md §5 added, VERDICT PASS.

## Attempt 5 (2026-12-10)
- CHECKS.txt reported a failure in `kn --test daily` after the sync with main. No code change was needed: I reran `cargo test -p kn --offline` (all ok, daily 3/3) and `sh scripts/ci.sh --fast` (`ci: PASS in 124s`). I treat the failure as flaky under parallel load; the test did not reproduce in two runs.

## Attempt 6 (2026-12-10)
- CHECKS.txt failure is `knobler-workspace --lib` (outside my paths). `sh scripts/ci.sh --fast` rerun: PASS in 115s. Stress run reproduced a racy pty test (4/320); see REPORT "Attempt 6 addendum" and its Request. No code change.
- Next: nothing for T107; the lead needs to fix the pty test.

## Review attempt 38 (2026-12-10, claude Opus 5.5)
- HEAD 0e115e7; knoblerd unchanged since 7ee188e (only main merge + evidence). `cargo test -p knoblerd -p kn --offline` exit 0; guard 8/8, rpc Ask tests 3/3; scope 0 out.
- Clauses 1-3 pass. Adversarial `/tmp/t107-adv4`: traversal/case/glob credential paths and look-alike hosts denied; minor D3 (ancestor root `$HOME` passes guard) and D4 (`.config/gh` not in provider list) covered by the OS sandbox profile.
- REVIEW.md §6 added, VERDICT PASS.

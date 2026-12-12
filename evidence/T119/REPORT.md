# Report T119
1. Task T119, branch `task-T119`, Claude Code / claude-sonnet-5-5. Only `crates/knoblerd/src/rpc.rs` changed.
2. Environment: macOS (Darwin), cargo with `CARGO_TARGET_DIR` outside the worktree (the sandbox denies `target/` in it).
3. Acceptance
   - Stop then `plan.approve` refused, journal gains no step.started/Ask; after `run.resume` approve dispatches.
     `cargo test -p knoblerd --bin knoblerd -- stopped_project` -> `approve_on_a_stopped_project_is_refused_before_any_event_and_works_after_resume ... ok`. pass
   - `step.completed` carries branch and diff equal to `git diff <parent> <commit>` (sim executor, temporary git project); over-limit diff cut and marked.
     `... -- step_completed_carries` -> ok (compares to git output; `bounded_diff("שלום"x10, 7)` -> "שלו", truncated). pass
     Note: the limit test calls `bounded_diff` directly with a small limit; the event itself uses the 64 KiB limit. No event-level over-limit test.
   - (3) `resume_with_only_the_project_reads_the_stored_run` -> ok. pass
   - Full suites: `cargo test -p knoblerd` and `cargo test -p kn` all pass (33 knoblerd unit tests, 1 ignored as before).
   - `tests/installed/gate.py`: unverified (the lead runs it outside the sandbox).
   - Red check: the new tests first failed to compile (`bounded_diff` missing). I did not separately watch the stop test fail against the old code: unverified.
4. Fixtures: none.
5. Files: crates/knoblerd/src/rpc.rs (stop guard, branch/diff in step.completed, resume reads stored run, 3 tests).
6. Requests: none. No `Operation not permitted` beyond `target/` in the worktree.
7. Risks: diff is bounded to 64 KiB (STEP_DIFF_LIMIT); a replayed `plan.approve` on a stopped project is now also refused.

## Attempt 2 (fixes for REVIEW.md FAIL)
- Defect 1 (diff over the store inline limit): `STEP_DIFF_LIMIT` is now 48 KiB measured as worst-case JSON-escaped bytes (`json_cost`), leaving 16 KiB of the 64 KiB `INLINE_LIMIT` for the other fields. `bounded_diff` cuts on a char boundary by escaped size. Test `step_completed_carries_...` now also checks a quote/newline/control/Hebrew/emoji diff keeps its JSON size <= limit. The unit test for the 64 KiB raw case in the review probe is now impossible by construction; an event-level oversize run via the daemon: unverified.
- Defect 2 (resume picks wrong attempt): `WorkflowState.stopped_run_ids` records the run id each `run.stopped` named; bare `run.resume` uses it, then an inactive in-memory run, then run-1. New test `resume_with_only_the_project_uses_the_run_a_stop_named_without_a_start` -> run_id `custom`, rev 2.
- `cargo test -p knoblerd` -> all pass (34 unit tests, 1 ignored as before); `cargo fmt` applied. `tests/installed/gate.py` and `review_probe.py` rerun: unverified (need a plain shell outside the sandbox).

## Attempt 3 (fix for attempt-2 REVIEW FAIL)
- Defect: `kn run resume --project P --payload '{"run_id":"custom"}' --rev 0` after a STOP succeeded instead of `stale_revision`. Fix in `crates/knoblerd/src/rpc.rs` (`run.resume`): rev 0 means "the stored run's revision" only when the payload names no `run_id` (project-only form); a named run uses strict revision checking. The kn CLI cannot distinguish absent from explicit 0 (it sends 0 either way), so the project-only form is the one that stays lenient.
- New test `resume_naming_a_run_with_stale_revision_zero_is_refused` -> ok (error kind `stale_revision`).
- `CARGO_TARGET_DIR=$TMPDIR/t119-target cargo test -p knoblerd -p kn` -> all pass (35 knoblerd unit tests, 1 ignored as before).
- `tests/installed/gate.py`, `review_resume_restart.py`: unverified (need a plain shell outside the sandbox).
- Risk: `kn run resume --project P --payload '{"run_id":"X"}'` without `--rev` now needs the revision (as originally); the stale-revision error carries the current one.

## Attempt 4
Supervisor checks failed on host state rather than on the three T119 changes. Ollama is installed at /opt/homebrew/bin/ollama but not serving, so `kn doctor` exits 1 (an unreachable local runtime is a ✗ by T114's design) and `ollama list` fails.
Test-only fixes, no product change:
- `crates/kn/tests/acceptance.rs`: the daemon gets a PATH whose first `ollama` is a stand-in that answers `--version`.
- `crates/kn/tests/service_lan.rs`: the two LAN doctor checks fail only on ✗ lines outside the adapter lines (helper `faults_outside_adapters`). They test the phone listener.
- `crates/knoblerd/src/rpc.rs` `test_catalog`: the ollama manifest points at a stand-in that prints a model list, so `local.adapter.select` tests no longer call the host's Ollama.
Command: `CARGO_TARGET_DIR=$TMPDIR/t119-target sh scripts/ci.sh --fast`. Output: `ci: ok cargo test (109s)` ... `ci: PASS in 119s (--fast)`. `cargo test -p knoblerd --bin knoblerd` was run 6 times, 35 passed each time.
Still `unverified` here: `tests/installed/gate.py` (needs host confinement; the lead runs it outside the sandbox). CORE-07 and ORC-02 end-to-end checks remain as REVIEW.md lists them.

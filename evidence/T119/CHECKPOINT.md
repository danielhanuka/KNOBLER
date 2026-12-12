# Checkpoint T119 — 2026-12-10 — Claude Code, claude-sonnet-5-5
## Done
- (1) `plan.approve` refused (policy_denied) on a stopped project or under emergency stop, before the replay check and any append: crates/knoblerd/src/rpc.rs.
- (2) `step.completed` now carries `branch` (knobler/integration), `diff` (git diff <commit>^1 <commit>), `diff_truncated`; limit STEP_DIFF_LIMIT = 64 KiB cut on a UTF-8 boundary (`bounded_diff`).
- (3) `run.resume` with rev 0 uses the stored run's revision; without `run_id` it picks the project's stopped run (else run-1). So `kn run resume --project P` works alone.
- Tests: approve_on_a_stopped_project_is_refused_before_any_event_and_works_after_resume, step_completed_carries_the_branch_and_the_diff_of_the_landed_commit, resume_with_only_the_project_reads_the_stored_run.
## Next
- Lead runs tests/installed/gate.py outside the sandbox.
## Decisions
- No kn change needed: the daemon accepts rev 0. No proto change.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/t119-target cargo test -p knoblerd` -> all pass

## Reviewer checkpoint — Codex
- Rebuilt both binaries with `cargo build --locked -p knoblerd -p kn` using a target directory under review evidence.
- STOP acceptance rerun passed: `approve_on_a_stopped_project_is_refused_before_any_event_and_works_after_resume ... ok`.
- Installed gate attempted independently and blocked at confinement: `sandbox-exec: sandbox_apply: Operation not permitted`.
- Next: verify the serialized size of a capped diff against the journal inline limit and record the test results and verdict.
- Sim completion test passed for a normal diff and for UTF-8 truncation in the helper. The serialized large-diff probe exceeded the journal's inline limit.
- The project-only resume unit test passed for one started run. The installed CLI probe resumed `run-1` after stopping the stored `custom` attempt.
- Finished with FAIL. See REVIEW.md for reproduction and the lead's gate command.

## Attempt 2 — Claude Code, claude-sonnet-5-5
- Fixed both review defects (escaped-size diff bound 48 KiB; resume uses run id from STOP). Tests pass. See REPORT.md. Next: lead reruns gate.py and review_probe.py outside the sandbox.

## Attempt 2 review — Codex (GPT-6)
- STOP and project-only resume tests passed. An installed CLI probe confirmed custom resume across restart and operation replay.
- Normal sim diff and the UTF-8/JSON truncation test passed. Checking the oversized event in a separate sim fixture.
- Installed gate rerun returned `sandbox-exec: sandbox_apply: Operation not permitted` at confinement.
- Oversized sim event passed the byte-for-byte small diff and inline truncation checks. The full large diff was 192,221 bytes and the journal stored a 30,350-byte inline payload.
- Attempt 2 finished with FAIL. Explicit stale revision zero resumed a named stopped run. REVIEW.md contains the reproducer and the lead's installed-gate command.

## Attempt 3 — Claude Code, claude-sonnet-5-5
- Fixed review defect (stale explicit rev 0): revision 0 reads the stored revision only for the project-only form (no `run_id`); a named run is strictly checked -> `stale_revision`. Test `resume_naming_a_run_with_stale_revision_zero_is_refused`. `cargo test -p knoblerd -p kn` all pass. Next: lead reruns gate.py outside the sandbox.

## Attempt 4 — Claude Code, claude-sonnet-5-5
- The supervisor's `ci.sh --fast` failed (kn `acceptance`, then `service_lan`, then one knoblerd unit test) for one reason unrelated to the T119 code. Ollama is installed on this host but not serving, so `kn doctor` printed `✗ ollama … server is unreachable` and exited 1, and `ollama list` failed.
- Made the tests host-independent: `crates/kn/tests/acceptance.rs` puts a stand-in `ollama` first on the daemon's PATH. `crates/kn/tests/service_lan.rs` checks the doctor exit code only for faults outside the adapter lines. `rpc.rs::test_catalog` uses a stand-in `ollama list`. No product code changed.
- `sh scripts/ci.sh --fast` -> `ci: PASS in 119s`; `plan.py scope T119` -> 0 out of scope.
- Next: the lead runs tests/installed/gate.py outside the sandbox.

## Current review — Codex (GPT-6)
- Reviewed HEAD `312eb51`. Scope check reported `10 files changed, 0 out of scope`.
- Started a locked rebuild of both binaries. Next: rerun STOP, diff, CLI resume and installed gate checks against this revision.
- Locked rebuild passed. Installed gate reached confinement and exited 2 with `sandbox-exec: sandbox_apply: Operation not permitted`; the lead must rerun it in a plain shell.
- Installed CLI probe passed. A project-only resume after restart picked the custom stopped run, replay kept the original sequence, and a named resume at stale revision zero returned `stale_revision`.
- Sim completion acceptance passed. First-parent diff matched Git byte for byte. The oversized Unicode diff was 192,221 bytes, retained a 23,202-byte UTF-8 prefix, and was marked truncated in a 30,350-byte inline journal payload.
- STOP acceptance passed. The test confirmed `policy_denied`, no journal append while stopped, and dispatch after resume.
- The first combined suite hit a review harness collision at rustdoc because the copied sim test shared Cargo's target directory. Isolated the probe target and restarted the suite.
- Clean locked Rust suite and isolated oversized probe both passed. Review complete with BLOCKED for the installed gate only. See REVIEW.md for the lead's commands.

# Report T117
1. Task T117, branch `task-T117`, base 07974c7, Claude Sonnet 5.5.
2. Environment: macOS (Darwin), cargo; CARGO_TARGET_DIR=/tmp/t117-target (workspace `target` writes are denied by the sandbox).
3. Acceptance
 - Forged `step.complete` (never-planned step) and `run.resume` with forged ids refused, no `step.completed` event:
   `cargo test -p knoblerd --bin knoblerd` before fix: `run_stop_global_..._across_restart ... FAILED` (inverted test, red);
   after fix: that test passes. It asserts `not_authorized` on two step.complete calls (incl. "never-planned"), and that run.resume with `steps:[step-1,step-2]` returns `completed_steps` empty with no `step.completed` event, also on idempotent retry.
   result: pass. Note: evidence/T93/probes/ is absent in this worktree, so the original probe itself was `unverified`; the unit test reproduces its two calls.
 - Gate-passed step DONE exactly once after stop/resume: gate path (exec.rs/emit) untouched; tests/exec.rs `ten_seeded_false_successes_produce_no_done`, `a_landed_step_reports_its_own_commit_when_resumed_later` and projects.rs (plan.approved, step.started, step.completed) pass. result: pass.
 - `cargo test -p knoblerd`: 12 "test result: ok" lines, 0 FAILED, no warnings. result: pass.
4. Fixtures: none.
5. Changed: crates/knoblerd/src/rpc.rs (step.complete denied; run.resume ignores `steps`; removed dead parse_step_list; test inverted).
6. Requests: none. MEMORY: cargo in worktrees needs CARGO_TARGET_DIR outside the worktree.
7. Risks: contract docs may still describe step.complete/resume `steps`; docs are outside this task's paths.

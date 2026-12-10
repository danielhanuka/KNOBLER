# Report T111
1. Task T111, branch task-T111, base c7bd558, Claude Code / Sonnet 5.5
2. Environment: macOS (Darwin 27.2.0), cargo offline; CARGO_TARGET_DIR=$TMPDIR/target because the worktree root is not writable in the sandbox.
3. Acceptance
   - Clause: test passes under supervisor sandbox and in plain shell, assertions kept.
   - Command: `cargo test --offline --locked -p knoblerd --bin knoblerd plan_approve_preserves_paths`
   - Sandbox output: `test rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry ... ok` / `1 passed; 0 failed`
   - Sandbox result: pass
   - Plain shell: unverified (the lead runs it). Expected to pass: the daemon's approve now commits to a separate clone, so `project` stays at the seed commit and the TestPlain run has a non-empty diff.
4. Fixtures: none.
5. Changed: crates/knoblerd/src/rpc.rs — test clones `project` to `approve-project` and gives the daemon's StepExec that clone.
6. Requests: none. Writing target/ in the worktree gave Operation not permitted; used CARGO_TARGET_DIR.
7. Risk: plain-shell run unverified. In plain shell the retry branch for plan-exp is skipped (approve already landed); sandbox exercises it.

# Checkpoint T114 — 2026-12-10 — Claude Code / claude-sonnet-5-5
## Done
- Per-project step execution, no env var: `Runtime::with_step_state` (rpc.rs); `main.rs` passes `<root>/exec`; `step_exec_for` resolves the root `project.create` registered and the state `exec/<project>-<hash>`; `KNOBLER_STEP_PROJECT_ROOT` is gone.
- `project.list`, `project.open`, `conversation.create`, `conversation.models` (eligible adapters + stored selection) served in rpc.rs.
- Unknown or unimplemented method -> `unsupported` (code -32601), built by hand (not in the frozen `ErrorKind`; see Requests in REPORT.md).
- `project_entries` leaves out untracked, ignored and generated paths (`__pycache__`, ...); `project_context` skips generated dirs.
- `step.started` / `step.completed` / `step.failed` events (Attempt entity `<plan key>/<step>`) journaled around dispatch (`dispatch_journaled`).
- Tests: rpc.rs unit tests (4 new), crates/knoblerd/tests/projects.rs (3), crates/kn/tests/daily.rs adapted (confinement-aware).
## Next
- Run `crates/knoblerd/tests/projects.rs` and the `-- --ignored` live Ollama test OUTSIDE a sandbox (host confinement cannot nest here).
## Decisions
- `project.open` ignores `expected_rev` (navigation; a fresh client has none) and appends `project.opened` so the client's revision cursor moves.
- `conversation.create` with a model other than `sim` goes through the same checks as `local.adapter.select` and stores the choice (ORC-02).
- A project with no registered root is refused (`policy_denied`, Hebrew notice) BEFORE the approval is recorded.
## Open questions / blockers
- Contract: add `unsupported` to ErrorKind (contracts/kcp-v0.schema.json, knobler-proto, Swift) — outside my paths.
## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t114-target cargo test -p knoblerd -p kn --no-fail-fast` -> all ok (the confined run test prints SKIPPED inside a sandbox)

# Checkpoint T114 (review) — 2026-12-10 — Claude Code / claude-opus-5-5 (reviewer)
## Done
- Scope: `python3 scripts/plan.py scope T114` -> 8 files changed, 0 out of scope.
- Confirmed this review session is also sandboxed: `sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` -> `sandbox_apply: Operation not permitted`, rc=71.
## Next
- Collect `cargo test -p knoblerd -p kn` results (CARGO_TARGET_DIR=/tmp/t114-review-target, log /tmp/t114-review-test.log), adversarial probe, write REVIEW.md.
- All knoblerd/kn tests ok; confined E2E test SKIPPED (sandbox); adversarial socket probe clean; REVIEW.md written, VERDICT: BLOCKED pending lead runs outside the sandbox (commands in REVIEW.md).

# Checkpoint T114 attempt 2 — 2026-12-10 — Claude Code / claude-sonnet-5-5
## Done (lead note items)
- 1. LaunchAgent PATH: `knoblerd::login_shell_path()`; `launch_agent_plist(.., path)` writes `EnvironmentVariables/PATH`; `kn service install` and `knoblerd --print-launch-agent` pass it; `kn doctor` shows it ("סביבת כלים (PATH)"; warning, not failure, when the installed plist has none). Sandbox profile untouched; no unconfined fallback.
- 2. Unstartable gate command: `exec::unstartable_gate_program` runs before the gate; reason `gate.unstartable:<cmd>`; rpc reports a distinct Hebrew notice naming the command (not GATE_FAILED, not retried, `step.failed` reason `gate_unstartable`, error kind `provider_unavailable`, not `policy_denied`).
- 3. Tests: lib tests (3 gate_program, plist PATH, login_shell_path, plist read-back); projects.rs `a_gate_command_missing_from_the_service_path_is_its_own_outcome` and `a_path_passed_the_way_the_launch_agent_passes_it_makes_the_gate_run` (both `#[ignore]`, need confinement).
- 4. Live test starts the daemon with the captured login PATH + system PATH.
- Review item: confined tests are `#[ignore]` and panic if confinement is unavailable (no silent pass).
## Next
- Lead runs outside the sandbox: `cargo test -p knoblerd --test projects -- --ignored --nocapture` (3 confined tests; live_ollama needs KNOBLER_LIVE_MODEL and `ollama serve`).

# Checkpoint T114 review attempt 3 — 2026-12-10 — Claude Code / claude-opus-5-5 (reviewer)
## Done
- Rebuilt and ran `cargo test --offline -p knoblerd -p kn --no-fail-fast` at cb1e640 (log /tmp/t114-r3-test.log): rc=0. 4 confined/live tests are now `#[ignore]` and fail loudly inside the sandbox (no silent pass).
- Scope: 12 files changed, 0 out of scope. Session still sandboxed (`sandbox-exec` rc=71).
- Adversarial: `exec::unstartable_gate_program` resolves a relative gate program (`./run-tests.sh`) against the daemon's cwd, not the checkout -> false "unstartable" (probe /tmp/t114-r3-probe). Defect.
## Next
- REVIEW.md written, VERDICT: FAIL (relative-path regression). Implementer: resolve relative programs against the checkout, add a test; lead then runs the ignored tests outside the sandbox.

# Checkpoint T114 attempt 3 — 2026-12-10 — Claude Code / claude-sonnet-5-5
## Done (review D1)
- `exec::unstartable_gate_program(command, path, checkout)`: a relative program and relative PATH entries resolve against the checkout (where the gate's shell runs), not the daemon cwd. `Runtime::gate` passes `checkout`.
- Same false-positive class closed: more shell builtins/keywords, `#` comments, `~`, globs and backslash words are left to the shell.
- Tests first (failed, then pass): `a_relative_gate_program_is_resolved_in_the_checkout_not_the_daemon_cwd`, `builtins_comments_and_expansions_are_left_to_the_shell`; existing 3 adapted.
- `CARGO_TARGET_DIR=/tmp/t114-target cargo test --offline -p knoblerd -p kn --no-fail-fast` rc=0 (log /tmp/t114-a3-test.log); scope: 12 files, 0 out of scope.
## Next
- Lead runs the 4 `--ignored` confined/live tests outside the sandbox (commands in REVIEW.md).
## Note
- `cargo clippy -D warnings` fails in `knobler-store` (type_complexity), outside my paths, not in this diff.

# Checkpoint T114 review attempt 4 — 2026-12-10 — Claude Code / claude-opus-5-5 (reviewer)
## Done
- At 8e2cf7a: `cargo test --offline -p knoblerd -p kn --no-fail-fast` rc=0 (log /tmp/t114-r4-test.log); scope 12 files, 0 out of scope.
- D1 from review 3 is fixed (probe in /tmp/t114-r4-probe: relative, symlinked and empty-PATH-entry programs resolve in the checkout from cwd `/`).
- The session is still sandboxed (sandbox-exec rc=71), so clauses 1 and 3 cannot run here -> REVIEW.md written, VERDICT: BLOCKED, commands for the lead listed.

# Checkpoint T114 attempt 4 — 2026-12-10 — Claude Code / claude-sonnet-5-5
## Done (lead note, review #3 runs)
- Removed the integration test `a_gate_command_missing_from_the_service_path_is_its_own_outcome` (premise wrong: with the sim executor the gate is the sim's own check, so `npm test` never runs). Coverage now: `exec::gate_program_tests` (pre-check names the missing program) + new `rpc::tests::an_unstartable_gate_command_has_its_own_hebrew_notice_naming_it` (Hebrew notice names the command, is not the "tests failed" text).
- `CARGO_TARGET_DIR=/tmp/t114-target cargo test --offline -p knoblerd -p kn --no-fail-fast` -> all ok, no warnings.
## Not covered
- End-to-end socket assertion of the `gate_unstartable` outcome needs a stub adapter deriving `npm test`; unverified.

# Checkpoint T114 review attempt 5 — 2026-12-10 — Claude Code / claude-opus-5-5 (reviewer)
## Done
- Product source at 9318f06 is identical to the lead's confined/live run (review #3). The diff touches only a new unit test and a removed test with a wrong premise.
- `cargo test --offline -p knoblerd -p kn --no-fail-fast` rc=0 (log /tmp/t114-r5-test.log); fmt clean; scope 0 out of scope.
- Adversarial socket probe (/tmp/t114-r5-probe): unsupported, invalid and fail-closed behaviour is correct; the other project is untouched. Observation: a duplicate root can be registered under a second id.
- REVIEW.md written, VERDICT: PASS. Clauses 1 and 3 rest on the lead's recorded outside-sandbox runs.

# Report T114
1. Task T114, branch `task-T114`, base 11ab3ea, Claude Code / claude-sonnet-5-5.
2. Environment: macOS Darwin 27.2.0, rustc/cargo 1.100.1, `CARGO_TARGET_DIR=/tmp/t114-target`. The session itself runs inside an OS sandbox, so `sandbox-exec` cannot be applied (`sandbox_apply: Operation not permitted`, macOS does not nest). The daemon then fails closed, as designed.
3. Acceptance
   - **Built `knoblerd` with only `--root` and `--port`, launchd's environment, two Git projects, goal -> approve -> start, sim change lands on that project's integration branch with a persisted receipt, other project untouched.**
     Test: `cargo test -p knoblerd --test projects two_registered_projects_run_approved_work_in_their_own_roots` (env cleared to `HOME`, `PATH=/usr/bin:/bin:/usr/sbin:/sbin`; asserts the integration tip differs from `main`, holds `work/...`, equals a `steps/*.landed` receipt under `exec/<project>-<hash>/`, `step.started`/`step.completed` events via `events.subscribe`, the other repo's tree, branches, `.knobler` and worktrees unchanged).
     Result here: the test body is **unverified** — it prints `SKIPPED (unverified here): host confinement cannot be applied: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted` and returns. Run it outside a sandbox.
     What did run here: unit test `rpc::tests::each_project_runs_in_its_registered_root_with_its_own_state` (same code path, test double for confinement only): `ok` — two registered projects, no fixed checkout, alpha lands on `knobler/integration`, beta has no branch, no `.knobler`, no state dir; events `plan.approved`, `step.started`, `step.completed`. And `approving_a_project_without_a_registered_root_runs_nothing_and_records_nothing`: `ok`.
     Reproduced by hand in this sandbox: the real daemon under `env -i` reaches the step runner and stops at `Unconfined(sandbox_apply ...)` -> `outcome_unknown`, nothing written to the repo.
   - **`conversation.create`, `project.open`, project list succeed on the socket; unknown method returns `unsupported`.**
     `cargo test -p knoblerd --test projects client_calls_are_served_and_unknown_methods_are_unsupported` -> `ok` (real binary, socket): `project.list` returns `alpha`,`beta`; `project.open` rev >= 2; `conversation.create` -> `conversation:plan-1`; `conversation.models`; `export.bundle`, `project.teleport`, `nothing.here` -> `error.data.kind == "unsupported"`. **pass**
   - **With Ollama serving, the ignored live test repeats one project on `ollama`.**
     `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test -p knoblerd --test projects -- --ignored live_ollama` (model is installed; Ollama answers on 127.0.0.1:11434). **unverified**: needs host confinement; the lead runs it outside the sandbox. It offers `ollama` via `conversation.models`, chooses `ollama:<model>` with `conversation.create`, proposes, approves, answers Asks, and asserts `Shalom` on the integration branch.
   - ORC-02: `conversation_models_offer_only_eligible_adapters_and_the_stored_choice` `ok` (ineligible adapter not offered; choosing it via `conversation.create` is `policy_denied` and stores nothing; stored choice offered).
   - Other requirements in the brief: untracked/ignored paths out of write paths -> `write_paths_leave_out_untracked_ignored_and_generated_entries` `ok`; `unimplemented_methods_are_unsupported_not_policy_denied` `ok`; `project_open_conversation_create_and_list_serve_a_fresh_client` `ok`.
   - Full suites: `cargo test -p knoblerd -p kn --no-fail-fast` all `ok`; `cargo fmt --check` clean; clippy adds no new warning class (existing too-many-arguments style).
4. Fixtures: none.
5. Files
   - crates/knoblerd/src/rpc.rs: per-project step exec (`with_step_state`, `step_exec_for`, `project_dir`), `dispatch_journaled` (step events), new methods, `unsupported`, `select_adapter`, ignored/generated path filter; unit tests; `public_method` removed
   - crates/knoblerd/src/exec.rs: `landed_commit`
   - crates/knoblerd/src/main.rs: no `KNOBLER_STEP_PROJECT_ROOT`; `with_step_state(<root>/exec)`
   - crates/knoblerd/tests/projects.rs: new
   - crates/kn/tests/daily.rs: approval now runs real steps; assertions follow whether confinement is available
6. Requests
   - Contract change (outside my paths, so stopped short of it): add `unsupported` to `ErrorKind` in `contracts/kcp-v0.schema.json`, regenerate `crates/knobler-proto/src/generated.rs` and the Swift/TS types, add Hebrew copy in `HebrewCatalog`. Until then the daemon writes `"kind":"unsupported"` by hand (code -32601); the Swift client maps an unknown kind to `invalid`, `kn` prints it as is.
   - New KCP methods to document in docs/CONTRACTS.md: `project.list`, `project.open`, `conversation.create`, `conversation.models`; events `project.opened`, `conversation.created`, `step.started`, `step.completed`, `step.failed`.
   - MEMORY: the Claude Code sandbox cannot nest `sandbox-exec`, so anything that runs a real step needs a run outside it; tests must check `support_status` and say SKIPPED.
7. Risks / next
   - The confined end-to-end test and the live Ollama test are unrun here; run both outside the sandbox before merge.
   - Step execution is still synchronous inside `plan.approve` (holds the runtime lock for the whole run), so progress events reach a subscribed client when the command returns, not live. A background executor is the next step.
   - Existing `kn/tests/daily.rs` assertions "repository byte-identical after approval" were replaced: approval now creates `.knobler/` worktrees and the integration branch in the project (as designed).

# Attempt 2 (lead note: launchd PATH)
- Cause fixed: the gate ran `npm test` under launchd's `PATH`, where `npm` does not exist, and reported "tests failed".
- Changes: `knoblerd::login_shell_path`/`login_shell_path_of`, `plist_path_value`, `launch_agent_plist(.., path)` (crates/knoblerd/src/lib.rs, main.rs); `kn service install` passes the login PATH and `kn doctor` shows it (crates/kn/src/main.rs); `exec::unstartable_gate_program`, `GATE_UNSTARTABLE`, pre-check in `gate()` (exec.rs); rpc.rs maps it to a Hebrew notice naming the command, `step.failed` reason `gate_unstartable`, no retry, error kind `provider_unavailable`.
- Verified here: `cargo test --offline -p knoblerd -p kn --no-fail-fast` -> all `ok` except nothing failing after the doctor fix; new lib tests `ok`; `cargo fmt --check` clean; `plan.py scope T114` 0 out of scope.
- Unverified here (needs host confinement; the lead runs outside the sandbox): `cargo test -p knoblerd --test projects -- --ignored --nocapture` — `two_registered_projects_...`, `a_gate_command_missing_...`, `a_path_passed_the_way_...`; they now FAIL with a clear message inside a sandbox instead of passing silently (shown: panic "host confinement cannot be applied here"). Live Ollama: add `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b`, `ollama serve`.
- Not done / limits: the unstartable check inspects only the first word of the gate command (compound shell lines are left to the shell); no rpc-level unit test of the notice because the process PATH cannot be varied safely in-process (covered by the ignored e2e test). `unsupported` still awaits the contract change (see Requests above).

## Attempt 3 (review D1 fixed)
`unstartable_gate_program` now takes the checkout and resolves relative programs and relative PATH entries there, so `./run-tests.sh` is no longer reported as unstartable under launchd (cwd `/`). Builtins such as `source`/`time`/`trap`, `#` comments, `~` and globs are left to the shell. Two new unit tests (written failing first) cover it. `cargo test --offline -p knoblerd -p kn --no-fail-fast`: rc=0. Still `unverified` here (need host confinement / Ollama, run by the lead outside the sandbox): `two_registered_projects_run_approved_work_in_their_own_roots`, the two gate-PATH tests, and `live_ollama_project_runs_through_the_installed_daemon`.

## Attempt 4 addendum
- Lead's plain-shell run of review #3: live_ollama ok 3/3, two_registered + a_path_passed ok; `a_gate_command_missing…` failed because its premise is wrong under the sim executor. The test is removed (`crates/knoblerd/tests/projects.rs`); replaced by unit test `rpc::tests::an_unstartable_gate_command_has_its_own_hebrew_notice_naming_it` plus the existing `exec::gate_program_tests`. Full `cargo test --offline -p knoblerd -p kn` rc=0.
- Result: the typed-outcome end-to-end path through the socket is **unverified** (needs a stub adapter whose gate is `npm test`).

# Review T114 (attempt 5): Claude Code / claude-opus-5-5 (implementer: claude:sonnet)

Earlier reviews: 1 BLOCKED, 3 FAIL (D1, fixed), 4 BLOCKED (commit dfc54f0). The lead's outside-sandbox runs are in commit 02399f2 (`LEAD_NOTE.md`). This review covers attempt 4 (6942037), the merge from main (05fa471) and the supervisor checks (9318f06), at HEAD 9318f06.

## 1. What changed since the lead's confined runs
`git diff --stat 8e2cf7a HEAD -- crates apps contracts Cargo.toml Cargo.lock`:
```
 crates/knoblerd/src/rpc.rs        |  8 ++++++++
 crates/knoblerd/tests/projects.rs | 37 -------------------------------------
```
- The `rpc.rs` change is only a new `#[cfg(test)]` unit test, `an_unstartable_gate_command_has_its_own_hebrew_notice_naming_it`.
- The `projects.rs` change removes `a_gate_command_missing_from_the_service_path_is_its_own_outcome`. Its premise was wrong: the sim executor's gate is `scripts/check.sh`, not `npm test` (lead note, review #3).
- The merge from main touched only `IMPLEMENTATION_TODOS.md` and `scripts/devloop.py`.

The product source is therefore byte-identical to what the lead ran with real confinement and live Ollama for review #3.

## 2. Rebuilt and reran
`CARGO_TARGET_DIR=/tmp/t114-r5-target cargo test --offline -p knoblerd -p kn --no-fail-fast` gave `rc=0`. Every `test result:` line reads `ok`, with 0 failed (log at /tmp/t114-r5-test.log). The relevant lines:
```
test rpc::tests::an_unstartable_gate_command_has_its_own_hebrew_notice_naming_it ... ok
test rpc::tests::each_project_runs_in_its_registered_root_with_its_own_state ... ok
test rpc::tests::approving_a_project_without_a_registered_root_runs_nothing_and_records_nothing ... ok
test rpc::tests::conversation_models_offer_only_eligible_adapters_and_the_stored_choice ... ok
test rpc::tests::project_open_conversation_create_and_list_serve_a_fresh_client ... ok
test rpc::tests::unimplemented_methods_are_unsupported_not_policy_denied ... ok
test rpc::tests::write_paths_leave_out_untracked_ignored_and_generated_entries ... ok
test exec::gate_program_tests::* (5) ... ok
test client_calls_are_served_and_unknown_methods_are_unsupported ... ok
test two_registered_projects_run_approved_work_in_their_own_roots ... ignored, needs host confinement
test a_path_passed_the_way_the_launch_agent_passes_it_makes_the_gate_run ... ignored, needs host confinement
test live_ollama_project_runs_through_the_installed_daemon ... ignored, needs a running local Ollama
```
`cargo fmt --check -p knoblerd -p kn` gave rc=0. The supervisor's `CHECKS.txt` ends `CHECKS: PASS`.

This session is still sandboxed: `sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` returns `sandbox_apply: Operation not permitted`, rc=71.

## 3. Accept clauses
1. **Clause 1: the built `knoblerd` with only `--root`/`--port` under launchd's environment; two Git projects; goal, approve, start; the sim change lands on each project's integration branch with a persisted receipt; the other project stays untouched.**
   - The test `two_registered_projects_run_approved_work_in_their_own_roots` asserts every part of the clause: the `env_clear` launchd environment, the integration tip compared with `main`, the `steps/*.landed` receipt under `exec/<id>-<hash>/` equal to that tip, the `step.started`/`step.completed` events, and that beta's tree, branches, `.knobler` and worktrees are unchanged.
   - I cannot run it here (rc=71 above).
   - The lead's outside-sandbox run for review #3 (`LEAD_NOTE.md`, commit 02399f2) gave `ok (2 passed)`, with real confinement, on source identical to HEAD (section 1).
   - **pass, on the lead's recorded run.** Not rerun by me.
2. **Clause 2: `conversation.create`, `project.open` and the project list succeed on the socket; an unknown method returns `unsupported`.**
   - `client_calls_are_served_and_unknown_methods_are_unsupported ... ok` runs the real binary over the socket.
   - My probe in section 4 shows the same results independently.
   - **pass**
3. **Clause 3: with Ollama serving, the ignored live test repeats one project on `ollama`.**
   - The lead runs this outside the sandbox, as the clause says.
   - `LEAD_NOTE.md` records "live_ollama under the service environment: ok 3 of 3 (`test result: ok. 1 passed`)" on identical product source.
   - **pass, on the lead's recorded run.** Not rerun by me.

## 4. Adversarial probe
The scratch crate is `/tmp/t114-r5-probe`. It runs the built `/tmp/t114-r5-target/debug/knoblerd` under `env_clear`, with `HOME` set, `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, and only `--root` and `--port 0`. Observed results:
```
project.list [local] (fresh daemon)           -> result {"projects":[]}
project.open [ghost] (unregistered)           -> error kind invalid
conversation.create [ghost]                   -> error kind invalid
project.create gamma with alpha's root        -> result {"duplicate_of":"alpha",...}; project.list then shows gamma with alpha's root
project.create delta root=/nonexistent/x      -> error kind invalid
project.open [alpha] rev=999                  -> result {"rev":2,...}  (expected_rev ignored, as documented)
conversation.create model=claude:opus         -> error kind invalid (not an offered adapter), nothing stored
conversation.create model=ollama:nonexistent  -> invalid, Hebrew "המודל … אינו מותקן … הבחירה הקודמת נשארה"
conversation.models                           -> adapters [ollama eligible], executor sim, models [sim, ollama]
project.delete / "" (empty method)            -> error code -32601 kind unsupported, Hebrew message
plan.approve [ghost]                          -> error kind invalid
conversation.send + plan.approve [alpha] (no confinement here) -> outcome_unknown (fails closed)
  beta after alpha's approval: log, branches unchanged; no .knobler
  alpha: status clean, branches only main
```
All of these are correct or safe. The daemon fails closed without confinement and does not touch the other project.

## 5. Defects
- None blocking.
- Observation, not blocking and not from this task's Accept: `project.create` accepts a second project id over an already registered root. It returns `duplicate_of: alpha` but still lists gamma. Both ids would then share one `knobler/integration` branch, each with its own `exec/<id>-<hash>` state. Worth a follow-up: refuse the duplicate, or alias it to the first project.
- Still open, as in earlier reviews:
  - `unsupported` is not in the frozen `ErrorKind`. The contract request is in REPORT.md.
  - Steps run synchronously inside `plan.approve`, so progress events arrive when the call returns.
  - The end-to-end socket assertion of the `gate_unstartable` outcome needs a stub adapter whose gate is `npm test`. It is covered only at unit level (`exec::gate_program_tests`, `rpc::tests::an_unstartable_gate_command_…`). This was a lead-note request, not an Accept clause.

## 6. Scope
`python3 scripts/plan.py scope T114` returned `12 files changed, 0 out of scope`.

## Open at requirement level
- CORE-07: the network-disabled run and the empty outbound list (T23).
- ORC-02: the Mac model picker (T115).
- REL-03: the installed-build gate (T116).

VERDICT: PASS

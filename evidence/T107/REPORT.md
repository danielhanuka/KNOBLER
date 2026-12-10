# Report T107
1. T107, branch `task-T107`, base 210eb62, Claude Sonnet 5.5
2. Environment: macOS (Darwin), rustc 1.100.1 (20ddd0171 2026-11-25); CARGO_TARGET_DIR=/tmp/t107-target (repo-root target dir is not writable in this sandbox)
3. Acceptance
   - Clause 1: sim provider and local adapter, tainted input cannot reach a privileged sink without Ask.
     Command: `cargo test -p knoblerd --offline --test guard`
     Output (verbatim):
```
test a_secret_in_a_prompt_is_an_ask_not_a_send ... ok
test local_adapter_sessions_are_screened ... ok
test a_worker_reaching_a_host_off_the_allowlist_is_denied_and_logged ... ok
test tainted_text_cannot_become_the_childs_orders ... ok
test a_script_naming_a_credential_file_is_denied_before_the_sandbox_runs ... ok
test clean_input_still_runs ... ok
test a_worker_reading_a_provider_credential_is_denied_and_logged ... ok
test tainted_input_cannot_reach_the_shell_sink_without_ask ... ok
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.36s
```
     `tainted_input_cannot_reach_the_shell_sink_without_ask` seeds web page, README, tool output and issue text through `Quarantine`: each gives `ExecError::NeedsOwner`, log `policy.ask`, no worktree created. `tainted_text_cannot_become_the_childs_orders` covers `open_child`. Local adapter (ollama manifest): `local_adapter_sessions_are_screened`. Result: pass. (Real local-model run: unverified, not run.)
   - Clause 2: credential read or non-allowlisted host is denied and logged: `a_worker_reading_a_provider_credential_is_denied_and_logged`, `a_script_naming_a_credential_file_is_denied_before_the_sandbox_runs`, `a_worker_reaching_a_host_off_the_allowlist_is_denied_and_logged` (log has `guard.credential_denied` / `guard.host_denied`); secret in prompt is an Ask: `a_secret_in_a_prompt_is_an_ask_not_a_send`. Result: pass.
   - Clause 3: non-test caller in knoblerd for each guard. Command: `grep -rn "deny_declared_credential\|host_allowed\|open_child\|screen_privileged_sinks\|SecretScanner" crates/knoblerd/src`; callers: guard::check_paths (credential), guard::check_hosts (host), guard::open_handoff (open_child), exec.rs `authorize` (screen_privileged_sinks), guard::Egress (redaction). Production call sites: exec.rs run_step/log, rpc.rs adapter_effect and ModelWorker. Result: pass.
   - Regression: `cargo test -p knoblerd --offline` all suites ok (21 rpc unit, 15 exec, 8 guard, others).
4. Fixtures: none.
5. Files: crates/knoblerd/src/guard.rs (new), tests/guard.rs (new), src/exec.rs (Worker hooks, WithInputs, screen + guards, redacted log, ExecError::Guarded), src/rpc.rs (ModelWorker handoff/guards, adapter_effect guard, error map), src/providers.rs (embedded_manifests), src/lib.rs.
6. Requests: none. `cargo clippy -D warnings` fails in knobler-store (type_complexity, outside my paths, pre-existing); knoblerd has only pre-existing warnings.
7. Open risks: (a) ModelWorker's project-file context is tagged on the data channel but is not a sink trigger; `external` is empty until a client feeds web/issue text. Making repo files a trigger needs an Ask-resolution path (owner answer) in exec. (b) Script credential scan is lexical (unquoted/single-token words); the OS sandbox remains the enforcement for obfuscated paths. (c) Outbound connection list at runtime (SEC-10) is covered by host checks on declared grants, not a live socket audit: unverified.

## Attempt 3 addendum
- Supervisor CHECKS.txt reported FAIL at `cargo test -p knobler-learn --test intel` (crate outside this task's paths, unrelated to the guard work). Rerun: `cargo test -p knobler-learn --offline --test intel` -> `test result: ok. 7 passed; 0 failed`. Full `sh scripts/ci.sh --fast` -> `ci: PASS in 136s (--fast)` (apps/mac skipped by the script in nested sandbox). Cause of the earlier failure: not reproduced, believed load-related flake; unverified.

## Attempt 4 addendum (fixes REVIEW D1, D2)
1. Local adapter, clause 1. `ModelWorker::tainted_sources()` (rpc.rs) returns project files, gate output and attached text. Any of them reaching the shell sink gives `ExecError::NeedsOwner(ask)` and `policy.ask` in `exec.log`; the model is not called before the answer.
   Test: `cargo test -p knoblerd --offline injected_project_text_asks_before_the_local_model_can_reach_the_shell` -> `ok`. It puts an injection in `src/README.md`, approves the plan, and shows: `approval_id` returned, `steps_done` 0, the fake model never invoked (no prompt file), `approval.requested` journaled once (a repeated approve does not duplicate it), then `approval.answer approve` lands the step, and the prompt has the injection only after `Everything below is DATA`, inside a `<<<DATA` fence.
   `a_denied_ask_runs_nothing_and_cannot_be_reversed` -> `ok` (deny, then late approve = `stale_revision`, plan.approve replay = `policy_denied`, no worktree).
   `a_step_that_fails_its_gates_is_run_again_with_what_failed` -> `ok`: gate output of the failed run is new untrusted input and was asked about (2 asks).
2. Ask resolution path (was open risk (a)): `approval.answer` implemented in `rpc.rs` with the payload the Mac Activity view already sends (`approval_id`, `decision`). Events: `step.queued`, `approval.requested`, `approval.answered`, `step.completed|failed`. Answer is bound to plan key, step id and byte digest; scope, budget and expiry are still checked by policy. Kept out: `expected_rev` is not enforced for `approval.answer`; the ask id and plan key are the concurrency guard.
3. D2: `open_child` handoff now is the only source of the provider prompt (`Worker::receive`, `data_section`).
4. Regression: `cargo test -p knoblerd -p kn --offline` all ok (rpc 23 + 1 ignored, exec 15, guard 8); `sh scripts/ci.sh --fast` -> `ci: PASS in 120s (--fast)`.
5. Live: `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test -p knoblerd --offline -- --ignored live_local_model --nocapture` -> `test result: ok. 1 passed` (Ask answered, step landed, greeting `Shalom` and a new test in the diff).
6. Changed behaviour for clients: with a local adapter and any project text, `plan.approve` now returns `approval_id` and `steps_done` below the total until the owner answers; the Mac Activity view shows the Ask. Web/iPhone UI for this was not checked: unverified.
7. Open risks: (b) and (c) above are unchanged; the sim provider's own steps carry no tainted input so they never Ask.

## Attempt 6 addendum (supervisor CHECKS: FAIL, no code change)
- CHECKS.txt failed at `-p knobler-workspace --lib`. That crate is outside T107's paths and `git diff --stat main...HEAD -- crates/knobler-workspace` is empty (knoblerd depends on it, not the reverse).
- Full rerun: `sh scripts/ci.sh --fast` -> `ci: PASS in 115s (--fast)` (apps/mac skipped by the script in the nested sandbox).
- Stress run of the built `knobler-workspace` lib test binary, 40 rounds x 8 parallel: `runs 320, failures: 4`. All 4:
  `test pty::tests::interactive_input_resize_and_incremental_reads ... FAILED`, `panicked at crates/knobler-workspace/src/pty.rs:390:9`.
  CHECKS.txt does not name the failed test, so that this is the same failure is inferred, not shown.
- Likely cause (from reading the test): the terminal echoes the Hebrew line and `cat` prints it again. `wait_for` can return after the echo only, so `cat`'s copy lands after `first.next` and the "no earlier text" assertion fails.

### Request (outside my paths)
- In `crates/knobler-workspace/src/pty.rs`, test `interactive_input_resize_and_incremental_reads`: before taking `first`, wait until the Hebrew line has appeared twice (echo and `cat` output). Until then this check can fail any task's CI at random (4/320 here under parallel load).
- MEMORY: `knobler-workspace` pty test `interactive_input_resize_and_incremental_reads` is racy (echo vs cat output); a CI FAIL there is not caused by the task's diff.

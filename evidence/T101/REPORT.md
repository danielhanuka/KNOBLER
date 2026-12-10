# Report T101

Status: **BLOCKED for the disconnected-network run only.** Everything else in the Accept is met and measured; this session cannot disconnect the host (`sandbox-exec: sandbox_apply: Operation not permitted`, network stays reachable), and the T23 card is outside this task's paths.

1. **Task and revision** — T101, attempt 7 (no code change; see 9), attempt 6 content below, branch `task-T101` on top of `2e798d9`. Claude Sonnet 5.5.

2. **Environment** — macOS arm64, rustc 1.100.1, node v24.23.0, ollama 0.40.21 on 127.0.0.1:11434, model `qwen2.5-coder:1.5b`.

3. **What changed in this attempt** (review #5 passed ORC-02 and the refusal; it failed on the offline run and noted 2/3 live reliability)
   - Measured first: 12 live runs, 8 passed. Three of the four failures changed the source and added a correct new test but left `test/greet.test.js` asserting `"Hello"`; one had a model-made syntax error.
   - `rpc.rs`: existing test files that mention text the goal quotes are named in the prompt, and an answer that leaves one out is asked again (the last attempt goes to the gate, which decides). Tests `tests_that_still_mention_quoted_text_are_named_to_the_model`, `a_model_that_forgets_the_old_test_is_asked_for_it`.
   - `rpc.rs` + `exec.rs`: a step that fails its gates (`alone:`/`queue:`) is run again, at most 3 runs and inside the plan's budget, with the tail of the check output. The failed candidate stays on disk; the retry has its own id and `Runtime::alias_landed` marks the original step landed so a replayed approval runs nothing. A provider error, a sandbox refusal or a worker that never produced a valid answer is not retried. Test `a_step_that_fails_its_gates_is_run_again_with_what_failed`.

4. **Acceptance**

   **T23 scenario on local `ollama`, loopback only, provider ID in the receipt** — met online.
   - `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture`, 12 runs, full output in `evidence/T101/live-ollama-attempt6.txt`: **11 of 12 passed** (before this attempt's fixes: 8 of 12). Each pass prints `executor:"ollama:qwen2.5-coder:1.5b"`, `provider_id:"ollama"`, `persisted receipts: ["done ollama_receipt-…"]`, and the test checks on a fresh clone of what landed: `greeting()` returns `Shalom`, `node --test` passes, a new test file contains `Shalom`. The failed run (run 10) ended after three malformed answers; nothing landed.
   - Connection sample over the 12 runs (`lsof` every 50 ms on `ollama`, `llama-server` and the daemon test binary, as in T66): `993 peer samples`, `non-loopback peer samples: 0`.
   - The shell backend in this test is the `#[cfg(test)]` plain double; the real OS sandbox run is **unverified** here (nested Seatbelt refused).

   **Fully offline run (T23 card)** — **unverified**. `KNOBLER_REQUIRE_OFFLINE=1 KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored` refuses while the network answers: `disable the network and run again`, `test result: FAILED. 0 passed; 1 failed`. The Accept says this run belongs to the T23 card, so it is for the lead/owner (Requests 1–2).

   **Ineligible or logged-out adapter refused in Hebrew; ORC-02** — `adapter_selection_is_persisted_and_ineligible_is_a_hebrew_error`, `a_stored_choice_that_stopped_being_eligible_is_refused_not_replaced`, `conversation_receipt_records_the_selected_adapter_and_model` pass (`knoblerd` bin: `21 passed; 0 failed; 1 ignored`).

   **AUT-05 / CORE-07** — `cargo test --offline --locked -p knobler-providers --test contract`: `23 passed`. Disconnected part of CORE-07: **unverified** (above).

   **Suite** — `cargo test --offline --locked -p knoblerd -p kn -p knobler-providers`: no failures. `sh scripts/ci.sh --fast`: `ci: PASS in 109s (--fast)` (prints `SKIP apps/mac`). `cargo fmt --check -p knoblerd -p kn`: clean. `python3 scripts/plan.py scope T101`: `32 files changed, 0 out of scope`. `cargo clippy --no-deps -p knoblerd -p kn --all-targets -- -D warnings` (not part of CI): 4 pre-existing style lints in `rpc.rs` (`needless_late_init`, 3× `too_many_arguments`).

5. **Fixture hashes** — none.

6. **Files changed in this attempt** — `crates/knoblerd/src/rpc.rs`, `crates/knoblerd/src/exec.rs`, `evidence/T101/{CHECKPOINT.md,REPORT.md,live-ollama-attempt6.txt}`.

7. **Requests**
   1. T23 card (`IMPLEMENTATION_TODOS.md`, outside this task's paths): step 5 only reads history. Add: "Start Ollama with `OLLAMA_NO_CLOUD=1`, disconnect the network, run the greeting change and its new test with the local model, record the T66 connection sample." Developer form: `OLLAMA_NO_CLOUD=1 KNOBLER_REQUIRE_OFFLINE=1 KNOBLER_LIVE_MODEL=<model> cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture`, and the same with `-p knobler-providers --test offline offline_scenario_on_the_local_model` and `KNOBLER_LOCAL_MODEL`.
   2. For the card, use a larger local model than 1.5B if one is installed.
   3. Run `plan approve --adapter ollama:<model>` through the installed daemon (real sandbox, `KNOBLER_STEP_PROJECT_ROOT` set). `daemon-run.txt` predates the `goal` fix.

8. **Open risks** — A failed gate is reported as `provider_unavailable`, which reads as an adapter fault. The receipt records that the session started, not that the step passed. `kn doctor` lists ollama as eligible when its server is down; dispatch refuses it. The quoted-text checks cover straight, curly and angle quotes only. A small model still fails about 1 run in 10 (malformed answers three times in a row); the gate keeps that from landing.

9. **Attempt 7** — Review #6 (`REVIEW.md`) passed every clause except two that no task-path change can fix: (a) the T23 card text in `IMPLEMENTATION_TODOS.md:159` lacks the local-model offline run (outside write paths; Request 1 stands), (b) the disconnected-host run needs a lead/owner to cut the network (this sandbox cannot; `network reachable: true`). I changed no code and ran nothing new; the measurements in section 4 and the reviewer's reruns stand. Status remains **BLOCKED** on those two items. Lead: amend the card, then on a disconnected host run `OLLAMA_NO_CLOUD=1 KNOBLER_REQUIRE_OFFLINE=1 KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture` and the `knobler-providers --test offline` equivalent.

10. **Attempt 8** — revision `ff55088`, no code change. Review #7 (`REVIEW.md`) fails on the same two items as section 9. Both are still open: the card on `main` is unchanged (step 5 only reads history) and this session cannot isolate the network. Rerun now:
    - `sandbox-exec -p '(version 1)(allow default)(deny network-outbound (remote ip "*:*"))(allow network-outbound (remote ip "localhost:*"))' /usr/bin/true` -> `sandbox-exec: sandbox_apply: Operation not permitted`, exit 71. Not worked around.
    - `cargo test --offline --locked -p knoblerd -p kn -p knobler-providers` -> every `test result:` line is `ok`, 0 failed (`knoblerd` bin `21 passed; 0 failed; 1 ignored`, contract `23 passed`).
    - `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture` (one run, online; connections not sampled this time) -> `executor":"ollama:qwen2.5-coder:1.5b"`, `provider_id":"ollama"`, `persisted receipts: ["done ollama_receipt-42e6940a58f74199"]`, `1 passed; 0 failed`.
    - Same command with `KNOBLER_REQUIRE_OFFLINE=1` -> `disable the network and run again`, `0 passed; 1 failed`. Disconnected run: **unverified**.
    - `python3 scripts/plan.py scope T101` -> `33 files changed, 0 out of scope`.

    **Do not dispatch another implementer or reviewer attempt before Request 1 is done**: neither can change these two results. Needed from the lead/owner: (1) edit the T23 card on `main`; (2) decide whether T101 requires the disconnected run itself (CORE-07, AUT-05) or leaves it to T23 as the Accept words it, and if it requires it, run the two guarded commands on a disconnected host and record the output here.

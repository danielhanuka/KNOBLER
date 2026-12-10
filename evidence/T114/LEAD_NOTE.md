# Lead note — 10 Dec 2026, plain-shell runs for review #1

## Results
- `cargo test --offline --locked -p knoblerd --test projects -- --nocapture two_registered_projects_run_approved_work_in_their_own_roots` → no `SKIPPED`, `test result: ok. 1 passed`. Clause 1 holds with real confinement.
- `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test … -- --ignored live_ollama` → **FAILED 8 of 8**: `approval.answer failed … policy_denied … בדיקות השער (gate) נכשלו`.
- The same scenario by hand through `kn`, with the daemon started from my shell and not under the launchd environment, **passed**: `steps_done: 1`, `knobler/integration` has `land S1`, `src/greet.js` returns `'Shalom'`, `test/greet-added.test.js` added, `completion gates passed`.

## Cause
It is not the model. The test daemon runs with launchd's `PATH=/usr/bin:/bin:/usr/sbin:/sbin`. The gate command is `npm test`, and on this Mac `node` and `npm` live in `~/.local/share/mise/installs/node/24/bin` (there is no `/usr/bin/node`). The gate cannot start its command, and this is reported as "tests failed".

## Fix in this task (inside your paths)
1. The installed service must run a project's gate and step commands with the owner's toolchain. At `kn service install`, capture the owner's login-shell `PATH` (for example `$SHELL -lc 'printf %s "$PATH"'`), store it in the LaunchAgent's `EnvironmentVariables` and show it in `kn doctor`. The sandbox profile still limits what those commands can touch. Do not fall back to an unconfined run.
2. A gate command that cannot be started (not found or not executable) is a distinct typed outcome with its own Hebrew message that names the command. It is neither "tests failed" nor `policy_denied`.
3. Tests: one where the gate command is missing from `PATH` and the distinct outcome is asserted; one where a `PATH` passed the way the LaunchAgent passes it makes the gate run.
4. The live test must start the daemon the way the fixed LaunchAgent would (captured `PATH`), so it passes on a host whose `node` is outside `/usr/bin`.

Also from the review: make the confinement-unavailable case of `two_registered_projects…` not count as a silent pass (`#[ignore]`, or an env-gated failure).

## Lead plain-shell runs for review #3 — 10 Dec 2026

- `live_ollama` under the service environment: **ok 3 of 3** (`test result: ok. 1 passed`). The captured-PATH fix works. Clause 3 holds.
- `two_registered_projects…` and `a_path_passed…`: ok (`2 passed`), with real confinement.
- `a_gate_command_missing_from_the_service_path_is_its_own_outcome`: **FAILED** outside the sandbox, `projects.rs:532:46: no entry found for key`. The response of `plan.approve` has no `error`.

Cause, reproduced by hand: `knoblerd` under `env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin`, a `package.json` project, default executor. The plan shown is `מבצע: sim … פקודה: scripts/check.sh S1`, and `plan.approve` returns `{"state":"approved","steps_done":1,"steps_failed":0}`. With the sim executor the step's gate is the sim's own check, not `npm test`, so nothing is missing and the approval succeeds. The test's premise holds only on the adapter path that derives `npm test`. Inside the sandbox the test is skipped, so this was never exercised.

Fix the test, not the product behaviour:
- Drive a plan whose gate really is `npm test`: the same path `live_ollama` uses, but with a local stub adapter, or assert at the `Runtime::gate` level with an acceptance command `npm test` and a PATH without npm.
- Assert the distinct outcome and the Hebrew message that names `npm`.
- Print the whole response in the assertion message instead of indexing `["error"]`.

Nothing else is outstanding from the lead side.

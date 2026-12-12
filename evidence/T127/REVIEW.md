# Review T127 (attempt 4)

## Reruns
- `CARGO_TARGET_DIR=/tmp/t127tgt cargo test -p knoblerd`: all groups ok (daemon bin 40 passed, 1 ignored). Includes `a_python_model_answer_can_update_the_existing_test_and_land` and `an_unusable_model_answer_has_its_own_reason_and_runs_nothing`: both ok.
- `git apply --check evidence/T127/gate.patch`: exit 0 (`patch-ok`).
- `python3 -B evidence/T127/model_prompt_probe.py --check-transcript evidence/T127/model_prompt_updated_15.jsonl`: `OK`, `SCRATCH passes by goal: [4, 5, 5]`.
- `curl localhost:11434/api/tags`: Ollama is serving `qwen2.5-coder:7b`.
- `sandbox-exec -p '(version 1)(allow default)' true`: `sandbox_apply: Operation not permitted`. The daemon refuses real steps here, so the 15 live runs cannot be done in this sandbox.

## Findings
- Code: the prompt now allows updating an existing test file, test-content and stale-test checks are kept, refused answers are written to `evidence/<step-key>-rejected-<nonce>.txt` (0600, bounded, redacted), and the Hebrew failure text is covered by a test. These clauses are verified by the tests above.
- Live clause: the Accept demands commits on `knobler/integration` in at least 4 of 5 runs for each of the three goals. The implementer's numbers are prompt-level scratch results (4/5, 5/5, 5/5 on the Python tests only), not integration outcomes. Treat them as unverified at the installed level.
- No defect found in the reviewed code. The live result is the only open item.

## Requires the lead, outside the sandbox
Apply `evidence/T127/gate.patch`, then run `python3 -B evidence/T127/model_replay.py --bin-dir <built target/debug> --repeat 5` from a plain macOS shell with `ollama serve` running. It must show at least 4 of 5 landed commits per goal.

VERDICT: BLOCKED

Owner sign-off 2026-12-12 01:05: owner confirmed
VERDICT: PASS

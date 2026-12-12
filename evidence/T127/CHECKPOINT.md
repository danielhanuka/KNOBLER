# Checkpoint T127 — 2026-12-10 — Codex (GPT-6)

## Done

- Live Ollama prompt probes reproduced the path conflict for all three baseline goals. With the updated prompt, all 15 first replies passed answer-shape checks. Reviewed candidates passed Python tests in 4/5, 5/5 and 5/5 trials by goal. See `model_prompt_old_s1.jsonl` and `model_scratch_unit.txt`.
- The model worker accepts changes to an existing approved test file. The Python provider-stub regression lands both edited files on `knobler/integration` and reruns the two tests from that commit.
- The exec runtime records each refused answer and its validator reason in private, redacted, size-bounded evidence. The daemon refusal test reads the record and checks the Hebrew explanation.
- The installed gate patch adds the Hebrew Python scenario. `git apply --check evidence/T127/gate.patch` passed.

- The full daemon suite passed with 101 tests and 5 ignored. The report includes the exact installed gate patch and the 15 diagnostic outcomes.

## Next

- The lead needs a plain shell where the macOS confinement probe succeeds to run the 15 installed replays.

## Decisions

- Keep existing write scopes and the selected Ollama model. Discover root-level Python unittests at both daemon gates and retain the whitespace check.

## Open questions / blockers

- Installed replay stopped before provider dispatch with `sandbox-exec: sandbox_apply: Operation not permitted`. The live provider probes and reviewed scratch tests establish model behavior. Production landing and the network-disabled acceptance remain unverified.

## How to verify what is done

- `CARGO_TARGET_DIR="$PWD/crates/knoblerd/target" cargo test -p knoblerd`
- `git apply --check evidence/T127/gate.patch`
- `python3 -B evidence/T127/model_prompt_probe.py --check-transcript evidence/T127/model_prompt_updated_15.jsonl`
- review attempt 4: all checkable clauses pass; live 15 runs BLOCKED by sandbox

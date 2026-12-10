# Checkpoint T66 — 2026-12-06 05:56 +0200 — grok:default (reviewer, attempt 2)
## Done
- Rebuilt `knobler-providers` at `279badc9e75e94dd6a02d8bfe9d88f41cd539abd`. `cargo build --offline -p knobler-providers --bins` exit 0. Log: `evidence/T66/review-build.txt`.
- Accept "live and from its recording": `eligible adapters` prints `codex` and `ollama`. Checked-in `adapters/recordings/ollama.jsonl` (`origin=recorded`) and a fresh recording made with `OLLAMA_HOST=http://203.0.113.10:11434` both `SUITE PASS`. Live `qwen2.5-coder:1.5b` `SUITE PASS` with and without that variable. `fm` still exits 69 and `adapters/apple-fm.json` is absent. Contract tests: 20 passed.
- Accept "last adapter needed no shared-code change": `shasum -a 256 -c evidence/T66/src-before-last-adapter.sha256` all OK. `new_adapter_needs_no_shared_code_change` passed. The hash file was rewritten in commit `5b45de3` together with the probe-strip edit; the test is the proof used.
- Accept "offline scenario on the local model": `offline_scenario_from_the_recording` ok; `offline_scenario_on_the_local_model` ok, outbound `[]`, `network reachable: true`. 2 passed.
- Adversarial: cloud tags `SUITE FAIL` with `spawns=0`; tampered recording `SUITE FAIL`; `openrouter.ai` manifest exit 2. Raw `ollama --version` with `OLLAMA_HOST` warns it could not connect; the adapter's recorded `cli_version` stays `ollama version is 0.40.21`.
- `python3 scripts/plan.py scope T66` -> 25 files changed, 0 out of scope (committed `main...HEAD` only).
- Review: `evidence/T66/REVIEW.md` ends `VERDICT: PASS`.
## Next
- Supervisor review of this verdict. This session does not commit, merge, or push.
## Decisions
- Codex `live=unverified` with `adapters/recordings/codex.synthetic.jsonl` stays the T13 carve-out and is not a T66 failure.
- Interface-down (`KNOBLER_REQUIRE_OFFLINE=1`) is T92 / CORE-07 beyond this task's Accept. The local-model scenario itself passed.
## Open questions / blockers
- none
## How to verify what is done
- `target/debug/knobler-providers verify adapters/ollama.json adapters/recordings/ollama.jsonl` -> `SUITE PASS`
- `target/debug/knobler-providers live adapters/ollama.json qwen2.5-coder:1.5b "reply with the single word ok"` -> `SUITE PASS`
- `cargo test --offline -p knobler-providers --tests -- --include-ignored --nocapture --test-threads=1` -> contract 20 passed, offline 2 passed, outbound `[]`
- Full transcripts: `evidence/T66/review-cargo-test.txt`, `evidence/T66/review-cli.txt`

# Review T13 — Claude Code, Opus 5.5 (implementer: claude:sonnet)

Base: branch `task-T13` at 81e4342. Build dir `CARGO_TARGET_DIR=/tmp/t13-review-target` because `target/` is not writable in the sandbox. Supervisor `CHECKS.txt`: `CHECKS: PASS`. `python3 scripts/plan.py scope T13` -> `21 files changed, 0 out of scope`.

## Rebuild and tests
- `cargo test -p knobler-providers` -> `test result: ok. 14 passed; 0 failed` (tests/contract.rs: all 14 names listed ok, including seeded_drift_fails_the_suite, quota_is_typed_never_retried_and_pauses_or_falls_back, no_adapter_code_opens_credential_files, provider_secrets_are_stripped_from_child_environment, new_adapter_needs_no_shared_code_change).
- `cargo clippy -p knobler-providers --all-targets -- -D warnings` -> `Finished`, no warnings.

## Acceptance clauses
1. **Both adapters pass the contract suite from their recordings.**
   - `knobler-providers verify adapters/ollama.json adapters/recordings/ollama.jsonl` -> 17 PASS lines, `ollama replay[recorded] SUITE PASS`, exit 0. pass.
   - `knobler-providers verify adapters/codex.json adapters/recordings/codex.synthetic.jsonl` -> `codex replay[synthetic] SUITE PASS`. This is a hand-written fixture based on the vendor docs, not a recording, and the files label it that way. Codex from a recording: **unverified**. See clause 2: until the owner records it outside the sandbox, this is the state the clause expects.
2. **Local runtime live; the sandboxed CLI adapter is marked `unverified` live.**
   - `knobler-providers live adapters/ollama.json qwen2.5-coder:1.5b "reply with the single word ok"` -> `ollama live SUITE PASS`, exit 0. A second run with a longer prompt also gave `SUITE PASS`. pass.
   - Codex: `codex --version` -> `codex-cli 0.174.0`; `ls ~/.codex` -> `Operation not permitted`. The reviewer cannot reach the login either. `adapters/codex.json` has `"live": "unverified"`. pass, as specified.
3. **A seeded drift in a recording fails the suite.** The implementer's test passes. My own seeds, kept in /tmp/t13rev.zRHR and outside the repo:
   - codex `item.completed` renamed to `item.finished` -> `FAIL no_protocol_drift`, `FAIL text_event`, `SUITE FAIL`, exit 1.
   - codex `text` field renamed to `content` -> `SUITE FAIL`.
   - ollama with the answer line removed -> `FAIL text_event`, `SUITE FAIL`.
   - ollama with exit code 0 changed to 1 -> `FAIL no_error_event`, `SUITE FAIL`.
   - ollama with the answer replaced by `Error: pull model manifest: file does not exist` on stdout -> `SUITE PASS`. See defect D1.
   Result: pass. Structured-stream drift is detected.
4. **Simulated quota exhaustion yields a paused step or an eligible fallback.** `quota_is_typed_never_retried_and_pauses_or_falls_back` passes. I read it and the code: `run_quota` checks for a typed `quota_exhausted` event with `exhausted:true`, window `weekly`, no `turn_done`, and that a second send returns `Err(QuotaExhausted)` with spawns staying at 1. `policy::on_quota` returns Fallback only for an allowed candidate that passes `dispatch_gate`; otherwise it returns Pause, and a metered candidate gives Pause. pass.
5. **No adapter opens a provider credential file.**
   - Static: `grep -rnE "fs::|File::" crates/knobler-providers/src` finds only manifest.rs:170 and recording.rs:122 (both after `deny_credential_path`), main.rs:20 read_dir of the manifest dir, and main.rs:93 recording write. There are no `.codex`, `.claude` or Keychain accesses.
   - Adversarial: `knobler-providers verify adapters/codex.json ~/.codex/auth.json` -> `refusing credential path: /Users/.../.codex/auth.json`, exit 2. A manifest named `auth.json` is refused the same way.
   - Runtime: the child-environment strip test passes. The adapter never reads ~/.codex: the sandbox denies it, and the live run of the ollama adapter succeeded without it.
   - `grep -rnE "sk-…|Bearer |/Users/" adapters/ evidence/T13` -> nothing. pass.

## Requirements spot checks
- SEC-07: `paid_or_unknown_billing_blocks_dispatch` passes, and `dispatch_gate` returns BudgetBlocked for Metered or Unknown or for missing evidence.
- SEC-10: `lsof -nP -i` sampled 6 times during the live ollama run shows only `127.0.0.1:11434` and loopback ephemeral ports.
- ORC-02: `knobler-providers eligible adapters` -> `codex`, `ollama`; the executor label is `ollama:qwen2.5-coder:1.5b`.
- ORC-13: a new adapter needs only a manifest (the `sh` test passes). The Agent Client Protocol transport is declared but has no plumbing yet. The implementer disclosed this; both shipped adapters use the headless stream.

## Defects (none block acceptance)
- D1 (minor): text-lines adapters have no drift detection beyond an empty answer or a nonzero exit. An error string on stdout counts as a valid answer. Real ollama writes errors to stderr and exits nonzero, so this is limited.
- D2 (should fix later): `"live": "unverified"` does not gate eligibility. `eligible` offers codex, whose event map and `included` billing are both unconfirmed (its evidence text says "owner confirms"). The daemon should not dispatch to codex until it is recorded or the owner confirms.
- D3 (risk): the codex `event_map` sends every `item.completed` to `text`. Real codex streams also have reasoning, command_execution and file_change items. Items without `item.text` will show up as drift, and reasoning text will be emitted as answer text. A real recording will show this.
- D4 (risk): the ollama manifest does not restrict models. A `*-cloud` model would send inference to ollama.com and break the "local runtime, no metering" billing evidence. Consider a model allowlist or deny pattern in the manifest.
- D5 (minor): the `on_quota` comment says "with quota left", but candidates are not checked for quota. `policy::on_quota` takes only (manifest, allowed). Cancel kills only the direct child; the implementer disclosed this.

## Owner action
Outside the sandbox, run `knobler-providers record adapters/codex.json adapters/recordings/codex.jsonl gpt-5 "reply with the single word ok"`, then `verify` and `live`. This turns codex from `unverified` into verified and checks D3.

VERDICT: PASS

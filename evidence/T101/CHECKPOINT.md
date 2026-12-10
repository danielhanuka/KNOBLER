# Checkpoint T101 — 2026-12-10 — Claude Code claude-opus-5-5 (reviewer, attempt 69)
## Done
- Rebuild/tests: `cargo test --offline --locked -p knoblerd -p kn -p knobler-providers` all ok (knoblerd bin 21 passed, contract 23 passed); CHECKS.txt PASS.
- Live ollama scenario through the daemon: 1 passed, provider_id `ollama`, receipt persisted; own lsof sampler: 222 samples, loopback only (`reviewer69-live.txt`, `reviewer69-peers.txt`).
- Hebrew refusal: live `kn adapter select` codex/nosuch refused in Hebrew; `knoblerd --adapter codex` refused; doctor lists codex unverified, ollama eligible.
- T23 card on main: step 5 still lacks the local-model offline run (outside paths). Offline guard refuses on a reachable host; sandbox-exec network deny -> Operation not permitted.
- REVIEW.md written: VERDICT: BLOCKED (lead must amend the card and/or run the disconnected commands).
## Next
- Lead: actions listed in REVIEW.md "Lead actions required".
## Decisions
- BLOCKED, not FAIL: the remaining items are a ledger edit only the lead may make plus a disconnected-host run; no implementer change can fix them.
## Open questions / blockers
- Whether T101 needs the disconnected run itself or leaves it to T23 (lead/owner decision).
## How to verify what is done
- `KNOBLER_LIVE_MODEL=qwen2.5-coder:1.5b cargo test --offline --locked -p knoblerd --bin knoblerd live_local -- --ignored --nocapture` -> 1 passed, `provider_id":"ollama"`
- `python3 scripts/plan.py scope T101` -> `33 files changed, 0 out of scope`

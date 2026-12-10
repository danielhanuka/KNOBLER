# Checkpoint T110 — 2026-12-10 — Claude Code, claude-sonnet-5-5
## Done
- Model not installed refused: `providers.rs::model_installed` (`ollama list`, 10 s bound) used by `local.adapter.select` in `rpc.rs`; Hebrew error, `invalid`, stored choice untouched.
- `kn doctor`/`adapter list` probe the server fresh: unreachable -> not eligible (`state unavailable`), selection refused with Hebrew text.
- Failed gate -> `policy_denied` with a gate-specific Hebrew message (`GATE_FAILED`), not `provider_unavailable`.
- Binary resolution: `providers::resolve_binary` (PATH, then /opt/homebrew/bin, /usr/local/bin); absolute path in `kn doctor` ("נתיב").
- Tests: `crates/kn/tests/adapters.rs` (4), `rpc.rs` gate test, `providers.rs` resolve test.
## Next
- Nothing; see REPORT.md.
## Decisions
- No gate error kind exists in the frozen schema: carried as `policy_denied` + message (Request in REPORT).
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=<writable> cargo test --offline --locked -p knoblerd -p kn` -> all ok

# Review checkpoint T110 — 2026-12-10 — Claude Code, claude-opus-5-5 (reviewer)
## Done
- Rebuilt and reran `cargo test --offline --locked -p knoblerd -p kn`: all ok.
- Clause 1 (uninstalled model refused): test and live run pass.
- Clause 2 (doctor marks unreachable ollama ineligible): test passes; live check not run because the owner's server was left running.
- Clause 3 (gate failure reported as a gate failure): test passes.
- Clause 4 (launchd PATH, absolute path shown): tests, live run and adversarial PATH case pass.
## Next
- Nothing. See REVIEW.md.

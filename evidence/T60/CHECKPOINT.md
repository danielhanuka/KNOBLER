# Checkpoint T60 — 2026-12-06 — Grok 4.7
## Done
- Headless fixture workflow: `automation/browser` crate, disposable profile, fixture pages under `automation/browser/fixtures/`. `cargo test` and `knobler-browser accept` both report `workflow: pass`.
- STOP: worker is a new process group; hold spawns two `/bin/sleep` children in that group; STOP signals the group. In-process and cross-process tests report no survivors. `stop: pass`. Halt persists until `resume`.
- Revoke after reconnect: `grants.ledger` is rewritten and fsynced; the same broker and a new `Broker::open` both deny with `grant_revoked`. `revoke-reconnect: pass`.
- Live browser: not run. `launch_live_browser` refuses. Accept line is `live-browser: unverified`.
## Next
- Independent review. Rerun the commands under How to verify. Do not launch the owner's browser; G5 accepts the live run.
## Decisions
- Standalone package with an empty `[workspace]` table so it is not absorbed by the root workspace (root `Cargo.toml` is outside the write paths). No third-party crates. Playwright is not adopted.
- Grants reload from disk before every step. Revoke stays in the ledger (the line is marked `revoked`, not deleted).
- STOP writes `halted` and `STOP`, then `/bin/kill` on the worker process group. Grandchildren inherit the group and are not killed by the worker, so the test observes the signal.
- Scratch profiles live under `automation/browser/target/`.
- Owner-facing denials are Hebrew, with LTR isolates around URLs and ids. Machine codes stay English.
## Open questions / blockers
- none
## How to verify what is done
- `cargo test --manifest-path automation/browser/Cargo.toml --offline` -> 6 lib tests, 15 integration tests, all ok
- `automation/browser/target/debug/knobler-browser accept` -> `workflow: pass`, `stop: pass`, `revoke-reconnect: pass`, `live-browser: unverified`, exit 0
- `cargo clippy --manifest-path automation/browser/Cargo.toml --offline --all-targets -- -D warnings` -> exit 0
- `python3 scripts/plan.py scope T60` -> compares committed `main...HEAD` only; this work is uncommitted under `automation/browser/**` and `evidence/T60/**`

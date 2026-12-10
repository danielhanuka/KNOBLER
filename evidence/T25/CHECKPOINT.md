# Checkpoint T25 — 2026-12-06 — Codex GPT-6
## Done
- Owner scenario passed across Unix and authenticated loopback WebSocket without a daemon.
- CORE-05 golden fixtures passed in Rust, Swift and TypeScript. The shared replay fixture passed against both transports, including stale revision, retry and snapshot errors.
- ORC-07 T25 mock acceptance passed with an empty server PATH.
## Next
- Independent review can rerun the commands in REPORT.md.
## Decisions
- Use Python standard library only and a fixture per process. Both transports share the same project timeline.
- Replay starts strictly after the cursor. Reconnecting establishes a new subscription without resetting scenario state.
## Open questions / blockers
- Product-wide ORC-07 acceptance and physical-client integration are unverified by T25.
## How to verify what is done
- `KCP_MOCK_PYTHON="$(command -v python3)" node tools/kcp-mock/check.mjs` prints four PASS lines.
- `bash contracts/check.sh` passes the Rust, Swift and TypeScript contract checks.

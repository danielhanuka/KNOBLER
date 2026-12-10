# Checkpoint T63 — 2026-12-06 04:05 — Antigravity CLI (Gemini 4 Neon)
## Done
- Pinned MCP protocol revisions verified against `modelcontextprotocol.io` (`2026-07-28` primary stateless core with `server/discover` + `_meta`, `2025-11-25` compatibility stateful stdio with `initialize` + `notifications/initialized`); documented in `integrations/mcp/protocol-pin.json` and `integrations/mcp/README.md`.
- Implemented `crates/knobler-mcp` library (`src/lib.rs`, `src/protocol.rs`, `src/policy.rs`, `src/server.rs`, `src/client.rs`) with zero new third-party dependencies.
- Implemented standalone binaries `knobler-mcp-server` (`src/bin/knobler-mcp-server.rs`) and `knobler-mcp-client` (`src/bin/knobler-mcp-client.rs`).
- Added Rust integration/contract test suite (`crates/knobler-mcp/tests/mcp_contract.rs` — 5/5 passed, 0 clippy warnings) and external Python verification scripts (`integrations/mcp/external_client_verify.py`, `integrations/mcp/fixture_peer_server.py`).
- Wrote final evidence report in `evidence/T63/REPORT.md`.
## Next
- Supervisor runs checks and independent review on `task-T63`.
## Decisions
- Every `tools/call` (including unknown tool names) passes through `knobler_policy::authorize` and logs an immutable `policy_decision` row in `knobler-store`'s hash-chained SQLite WAL journal before any tool handler executes.
- External MCP tool outputs returned by `McpClient` are always marked `tainted: true` with provenance (`mcp://<server>/<tool>`).
- Unpinned MCP protocol revisions, JSON-RPC batch arrays, and explicit `id: null` requests are rejected fail-closed (`-32022` / `-32600`).
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR="${TMPDIR}cargo-target" cargo test -p knobler-mcp` -> 5 passed, 0 failed
- `CARGO_TARGET_DIR="${TMPDIR}cargo-target" cargo clippy -p knobler-mcp --all-targets -- -D warnings` -> 0 warnings
- `python3 integrations/mcp/external_client_verify.py --server "${TMPDIR}cargo-target/debug/knobler-mcp-server"` -> `"status": "PASS"` with logged `policy.allow`, `policy.deny.scope`, and `policy.ask.tainted_sink`
- `python3 scripts/plan.py scope T63` -> 0 out of scope

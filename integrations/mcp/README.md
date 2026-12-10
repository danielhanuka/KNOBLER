# KNOBLER MCP Integration (`AUT-04`)

KNOBLER speaks the **Model Context Protocol (MCP)** in both directions:

1. **MCP server (`knobler-mcp-server`)**: exposes KNOBLER tools over stdio under `knobler-policy` authorization and `knobler-store` hash-chained audit logging.
2. **MCP client (`knobler-mcp-client` / `knobler_mcp::McpClient`)**: connects to external MCP tool servers, enforces pinned protocol revisions, tags all external tool output as `tainted = true` with provenance, supports policy-gated outbound calls, and terminates spawned subprocesses cleanly on shutdown or drop.

## Pinned Protocol Revisions

Verified against the official MCP specification on **2026-12-06** (see [protocol-pin.json](protocol-pin.json)):

- **Primary**: `2026-07-28` — stateless core using `server/discover`, per-request `_meta["io.modelcontextprotocol/protocolVersion"]`, and error code `-32022` (`UnsupportedProtocolVersionError`).
- **Compatibility**: `2025-11-25` — stateful stdio handshake (`initialize` + `notifications/initialized`) for existing external MCP clients.
- **Unpinned revisions & JSON-RPC batch arrays**: rejected fail-closed (`-32022` / `-32600`).

## Policy & Audit Boundary

Every `tools/call` handled by `knobler-mcp-server` (including unknown tool names) is evaluated by `knobler_policy::authorize` against the owner-approved `PlanScope` loaded from `--policy <FILE>` and appended as an immutable `policy_decision` row to `knobler-store`'s hash-chained SQLite WAL journal before any tool handler executes:

- `Allow`: increments budget, executes tool, logs `policy.allow`.
- `Ask` (tainted input reaching a privileged sink such as `Capability::Network`): refuses execution (`-32000`, Hebrew UX message, `data.decision = "ask"`), logs `policy.ask.tainted_sink`.
- `Deny` (`scope`, `approval_required`, `approval_mismatch`, `expired`, `budget`): refuses execution (`-32000`, Hebrew UX message, `data.decision = "deny"`), logs `policy.deny.<reason>`.

## Policy File Schema

```json
{
  "project": "demo",
  "plan_digest": "0101010101010101010101010101010101010101010101010101010101010101",
  "approved": true,
  "budget": 10,
  "expires_at": 2000000000,
  "capabilities": [
    "tool:knobler.audit.verify",
    "tool:knobler.journal.search",
    "tool:knobler.project.state"
  ]
}
```

## Verification

- Rust unit and end-to-end contract suite:
  ```bash
  cargo test -p knobler-mcp
  ```
- Independent external Python MCP client verifying `knobler-mcp-server` (`2026-07-28` + `2025-11-25`, allowed tool call, denied tool call logged in SQLite audit journal, tainted sink `Ask`, unpinned version rejection):
  ```bash
  python3 integrations/mcp/external_client_verify.py --server <path-to-knobler-mcp-server>
  ```
- External Python MCP fixture peer for testing `knobler-mcp-client`:
  ```bash
  knobler-mcp-client --name fixture probe -- python3 integrations/mcp/fixture_peer_server.py --mode 2026-07-28
  ```

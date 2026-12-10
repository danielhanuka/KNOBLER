# Report T63

1. **Task, branch, base revision, tool and model**
   - Task: `T63` (role `automation`, phase `5`, requirement `AUT-04`, attempt 2)
   - Branch: `task-T63`
   - Base revision: `d4557b7f7a5f7565fdfcc7d6ee35d68497add019` (attempt 1 partial commit on top of `7cdef42`)
   - Tool and model: Antigravity CLI (`agy`), Gemini 4 Neon

2. **Environment**
   - Hardware: Apple Silicon (`arm64`)
   - OS: macOS `27.2.1` (Build `26B131`)
   - Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`
   - Python: `Python 3.12.16`
   - Verified MCP protocol revisions (checked 2026-12-06 against `modelcontextprotocol.io`): primary `2026-07-28` (stateless core with `server/discover` and per-request `_meta["io.modelcontextprotocol/protocolVersion"]`), compatibility `2025-11-25` (stateful stdio `initialize` + `notifications/initialized`).

3. **Acceptance**

   - **Clause 1**: `an external MCP client lists and calls a KNOBLER tool; a denied call is logged.` (and `AUT-04`: `An external MCP client lists and calls a KNOBLER tool under policy`)
     - Command:
       ```bash
       CARGO_TARGET_DIR="${TMPDIR}cargo-target" cargo build -p knobler-mcp --bins && \
       python3 integrations/mcp/external_client_verify.py --server "${TMPDIR}cargo-target/debug/knobler-mcp-server"
       ```
     - Verbatim output:
       ```json
       {
         "status": "PASS",
         "pinned_versions": [
           "2026-07-28",
           "2025-11-25"
         ],
         "tools_listed": [
           "knobler.audit.verify",
           "knobler.egress.dispatch",
           "knobler.journal.search",
           "knobler.journal.tail",
           "knobler.project.note",
           "knobler.project.state"
         ],
         "allowed_call_head_seq": 4,
         "denied_call": {
           "tool": "knobler.project.note",
           "code": -32000,
           "decision": "deny",
           "reason": "scope",
           "audit_seq": 2,
           "audit_kind": "policy.deny.scope",
           "hebrew_message": "הפעלת הכלי ⁨knobler.project.note⁩ נחסמה על ידי מדיניות ההרשאות (חריגה מתחום ההרשאות המותר). דבר לא בוצע והניסיון תועד ביומן הביקורת. הוסיפו את ההרשאה לתוכנית מאושרת אם הפעולה נדרשת."
         },
         "tainted_sink_ask": {
           "tool": "knobler.egress.dispatch",
           "code": -32000,
           "decision": "ask",
           "reason": "tainted_sink",
           "audit_seq": 3,
           "audit_kind": "policy.ask.tainted_sink"
         },
         "journal_rows": [
           {
             "seq": 1,
             "project": "ext-demo",
             "entity_type": "policy_decision",
             "kind": "policy.allow"
           },
           {
             "seq": 2,
             "project": "ext-demo",
             "entity_type": "policy_decision",
             "kind": "policy.deny.scope"
           },
           {
             "seq": 3,
             "project": "ext-demo",
             "entity_type": "policy_decision",
             "kind": "policy.ask.tainted_sink"
           },
           {
             "seq": 4,
             "project": "ext-demo",
             "entity_type": "policy_decision",
             "kind": "policy.allow"
           }
         ]
       }
       ```
     - Result: `pass`

   - **Clause 2 (MCP client for tools, protocol pinning, taint tagging, policy gating, and lint checks)**:
     - Commands:
       ```bash
       CARGO_TARGET_DIR="${TMPDIR}cargo-target" cargo test -p knobler-mcp && \
       CARGO_TARGET_DIR="${TMPDIR}cargo-target" cargo clippy -p knobler-mcp --all-targets -- -D warnings && \
       "${TMPDIR}cargo-target/debug/knobler-mcp-client" --name fixture --now 1796500000 probe -- python3 integrations/mcp/fixture_peer_server.py --mode 2026-07-28 && \
       "${TMPDIR}cargo-target/debug/knobler-mcp-client" --name fixture --mode 2025-11-25 call-tool fixture.add '{"a":17,"b":25}' -- python3 integrations/mcp/fixture_peer_server.py --mode 2025-11-25
       ```
     - Verbatim output (deciding lines):
       ```text
       running 5 tests
       test protocol_pinning_rejects_unpinned_revisions_batches_and_null_ids ... ok
       test stdio_client_talks_to_knobler_mcp_server_binary_under_policy ... ok
       test budget_exhaustion_cross_project_denial_and_tail_isolation ... ok
       test server_enforces_policy_logs_denials_and_preserves_hebrew_bytes ... ok
       test client_connects_to_external_python_peer_and_rejects_unpinned_revisions ... ok

       test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.12s
       Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.61s
       {"authenticated":true,"configured":true,"current_failure":null,"last_probe_at":1796500000,"name":"fixture","protocol_version":"2026-07-28","tested_ops":["handshake","ping","tools/list"]}
       {"provenance":"mcp://fixture/fixture.add","result":{"content":[{"text":"42","type":"text"}],"isError":false},"tainted":true}
       ```
     - Result: `pass`

   - **Scope check**:
     - Command: `python3 scripts/plan.py scope T63`
     - Verbatim output: `3 files changed, 0 out of scope` (rechecked after writing this report)
     - Result: `pass`

4. **Fixture hashes (sha256)**
   - `02ad1913ef54b1120e9f471f9891327752b3deaa0d38aca1482e582ae4745fe4  integrations/mcp/protocol-pin.json`
   - `fbbe7f7f771043bf5001a07bcf83781efb3e3c57c4d4b3b2c49e3c6fbf920536  integrations/mcp/fixture_peer_server.py`
   - `3f849e23be32ae5fd81af0e4f189ee325624ad02913c9f19a43c3a3c396db7e6  integrations/mcp/external_client_verify.py`

5. **Files added or changed**
   - `crates/knobler-mcp/Cargo.toml` (from attempt 1; workspace member manifest, zero new third-party crates)
   - `crates/knobler-mcp/THIRD_PARTY.md` (from attempt 1; records reuse of workspace crates and pinned `tempfile =3.23.0`)
   - `crates/knobler-mcp/src/lib.rs` (crate root and public exports)
   - `crates/knobler-mcp/src/protocol.rs` (pinned MCP `2026-07-28` / `2025-11-25` wire types, strict `id: null` and batch rejection, `DiscoverResult`, `InitializeResult`, `_meta` helpers)
   - `crates/knobler-mcp/src/policy.rs` (`PolicyConfig`, `PolicyGate`, `knobler_policy::authorize` + `knobler_store` audit logging bridge, Hebrew-first denial messages with directional isolates)
   - `crates/knobler-mcp/src/server.rs` (policy-gated `McpServer` with 6 built-in KNOBLER tools and stdio NDJSON framing)
   - `crates/knobler-mcp/src/client.rs` (pinned `McpClient`, `StdioTransport` with kill/reap on shutdown/drop, `TaintedToolOutput`, `ConnectorStatus`, policy-gated outbound `call_tool_under_policy`)
   - `crates/knobler-mcp/src/bin/knobler-mcp-server.rs` (standalone stdio MCP server binary)
   - `crates/knobler-mcp/src/bin/knobler-mcp-client.rs` (standalone stdio MCP client CLI binary)
   - `crates/knobler-mcp/tests/mcp_contract.rs` (5 Rust unit/integration/subprocess contract tests)
   - `integrations/mcp/protocol-pin.json` (machine-readable MCP protocol revision pin verified on 2026-12-06)
   - `integrations/mcp/README.md` (engineering documentation for MCP server, client, policy schema, and verification commands)
   - `integrations/mcp/external_client_verify.py` (independent Python stdlib external MCP client verifying `knobler-mcp-server` and its SQLite audit journal)
   - `integrations/mcp/fixture_peer_server.py` (independent Python stdlib external MCP tool server fixture for `2026-07-28`, `2025-11-25`, and unpinned rejection tests)
   - `evidence/T63/CHECKPOINT.md` (task checkpoint)
   - `evidence/T63/REPORT.md` (this report)
   - `Cargo.lock` (regenerated by `cargo` for the new `knobler-mcp` workspace member; excluded by `plan.py scope`)

6. **Requests**
   - `Operation not permitted (os error 1)` occurred when running `cargo check -p knobler-mcp` without `CARGO_TARGET_DIR`, because Cargo attempted to create a temporary `target*` directory at the worktree root outside task write paths. Building with `CARGO_TARGET_DIR="${TMPDIR}cargo-target"` uses the session's granted `TMPDIR` cleanly.
   - No contract changes or out-of-scope edits required.

7. **Open risks and next action**
   - Open risks:
     - `knobler-mcp-server` currently reads a static owner-approved `--policy` snapshot and operates over stdio NDJSON (standard local MCP transport). Live daemon integration (hot-reloading grants from `knoblerd` over KCP and streaming Streamable HTTP MCP transport if ever required) will be wired when `knoblerd` and T64 connectors integrate the crate.
     - `knobler.egress.dispatch` is a policy/taint-sink boundary tool that verifies `Capability::Network` + taint `Ask` without performing live outbound HTTP calls; real external connector transports belong to T64 (`integrations/connectors/**`).
   - Next action: Supervisor runs deterministic checks and queues an independent review on branch `task-T63`.

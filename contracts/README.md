# KCP v0

`kcp-v0.schema.json` defines KCP wire messages and the adapter, sandbox, policy and gate types. Commands use JSON-RPC 2.0 string correlation IDs. Command metadata goes inside `params`. Method-specific data can go in the `payload` object. A retry keeps the same `op_id` and can use a new JSON-RPC correlation ID. Revisions and sequences are bounded by JavaScript's safe integer range.

Rust and Swift provide structural serialization types. Peers must enforce the schema's semantic conditions and stateful rules at dispatch. Typed readers ignore unfamiliar optional properties on known records. Preserve existing required fields, wire values and field meanings within v0. Add fields as optional and add fixtures for extensions.

- Regenerate with `bash contracts/generate.sh --write`.
- Compare checked-in output with `bash contracts/generate.sh --check`. The full repository CI already invokes this check through `scripts/contract_drift.py`.
- Run the three language suites with `bash contracts/check.sh`. The script requires Cargo, Swift, TypeScript and Node.

`fixtures/contracts/golden.json` contains the shared wire values. Each entry names a schema definition in `type` and its wire value in `value`.

`run-replay.json` is the T25 mock script. Each step pairs a command and response with either committed events or a replay list. A retention floor is the oldest cursor that can resume without a snapshot. The Rust scenario test checks that a stale revision commits no events, the first outcome survives an idempotent retry, and replay yields exactly the events after the cursor. The scenario uses synthetic hash strings.

`provider-quota.json` is a T26 adapter script. Calls are ordered and the stream emits a quota event with the provider's stated reset time. The fixture ends at exhaustion.

The supervisor applies `kcp-v0-frozen` to the integrated revision that contains the schema and compatibility fixtures.

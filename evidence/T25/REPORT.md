# Report T25

1. KCP fixture server, branch `task-T25`, base `9981ebeaf96e69103ad8b25c0482df4dd5fa5a9c`. Codex GPT-6.
2. Darwin arm64, macOS 27.2.1 (26B131), Python 3.12.16, Node v24.23.0, Cargo 1.100.1, Apple Swift 6.4.2, TypeScript 7.0.2.

## Acceptance

### A scripted client completes the owner scenario against the mock; client tasks can run with no daemon.

Command: `KCP_MOCK_PYTHON="$(command -v python3)" node tools/kcp-mock/check.mjs`

```text
PASS owner scenario: Unix commands, authenticated WebSocket live events, reconnect, exact replay, stale revision and STOP
PASS shared replay fixture over unix: stale revision, idempotency, exclusive replay and snapshot_required
PASS shared replay fixture over websocket: stale revision, idempotency, exclusive replay and snapshot_required
PASS mock acceptance with an empty server PATH
```

Result: pass. The script starts its own mock in a private runtime directory. It drives project selection, a Hebrew conversation, plan proposal and approval, simulated worker and review evidence, WebSocket reconnect from a saved cursor, and STOP. Real client binaries and physical-device integration are unverified.

### CORE-05. Same golden fixtures pass in Rust, Swift and TS; stale revision rejected; replay from sequence N is exact.

Command: `bash contracts/check.sh`

```text
KCP generated types match schema
running 4 tests
test wire_integer_bounds ... ok
test additive_optional_properties ... ok
test stale_revision_idempotency_and_exact_replay ... ok
test golden_contracts ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
Swift round-tripped 18 golden fixtures
TypeScript round-tripped 18 golden fixtures and validated both scenarios
```

Command: `KCP_MOCK_PYTHON="$(command -v python3)" node tools/kcp-mock/check.mjs`

```text
PASS shared replay fixture over unix: stale revision, idempotency, exclusive replay and snapshot_required
PASS shared replay fixture over websocket: stale revision, idempotency, exclusive replay and snapshot_required
```

Result: pass. The live scripted client compares the stale response and replay event objects to the T06 fixture on both transports.

### ORC-07. All acceptance suites pass with no real provider installed.

Command: `KCP_MOCK_PYTHON="$(command -v python3)" node tools/kcp-mock/check.mjs`

```text
PASS mock acceptance with an empty server PATH
```

Result: pass for the T25 suite with provider lookup unavailable and zero provider calls. Product-wide acceptance suites and physical absence of installed providers are unverified.

## Fixture hashes (SHA-256)

```text
6e0efc8d30236a4e3c17d3d71fa65b8ee7787a1946b1c084700b264c5c72c851  tools/kcp-mock/owner.json
ecf58aa578d622778624d678d68d4c32fa0797b519fd66d924187515a0886917  fixtures/contracts/golden.json
f46371e2901f4934775b457566cc7be2472dbd30578b6df082b35f11a5fdc79a  fixtures/contracts/run-replay.json
f7afdef49a98d70f667534ed08e6741333a33e5407428b0b081014b14b62c618  fixtures/contracts/provider-quota.json
```

## Files added

- `tools/kcp-mock/server.py` serves Unix JSON lines and authenticated loopback WebSocket.
- `tools/kcp-mock/scenario.py` validates commands and dispatches fixture steps and replay.
- `tools/kcp-mock/owner.json` defines the owner scenario.
- `tools/kcp-mock/check.mjs` checks both transports with a standalone scripted client.
- `tools/kcp-mock/README.md` documents launch, framing, authentication and scenario behavior.
- `evidence/T25/CHECKPOINT.md` records progress.
- `evidence/T25/REPORT.md` records acceptance results.

## Requests

None.

## Open risks and next action

The mock uses a single project revision timeline and in-memory state. The owner fixture uses synthetic worktree, check, diff and hash values. App integration and full provider-free product acceptance remain downstream checks.

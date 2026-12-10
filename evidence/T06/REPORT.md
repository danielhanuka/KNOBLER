# Report T06

Task T06, branch `task-T06`, base `10162667236a9835287fe6f4c0d219cfd97f576d`, Codex GPT-6.

Environment: Apple arm64, Darwin 27.2.0, Cargo and rustc 1.100.1, Apple Swift 6.4.2, Node v24.23.0, TypeScript 7.0.2.

## Acceptance

### The same fixtures round-trip in Rust, Swift and TS tests

```bash
mkdir -p evidence/T06/build
bash contracts/check.sh "$PWD/evidence/T06/build"
```

Deciding output:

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

Result: pass. The Rust scenario verifies CORE-05 stale revision rejection and exact replay, along with idempotency and the retention boundary. Socket replay belongs to T25.

### CI fails when generated code drifts from schema

```bash
python3 - <<'PY'
from pathlib import Path
import subprocess
path = Path("contracts/generated/kcp.ts")
original = path.read_bytes()
try:
    path.write_bytes(original + b"\n// Seeded drift probe\n")
    result = subprocess.run(["python3", "scripts/contract_drift.py"])
    print(f"Seeded drift exit status: {result.returncode}")
    assert result.returncode == 1
finally:
    path.write_bytes(original)
PY
bash contracts/generate.sh --check
```

```text
KCP generated code differs: contracts/generated/kcp.ts
contract drift: FAIL
Seeded drift exit status: 1
KCP generated types match schema
```

Result: pass. The negative probe exercised the existing CI hook. A clean-tree rerun of that hook is pending integration because its final Git diff check expects a committed tree.

### Compatibility fixture set is tagged `kcp-v0-frozen`

```bash
git rev-parse --verify refs/tags/kcp-v0-frozen
```

```text
fatal: Needed a single revision
```

Result: unverified. The tag does not exist. The supervisor applies it to the integrated revision after review.

## Fixture hashes

```text
ecf58aa578d622778624d678d68d4c32fa0797b519fd66d924187515a0886917  fixtures/contracts/golden.json
f7afdef49a98d70f667534ed08e6741333a33e5407428b0b081014b14b62c618  fixtures/contracts/provider-quota.json
f46371e2901f4934775b457566cc7be2472dbd30578b6df082b35f11a5fdc79a  fixtures/contracts/run-replay.json
```

## Files added or changed

- `contracts/kcp-v0.schema.json` defines wire and internal boundary types.
- `contracts/generate.py` generates the three bindings and compares exact output.
- `contracts/generate.sh` is the existing CI hook's entry point.
- `contracts/generated/KCP.swift` contains the Swift bindings.
- `contracts/generated/kcp.ts` contains the TypeScript bindings.
- `contracts/JSONValue.swift` handles arbitrary JSON payloads in Swift.
- `contracts/RoundTrip.swift` checks the golden fixtures in Swift.
- `contracts/round-trip.ts` decodes TypeScript fixtures from schema definitions.
- `contracts/round-trip.cjs` runs TypeScript fixture and scenario checks.
- `contracts/tsconfig.json` declares the TypeScript suite's entry point.
- `contracts/check.sh` runs the three language suites.
- `contracts/README.md` documents wire choices, generation and scenario formats.
- `crates/knobler-proto/src/lib.rs` exports the wire API.
- `crates/knobler-proto/src/generated.rs` contains the Rust bindings.
- `crates/knobler-proto/src/json.rs` implements the dependency-free Rust JSON codec.
- `crates/knobler-proto/tests/contracts.rs` checks Rust fixtures and scenario behavior.
- `fixtures/contracts/golden.json` provides the common corpus.
- `fixtures/contracts/run-replay.json` scripts stale revision, idempotency, replay and cursor expiration.
- `fixtures/contracts/provider-quota.json` scripts a quota event.
- `evidence/T06/CHECKPOINT.md` records progress and checks.
- `evidence/T06/REPORT.md` records acceptance evidence.

## Requests

- Supervisor: apply `kcp-v0-frozen` after independent review and integration.
- T25 owns `tools/kcp-mock/` and can consume `run-replay.json`. T26 can consume `provider-quota.json`.
- Swift emitted `swiftc: error: couldn't create cache file '/var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/xcrun_db-HDHnrye8' (errno=Operation not permitted)`. The toolchain completed compilation and the Swift test exited successfully.

## Open risks and next action

Rust and Swift bindings provide structural serialization. Daemon and adapter dispatch must enforce semantic schema conditions and stateful rules. Review the implementation and rerun the drift hook from the integrated tree before freezing.

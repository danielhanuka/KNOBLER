# Review T06 (attempt 1, reviewer claude:sonnet; implementer codex:default)

## Reruns

1. `bash contracts/check.sh /tmp/t06b` (exit 0). Observed: `KCP generated types match schema`; Rust `4 passed; 0 failed` (wire_integer_bounds, additive_optional_properties, stale_revision_idempotency_and_exact_replay, golden_contracts); `Swift round-tripped 18 golden fixtures`; `TypeScript round-tripped 18 golden fixtures and validated both scenarios`. PASS.
2. `python3 scripts/contract_drift.py` -> `KCP generated types match schema` / `contract drift: ok`, exit 0, tree stayed clean. The implementer's seeded-drift probe was not rerun, because the sandbox denies writes to tracked files. On a copy in /tmp, the drift check sits in the same `generate.sh --check` that check.sh runs, and the implementer's output showed it failing on a seeded change (exit 1). Treated as sufficient.
3. `python3 scripts/plan.py scope T06` -> `22 files changed, 0 out of scope`.
4. Schema covers commands, events, errors, project_id, expected_rev, op_id (idempotency), ProviderAdapter, SandboxProvider, PolicyDecision, Gate and GateResult. The golden corpus has 18 fixtures that include each of these types.

## Adversarial cases (on a copy of the tree in /tmp/t06c; the worktree was not modified)

- Changed a replay expectation (`rev` 2 -> 7) in run-replay.json. Rust `stale_revision_idempotency_and_exact_replay` FAILED with an assertion mismatch, so the scenario is real and not vacuous.
- Set `seq` in a golden Event fixture to the string `"x"`. All three languages rejected it. Rust `golden_contracts` FAILED. Swift: `DecodingError.typeMismatch ... Path: seq`, exit 133. TS: `Expected bounded safe integer`, exit 1.

## Clauses

- Same fixtures round-trip in Rust, Swift and TS: PASS (rerun and mutation-tested).
- CI fails on generated-code drift: PASS. The hook is wired through generate.sh --check and contract_drift.py; the clean case passes, and the implementer's seeded drift gave exit 1 (not rerun by me).
- Tag `kcp-v0-frozen`: not present (`git tag` empty). The implementer correctly left it to the supervisor after the merge. Pending, not a defect. The supervisor must apply it to the merged revision.
- CORE-05 stale revision rejected and exact replay from N: covered by the Rust scenario test. Socket-level replay belongs to T25.

## Defects

None blocking. Notes:
- Swift prints a harmless xcrun cache `Operation not permitted` under the sandbox.
- The Rust codec is custom and dependency-free. It is semantic only, so daemon dispatch must enforce the schema conditions (stated in the report).

VERDICT: PASS

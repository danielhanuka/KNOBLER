# Checkpoint T31 — 2026-12-06 — Codex
## Done
- Read the task brief, evidence skill and performance targets.
## Next
- Implement and test the completion gate, diff scope, auditor and performance smoke.
## Decisions
- Keep the completion state private to the gate crate and use injected, supervisor-controlled probes.
## Open questions / blockers
- Engine integration and full device performance measurements are unavailable in this phase-one checkout.
## How to verify what is done
- `python3 scripts/plan.py brief T31` prints the authorized paths and acceptance.

## Acceptance checkpoint — false success
- Ten fixture claims printed DONE or supplied passing gate inputs alongside the seeded failure. All ten were rejected with saved failure evidence. The passing control reached DONE.
- Verification: `CARGO_TARGET_DIR="$PWD/crates/knobler-gates/.task-target" cargo test -p knobler-gates --offline -- --nocapture` → `10 seeded false-success scenarios, 0 DONE; passing control reached DONE`.

## Acceptance checkpoint — completion writer
- The crate-wide completion assignment search found only the gate runner. The external compile-fail doctest confirmed private completion state with E0451.
- Next: run lint and scope checks, then write the final report with performance integration blockers.

## Acceptance checkpoint — performance
- The core smoke gate passed with synthetic samples and rejected missing measurements and excessive p95. Lint and formatting passed.
- Owner-device benchmarks and CI invocation remain blocked on live adapters and out-of-scope integration. See REPORT.md.
review done: PASS

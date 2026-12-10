# Checkpoint T32 — 2026-12-06 — Codex
## Done
- Located the frozen KCP error enum and client package boundaries.
## Next
- Write structured fixtures, catalog, schema coverage tests and the device audit.
## Decisions
- Use UTF-8 JSON shared by all clients and test catalog coverage against the frozen schema.
## Open questions / blockers
- Client resource loading and package tests require changes outside T32 paths.
## How to verify what is done
- `python3 scripts/plan.py brief T32` lists the authorized paths and acceptance.

## Fixture and catalog results
- `python3 fixtures/hebrew/test_fixtures.py -v` passed all three tests.
- An in-memory mutation adding an uncataloged KCP error made the coverage test fail.
- Next is the audit procedure and client integration handoff. Package consumption and device audits remain unverified.

## Audit and handoff
- Added the per-client procedure and evidence template in `design/hebrew-audit.md`.
- Local Core Text probe found Hebrew sample coverage in Arial Hebrew and Courier New. Line metrics and fallback on product surfaces remain unverified.
- Next is owner coordination for package wiring and T20 device evidence. See Requests in `REPORT.md`.

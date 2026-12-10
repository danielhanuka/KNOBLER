# Checkpoint T07 — 2026-12-06 — Codex GPT-6

## Done
- Task acceptance and CORE-02: 50 seeded SIGKILL trials passed. Committed DAG history survived, the interrupted leaf was retryable, completed steps were terminal, and the chain and committed attachment references verified.
- Task acceptance: an actual SQLITE_FULL error rolled back the state change and event.
- SEC-04: store audit detected 13 field mutations and tail deletion. Production `kn audit verify` is unverified because `crates/kn` is the T11 skeleton and outside write scope.
- CORE-10: a 50,000,000-byte output was represented by a 32-byte journal address. Replay and export/restore preserved the bytes. A corrupted export failed verification.
- Hebrew FTS5: project-scoped search retained original bytes and worked after rebuilding both projections.

## Next
- Independent review can re-run the commands in REPORT.md. T11 owns the production CLI check.

## Decisions
- Bundle SQLite 3.51.3 with FTS5 and the WAL-reset fix.
- Verify in an isolated copy under evidence/T07 so Cargo does not update the workspace lockfile.

## Open questions / blockers
- T11 owns production CLI integration. The workspace lockfile belongs to the supervisor.

## How to verify what is done
- `cargo test --manifest-path evidence/T07/.verification/Cargo.toml -p knobler-store -- --nocapture` after preparing the isolated workspace as described in REPORT.md.

# Review T07 — reviewer (Sonnet 5.5), implementer codex:default

## Commands and observed output
- `cargo test -p knobler-store` (real workspace, not the implementer's isolated copy):
  `test result: ok. 7 passed; 0 failed` — fifty_seeded_sigkill_trials, sqlite_full_rolls_back, audit_detects_row_tampering, large_output_survives_export_restore_and_replay, hebrew_index_rebuild_and_scope, sqlite_build_evidence, crash_writer_child.
- `evidence/T07/CHECKS.txt`: supervisor ci.sh --fast exit 0.
- Code read of `lib.rs`, `cas.rs`, `schema.sql`, tests (kill via `child.kill()` asserting `signal()==Some(9)`, child confirmed at commit boundary; disk-full via `max_page_count`).

## Accept clauses
- 50 kill trials: state consistent, chain verifies, no orphan reference — PASS (rerun). CAS object is fsynced before the transaction references it; reference + head update are in one transaction.
- Disk-full fails closed — PASS (real SQLITE_FULL, rollback, reopen checked).
- CORE-02: append-only triggers, op-id idempotency, completed step terminal (`CompletedStep`) — PASS.
- SEC-04: store-level tamper/tail-deletion detection PASS (`audit_verify`: chain, digest over all fields, head). `kn audit verify` itself unverified; the `kn` crate is a T11 skeleton, so this is outside T07 paths. Acceptable and recorded as a request.
- CORE-10: 50 MB stored as a 32-byte address, replay/export OK, 65,536 inline boundary — PASS.
- SQLite source ID, build options, FTS5 and the 3.51.3 WAL-reset fix are recorded; `open` refuses older versions.

## Defects / notes (non-blocking)
- Orphan CAS files from a killed writer are possible (unreferenced, not dangling); no GC. Documented by implementer; "no orphan reference" holds.
- A fully recomputed history is undetectable without an external checkpoint (documented).
- Triggers could be dropped by someone with direct DB write access; out of scope for the chain's threat model.
- The implementer's report says "Codex GPT-6"; not checked.

VERDICT: PASS

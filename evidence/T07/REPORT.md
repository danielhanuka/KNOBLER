# Report T07

Branch `task-T07`, base `9981ebeaf96e69103ad8b25c0482df4dd5fa5a9c`, Codex GPT-6. Apple Silicon arm64, macOS 27.2.1 (26B131), rustc 1.100.1, Cargo 1.100.1, clang 21.0.0.

## Acceptance

Commands from the task worktree. The isolated workspace retains the root package and lint settings and avoids editing the supervisor-owned lockfile. Full-workspace integration is unverified.

```sh
mkdir -p evidence/T07/.verification/crates
cp Cargo.toml evidence/T07/.verification/Cargo.toml
cp -R crates/knobler-store evidence/T07/.verification/crates/
sed -i '' 's@members = .*@members = ["crates/knobler-store"]@' evidence/T07/.verification/Cargo.toml
cargo clippy --manifest-path evidence/T07/.verification/Cargo.toml -p knobler-store --all-targets -- -D warnings
cargo test --manifest-path evidence/T07/.verification/Cargo.toml -p knobler-store -- --nocapture > evidence/T07/.verification/test-output.txt 2>&1
rustfmt --edition 2024 --check crates/knobler-store/src/{lib,cas,snapshot,tests}.rs
git diff --check
```

Clippy, rustfmt and diff checks exited 0. The Cargo test command above ran every probe below.

### Task acceptance and CORE-02

Kill the writer during a transaction 50 times mid-DAG. Recover consistent state and preserve committed events with no duplicate completed step, broken hash chain or dangling attachment reference.

`tests::fifty_seeded_sigkill_trials` kills the child after state, event and head writes, before commit, then compares the reopened history, rebuilds projections, retries the interrupted leaf and verifies that completed steps reject fresh dispatch operations.

```text
50 seeded SIGKILL trials: committed events preserved, no duplicate step, chain and references verified
test tests::fifty_seeded_sigkill_trials ... ok
```

Result: pass.

### Task acceptance, disk full

Disk-full injection fails closed. `tests::sqlite_full_rolls_back` sets SQLite's maximum page count to its current allocation, asserts `SQLITE_FULL` and reopens to check persisted state.

```text
SQLITE_FULL: no completion, event, search entry or dangling reference committed
test tests::sqlite_full_rolls_back ... ok
```

Result: pass.

### SEC-04

Tampering with any row is detected by `kn audit verify`. `tests::audit_detects_row_tampering` exercises append-only trigger enforcement, event field changes and tail deletion against the store verifier.

```text
Audit rejected 13 event-field mutations and tail deletion
test tests::audit_detects_row_tampering ... ok
```

Result: store verifier pass. Production `kn audit verify` unverified. `crates/kn/src/main.rs` remains a skeleton owned by T11.

### CORE-10

A 50 MB tool output is stored as a reference. Replay and export remain intact. `tests::large_output_survives_export_restore_and_replay` also checks the 65,536-byte inline boundary and rejects a corrupted snapshot.

```text
50,000,000 bytes: 32-byte address, replay and round-trip export verified, corrupt export rejected
Output SHA-256: 91a431b335086e06799e44e440bd698f14b9df1672de8a8b7a9b28d9c184a3e6
test tests::large_output_survives_export_restore_and_replay ... ok
```

Result: pass. The payload fixture is 50,000,000 consecutive bytes of value 0x41.

### Hebrew search and SQLite runtime

`tests::hebrew_index_rebuild_and_scope` and `tests::sqlite_build_evidence` produced:

```text
SQLite 3.51.3
Source ID: 2026-03-13 10:38:09 737ae4a34738ffa0c3ff7f9bb18df914dd1cad163f28fd6b6e114a344fe6d618
Compile options: ATOMIC_INTRINSICS=1, COMPILER=clang-21.0.0, DEFAULT_AUTOVACUUM, DEFAULT_CACHE_SIZE=-2000, DEFAULT_FILE_FORMAT=4, DEFAULT_FOREIGN_KEYS, DEFAULT_JOURNAL_SIZE_LIMIT=-1, DEFAULT_MMAP_SIZE=0, DEFAULT_PAGE_SIZE=4096, DEFAULT_PCACHE_INITSZ=20, DEFAULT_RECURSIVE_TRIGGERS, DEFAULT_SECTOR_SIZE=4096, DEFAULT_SYNCHRONOUS=2, DEFAULT_WAL_AUTOCHECKPOINT=1000, DEFAULT_WAL_SYNCHRONOUS=2, DEFAULT_WORKER_THREADS=0, DIRECT_OVERFLOW_READ, ENABLE_API_ARMOR, ENABLE_COLUMN_METADATA, ENABLE_DBSTAT_VTAB, ENABLE_FTS3, ENABLE_FTS3_PARENTHESIS, ENABLE_FTS5, ENABLE_LOAD_EXTENSION, ENABLE_MEMORY_MANAGEMENT, ENABLE_RTREE, ENABLE_STAT4, HAVE_ISNAN, MALLOC_SOFT_LIMIT=1024, MAX_ATTACHED=10, MAX_COLUMN=2000, MAX_COMPOUND_SELECT=500, MAX_DEFAULT_PAGE_SIZE=8192, MAX_EXPR_DEPTH=1000, MAX_FUNCTION_ARG=1000, MAX_LENGTH=1000000000, MAX_LIKE_PATTERN_LENGTH=50000, MAX_MMAP_SIZE=0x7fff0000, MAX_PAGE_COUNT=0xfffffffe, MAX_PAGE_SIZE=65536, MAX_SQL_LENGTH=1000000000, MAX_TRIGGER_DEPTH=1000, MAX_VARIABLE_NUMBER=32766, MAX_VDBE_OP=250000000, MAX_WORKER_THREADS=8, MUTEX_PTHREADS, SOUNDEX, SYSTEM_MALLOC, TEMP_STORE=1, THREADSAFE=1, USE_URI
Hebrew search: niqqud removed, final letters folded, project scoped, original bytes preserved
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 19.38s
```

Result: pass. The linked SQLite runtime includes FTS5 and the WAL-reset fix. [SQLite release 3.51.3](https://sqlite.org/releaselog/3_51_3.html)

The Hebrew search fixture `שָׁלוֹם, עוֹלָם! build42` has SHA-256 `8e93984d4206b9747fa16d99e13bd5b8b3df642a833a8d3f163e63cbbf4ea3d5`. On arm64 macOS 27.2.1, accented and plain queries, final-letter variants, Hebrew phrases, Latin identifiers, project isolation and original bytes all passed after index rebuild. Visual and input checks apply when a client renders this API's results.

## Changed files

- `crates/knobler-store/Cargo.toml` pins the storage dependencies.
- `crates/knobler-store/src/lib.rs` implements journal append, state, event cursors, audit, replay and search.
- `crates/knobler-store/src/schema.sql` defines the journal, head and rebuildable projections.
- `crates/knobler-store/src/cas.rs` stages, syncs and verifies immutable attachments.
- `crates/knobler-store/src/snapshot.rs` exports and restores verified SQLite online backups with referenced attachments.
- `crates/knobler-store/src/tests.rs` contains the acceptance probes.
- `crates/knobler-store/THIRD_PARTY.md` records direct dependency provenance and notices.
- `evidence/T07/CHECKPOINT.md` and `evidence/T07/REPORT.md` record task status and evidence.

## Requests

- T11 should wire `kn audit verify` to `Store::audit_verify` and exercise the production command. T08 and T09 own the engine and policy call sites.
- The supervisor should regenerate the root lockfile and review transitive notices against that resolution. The requested SQLite amalgamation uses SQLite's public-domain dedication, recorded separately from the MIT Rust wrapper.
- An optional diagnostic returned `operation not permitted: ps`. Verification completed through the existing tool session. A combined report and scratch cleanup command was rejected because it used recursive forced removal. The report was written independently.

## Open risks

- The chain and local head detect edits and truncation against the recorded history. Detecting a fully recomputed history requires an independently trusted checkpoint.
- Interrupted writes can leave unreferenced attachment files. Exports include only objects reachable from the verified journal. Collection of unreferenced files remains future work.

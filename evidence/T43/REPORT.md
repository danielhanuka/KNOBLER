# Report T43

## 1. Task
T43 (storage, phase 3), attempt 5. Branch `task-T43`, base revision `4a81bf5d6c1f6e1fb7ee819bb5b6931475d044fe` (HEAD before attempt 5 edits). Tool: OpenCode, model GPT-6 Luna (`opencode-go/gpt-6-luna`). This attempt closes the cross-project `correct` authorization defect recorded by the prior independent review.

## 2. Environment
Apple M3 Pro, macOS 27.2.1 (BuildVersion 26B131), arm64. `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`. rusqlite =0.39.0 with bundled SQLite (libsqlite3-sys 0.37.0, FTS5 enabled), sha2 =0.10.9, tempfile =3.23.0 (dev) — all already pinned and used by knobler-store; no new third-party crate.

## 3. Acceptance

### Clause: "prior decision retrieved by project" (MEM-01)
Command: `cargo test -p knobler-memory` — test `tests::prior_decision_retrieved_by_project`: writes decisions in projects alpha and beta into a WAL file database, reopens it, asserts `journal_mode=wal`, and checks that `list(reader, Some(Decision))` and `search("מסד הנתונים")` for owner/agent readers of alpha return exactly alpha's decision with original text, source and date; beta's reader gets only beta's decision.
Correction history (MEM-01): `tests::correction_supersedes_without_deleting_history` — v2 supersedes v1, v1 stays in `history` as `superseded`, SQL `DELETE` and `UPDATE text` are refused by triggers, `verify()` = 2 versions.
Result: **pass**

### Clause: "scope never leaks" (MEM-01)
Test `tests::scope_never_leaks`: the 40 judged documents are written into projects alpha, beta and gamma, plus owner-scope, owner-only and quarantined web-derived memories. For 10 readers (owner without project, owner per project, agent per project, agent of an empty project) every judged query plus probes is run under all four retrieval methods (limit 1000), and `list`, `get`, `history` are checked. Every returned memory must be owner scope or the reader's project, active, and (for agents) visibility `agents`. The probe asserts more than 1000 results were checked. Concrete checks: an agent never sees owner-only or quarantined content; beta's reader cannot `get`/`history` alpha's ids; `pending` is owner-only. Filtering is enforced twice: in SQL and by `Reader::sees` on every returned row.
Result: **pass**

### Clause: "a tainted page cannot write a fact into memory; export contains the canonical files" (MEM-03)
Tests `tests::tainted_page_cannot_write_a_fact`, `tests::tainted_correction_waits_for_owner`, `tests::export_contains_canonical_files_and_round_trips`:
- Writes with `Source::Web`, `Source::File`, or any `tainted_inputs` are stored `untrusted`/`quarantined`; they are absent from `list` and from search under all four methods, and never enter `memory_fts` (row count 0).
- An agent claiming `Source::Owner` is `Forbidden`; an agent cannot `review` (`Forbidden`); only the owner accepts or rejects; rejected stays in history, never retrieved; agent writes to the owner scope are quarantined too.
- An untrusted correction leaves the trusted version current until the owner accepts it.
- Export writes exactly `MANIFEST.txt`, `memory.jsonl`, `memory.md`; Markdown contains the original text verbatim (fenced); import into an empty store and re-export are byte-identical for all three files; import rejects a JSONL/manifest digest mismatch, a quarantined web write flipped to active, laundered trust, and text changed without its digest.
Result: **pass**

### Clause: "baseline recorded with a proposed target in REPORT.md for owner confirmation at G3" (MEM-02)
Judged set: `crates/knobler-memory/eval/judged.tsv` — 40 Hebrew/English/mixed documents, 64 queries (59 with judged relevant documents, 5 negative probes), categories niqqud, final letters, prefixes, query-side prefixes, abbreviation (דו"ח/דו״ח), morphology (plural), spelling (ktiv male/haser), mixed script, English, paths/versions/dates.
Command: `cargo run -q -p knobler-memory --example baseline`
Output, verbatim:
```
judged set: 40 documents, 64 queries, K=5

raw-unicode61
  recall@5=0.596 mrr=0.610 precision@5=1.000 positive=59 negative=5 false_positive_queries=0
  by category: niqqud=0.00 niqqud+prefix=0.00 spelling=0.00 final=0.50 prefix=0.05 plain=1.00 query-prefix=0.00 morphology=0.67 abbreviation=0.00 mixed=1.00 english=1.00 path=1.00
  missed: ["שלום", "בראשית", "החלטה", "מחשב", "בעלים", "זכרון", "זיכרון", "עננ", "עצ", "בית", "ספר", "שרת", "היסטוריה", "שמרנו", "תיקונים", "יומן", "ממשק", "הסגר", "עברית", "לממשק", "ובכספת", "והתקציב", "דו״ח"]

normalized
  recall@5=0.672 mrr=0.695 precision@5=1.000 positive=59 negative=5 false_positive_queries=0
  by category: niqqud=1.00 niqqud+prefix=0.12 spelling=0.00 final=1.00 prefix=0.05 plain=1.00 query-prefix=0.00 morphology=0.67 abbreviation=0.00 mixed=1.00 english=1.00 path=1.00
  missed: ["מחשב", "בעלים", "זכרון", "זיכרון", "בית", "ספר", "שרת", "היסטוריה", "שמרנו", "תיקונים", "יומן", "ממשק", "הסגר", "עברית", "לממשק", "ובכספת", "והתקציב", "דו״ח"]

normalized+prefix-index
  recall@5=0.927 mrr=0.932 precision@5=1.000 positive=59 negative=5 false_positive_queries=2
  by category: niqqud=1.00 niqqud+prefix=1.00 spelling=0.00 final=1.00 prefix=1.00 plain=1.00 query-prefix=0.00 morphology=0.67 abbreviation=1.00 mixed=1.00 english=1.00 path=1.00
  missed: ["זיכרון", "לממשק", "ובכספת", "והתקציב"]

normalized+prefix-index+prefix-query (default)
  recall@5=0.977 mrr=0.983 precision@5=0.985 positive=59 negative=5 false_positive_queries=2
  by category: niqqud=1.00 niqqud+prefix=1.00 spelling=0.00 final=1.00 prefix=1.00 plain=1.00 query-prefix=1.00 morphology=0.67 abbreviation=1.00 mixed=1.00 english=1.00 path=1.00
  missed: ["זיכרון"]
```
Baseline (naive SQLite unicode61 over original text): recall@5 0.596, MRR 0.610. Chosen default: normalized + prefix-index + prefix-query, recall@5 0.977, MRR 0.983, precision@5 0.985.

**Proposed MEM-02 target for owner confirmation at G3** (enforced by `tests::judged_set_meets_proposed_target`):
- recall@5 ≥ 0.95 and MRR ≥ 0.95 on the judged set;
- recall 1.00 on the niqqud, final-letter, path and mixed-script categories;
- at most 2 of the 5 negative probes return anything (current: 2 — `לום` and `מרנו`, both prefix-stripping artefacts of שלום/ושמרנו);
- the default method must not lose recall to any alternative.
Known misses, deliberately kept in the set: `זיכרון` vs haser spelling `זכרון` (spelling variants) and plural `שלבים` for `שלב` (morphology). Both need a lemmatizer and are out of T43's scope.

Exact paths and bytes (MEM-02): `tests::hebrew_fixture_queries_retrieve_exact_bytes` checks the T32 fixtures `niqqud`, `cantillation`, `final-letters`, `prefixes` against `fixtures/hebrew/corpus.json` (logical text and `copy_utf8_hex`), runs each fixture's `search_queries`, and asserts the returned text bytes equal the fixture bytes; path query `src/lib.rs` matches `crates/knobler-memory/src/lib.rs:42` as an ordered phrase and returns the stored text, while `lib/src.rs` does not match.
Derived index: `tests::index_is_rebuildable` — delete all FTS rows, `rebuild_index()`, identical results for all 64 queries.
Result: **pass** (target pending owner confirmation at G3)

### Full test run
Command: `cargo test -p knobler-memory`
```
test json::tests::round_trip ... ok
test tests::skeleton_links ... ok
test text::tests::builds_expressions ... ok
test text::tests::normalizes_niqqud_finals_and_abbreviations ... ok
test text::tests::strips_prefixes ... ok
test tests::tainted_correction_waits_for_owner ... ok
test tests::correction_supersedes_without_deleting_history ... ok
test tests::hebrew_fixture_queries_retrieve_exact_bytes ... ok
test tests::tainted_page_cannot_write_a_fact ... ok
test tests::prior_decision_retrieved_by_project ... ok
test tests::export_contains_canonical_files_and_round_trips ... ok
test tests::index_is_rebuildable ... ok
test tests::judged_set_meets_proposed_target ... ok
test tests::scope_never_leaks ... ok
test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.18s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
`sh scripts/ci.sh --fast` → `ci: PASS in 31s (--fast)`. `cargo clippy -q -p knobler-memory --all-targets -- -D warnings` → no output. `python3 scripts/plan.py scope T43` → `4 files changed, 0 out of scope` (before the untracked files were counted).

## 4. Fixture hashes
- `fixtures/hebrew/corpus.json` sha256 d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3
- `crates/knobler-memory/eval/judged.tsv` sha256 09efbb8c798bba43bce214d12f39181964f4bff522eebd94913fa71c67735214

## 5. Files
- `crates/knobler-memory/Cargo.toml` — dependencies: knobler-store (path, for `normalize_search`), rusqlite, sha2; tempfile (dev).
- `crates/knobler-memory/src/lib.rs` — types, `MemoryStore` (write, correct, review, get, history, list, pending, search, rebuild_index, verify).
- `crates/knobler-memory/src/schema.sql` — STRICT append-only `memory` table, immutability triggers, one-active-per-history index, FTS5 `memory_fts` (raw, norm, variants).
- `crates/knobler-memory/src/text.rs` — tokens over normalized Hebrew, prefix variants, FTS5 query builder, `Method`.
- `crates/knobler-memory/src/export.rs` — canonical JSONL, Hebrew Markdown, manifest, verified import.
- `crates/knobler-memory/src/json.rs` — minimal JSON for the JSONL lines.
- `crates/knobler-memory/src/eval.rs`, `eval/judged.tsv`, `examples/baseline.rs` — judged set and metrics.
- `crates/knobler-memory/src/tests.rs` — acceptance tests.
- `Cargo.lock` — regenerated entry for knobler-memory's dependencies (no new packages; regenerate at merge).
- `evidence/T43/CHECKPOINT.md`, `evidence/T43/REPORT.md`.

## 6. Requests
- No `Operation not permitted` events.
- Integration (not in T43 paths): the daemon should expose this crate through the `memory.*` KCP family and emit a journal event (knobler-store) for each memory state change in the same daemon operation. This crate keeps its own SQLite file; it returns the changed `Memory` for the daemon to journal.
- MEMORY: the offline cargo registry has no serde_json; crates that need JSON either write a minimal codec or wait for an owner-approved dependency.

## 7. Open risks and next action (recorded before attempt 5)
- Prefix stripping over-generates (two negative probes match); ranking keeps exact matches first (norm weight 1.0, variants 0.5). Owner to confirm or tighten the target at G3.
- Spelling variants (ktiv male/haser) and plurals are not handled; a lemmatizer would be a separate task.
- Next: independent review.

## 8. Attempt 4 — fixes for REVIEW.md defects
- Defect 1: `check_tainted` rejects empty/blank/multi-line `tainted_inputs` in `write`, `correct` and `check_records` (import).
- Defect 2: `check_records` now rejects `source=owner` with non-owner author, and an active record that is untrusted or agent-authored for Owner scope / OwnerOnly without `reviewed_by=owner`.
- Defect 3: `correct()` returns `NotFound` for an agent targeting an OwnerOnly memory; `history()` returns empty when the reader cannot see the given id.
- Defect 4: `quoted()` strips NUL.
- Regression test: `tests::review_regressions_attempt_3`.
- Verified: `cargo test -p knobler-memory` -> `test result: ok. 15 passed; 0 failed`; `cargo clippy -p knobler-memory --all-targets -- -D warnings` clean; `python3 scripts/plan.py scope T43` -> `15 files changed, 0 out of scope`. `ci.sh --fast`: unverified this attempt.

## 9. Attempt 5 — correction scope authorization and verification
- `MemoryStore::correct` now takes the acting `Reader`; immediately after loading the target it applies `reader.sees(&old)` and returns `Error::NotFound` on hidden targets, before checking active/current status. Hidden IDs therefore do not reveal existence by returning a different error, and cannot be used to replace another project's decision.
- Added `tests::correction_cannot_cross_project_scope`: beta cannot read or correct alpha's active decision; correcting its ID and a nonexistent ID both return `NotFound`; alpha still lists the original decision and `verify()` sees one record.
- Updated correction callers to pass the reader for their project/visibility context. No contract or dependency changes.

### Acceptance rerun

- MEM-01 clauses (prior project decision, correction history, scope): command `cargo test -p knobler-memory`
  ```
  test tests::correction_cannot_cross_project_scope ... ok
  test tests::correction_supersedes_without_deleting_history ... ok
  test tests::prior_decision_retrieved_by_project ... ok
  test tests::scope_never_leaks ... ok
  test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.36s
  ```
  Result: **pass**
- MEM-02 judged Hebrew/English baseline and proposed G3 target: command `cargo run -q -p knobler-memory --example baseline`
  ```
  judged set: 40 documents, 64 queries, K=5
  normalized+prefix-index+prefix-query (default)
    recall@5=0.977 mrr=0.983 precision@5=0.985 positive=59 negative=5 false_positive_queries=2
    by category: niqqud=1.00 niqqud+prefix=1.00 spelling=0.00 final=1.00 prefix=1.00 plain=1.00 query-prefix=1.00 morphology=0.67 abbreviation=1.00 mixed=1.00 english=1.00 path=1.00
    missed: ["זיכרון"]
  ```
  The full verbatim baseline is recorded above. The existing proposed target (recall@5 ≥ 0.95, MRR ≥ 0.95; 1.00 on niqqud, final, path and mixed; ≤2/5 negative probes) remains explicitly proposed for owner confirmation at G3. Fixture hashes were unchanged. Result: **pass**, pending owner confirmation at G3.
- MEM-02 exact paths/bytes and MEM-03 taint quarantine/canonical export: command `cargo test -p knobler-memory`; `tests::hebrew_fixture_queries_retrieve_exact_bytes`, `tests::judged_set_meets_proposed_target`, `tests::tainted_page_cannot_write_a_fact`, `tests::tainted_correction_waits_for_owner`, and `tests::export_contains_canonical_files_and_round_trips` all passed in the full run. Result: **pass**.
  Deciding output:
  ```
  test tests::hebrew_fixture_queries_retrieve_exact_bytes ... ok
  test tests::judged_set_meets_proposed_target ... ok
  test tests::tainted_page_cannot_write_a_fact ... ok
  test tests::tainted_correction_waits_for_owner ... ok
  test tests::export_contains_canonical_files_and_round_trips ... ok
  ```
- Formatting: `cargo fmt -p knobler-memory -- --check` → exit 0, no output.
- Clippy: `cargo clippy -p knobler-memory --all-targets -- -D warnings` → exit 0, `Finished dev profile`; no warnings.
- CI: `sh scripts/ci.sh --fast` → exit 0; `ci: PASS in 28s (--fast)`.
- Scope: `python3 scripts/plan.py scope T43` → `15 files changed, 0 out of scope`.
- Whitespace: `git diff --check` → exit 0, no output.
- Fixture hashes (`shasum -a 256 fixtures/hebrew/corpus.json crates/knobler-memory/eval/judged.tsv`):
  ```
  d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
  09efbb8c798bba43bce214d12f39181964f4bff522eebd94913fa71c67735214  crates/knobler-memory/eval/judged.tsv
  ```
- Files changed in attempt 5: `crates/knobler-memory/src/lib.rs`; `crates/knobler-memory/src/tests.rs`; `evidence/T43/CHECKPOINT.md`; `evidence/T43/REPORT.md`.
- Requests: none. No `Operation not permitted` events.
- Open risks: known search misses/false positives and G3 target confirmation as described above. Next action: independent review.

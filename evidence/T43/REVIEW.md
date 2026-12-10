# Review T43 — Grok 4.7 (implementer: opencode-go/gpt-6-luna, attempt 5)

Reviewed branch `task-T43` at `55ba3544b8fb5aa70b6eceff85445a94c297715c` (implementation `7765146`). Reviewer is Grok, a different family from the implementer. `evidence/T43/CHECKS.txt` reports `CHECKS: PASS` (`ci: PASS in 26s (--fast)`). The clauses below were rerun in this session.

## 1. Rebuilt from the task branch at `55ba3544b8fb5aa70b6eceff85445a94c297715c`

Commands and results:

- `cargo test -p knobler-memory -- --nocapture` → exit 0
- `cargo run -q -p knobler-memory --example baseline` → exit 0
- `cargo clippy -p knobler-memory --all-targets -- -D warnings` → exit 0, no warnings
- `shasum -a 256 fixtures/hebrew/corpus.json crates/knobler-memory/eval/judged.tsv`:
  ```
  d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
  09efbb8c798bba43bce214d12f39181964f4bff522eebd94913fa71c67735214  crates/knobler-memory/eval/judged.tsv
  ```
  Matches `evidence/T43/REPORT.md`.
- `git diff --check` → exit 0, no output

Package test output:

```
running 16 tests
test tests::skeleton_links ... ok
test json::tests::round_trip ... ok
test tests::correction_cannot_cross_project_scope ... ok
test text::tests::builds_expressions ... ok
test text::tests::normalizes_niqqud_finals_and_abbreviations ... ok
test text::tests::strips_prefixes ... ok
test tests::correction_supersedes_without_deleting_history ... ok
test tests::tainted_correction_waits_for_owner ... ok
test tests::hebrew_fixture_queries_retrieve_exact_bytes ... ok
test tests::tainted_page_cannot_write_a_fact ... ok
test tests::review_regressions_attempt_3 ... ok
test tests::prior_decision_retrieved_by_project ... ok
test tests::export_contains_canonical_files_and_round_trips ... ok
test tests::index_is_rebuildable ... ok
test tests::judged_set_meets_proposed_target ... ok
test tests::scope_never_leaks ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.88s
```

The attempt-4 defect is closed in this tree. `MemoryStore::correct` takes the acting `Reader` and returns `NotFound` when `reader.sees` is false, before the active-status check (`crates/knobler-memory/src/lib.rs`). The new test `correction_cannot_cross_project_scope` passed, and the probe below repeated the attack.

## 2. Each `Accept:` clause rerun by me

### Clause: "prior decision retrieved by project" (MEM-01)

Command: `cargo test -p knobler-memory -- --nocapture`

Deciding line: `test tests::prior_decision_retrieved_by_project ... ok`.

The test writes an owner decision in project alpha, reopens the WAL file, and checks that an alpha owner and an alpha agent `list` and `search` return that decision with its original text, source, and date. A beta agent receives only beta's decision. `PRAGMA journal_mode` is `wal`.

Result: **pass**

### Clause: "a correction supersedes without deleting history" (MEM-01)

Same run: `test tests::correction_supersedes_without_deleting_history ... ok`.

The test keeps v1 as `Superseded`, returns v2 from `list` and `search`, refuses `DELETE` and `UPDATE text`, and `verify()` reports 2 versions. The probe corrected an alpha decision and still saw both versions for the alpha agent; a beta search of the new text returned 0 hits.

Result: **pass**

### Clause: "scope never leaks" (MEM-01)

Same run: `test tests::scope_never_leaks ... ok` and `test tests::correction_cannot_cross_project_scope ... ok`.

`scope_never_leaks` runs the judged queries and probes for ten readers under all four retrieval methods, and checks `list`, `get`, and `history`. `pending` for an agent is `Forbidden`. The new test shows a beta agent who cannot `get` alpha's decision also cannot `correct` it, with the same `NotFound` as a missing id, and alpha's decision stays unchanged.

The probe (section 4) extended that to an owner in project beta, an owner with no project, quarantined, superseded, rejected, and owner-only ids, plus Hebrew-distinct project ids and FTS query text. No cross-project row was written or returned.

Result: **pass**

### Clause: "baseline recorded with a proposed target in REPORT.md for owner confirmation at G3" (MEM-02)

Command: `cargo run -q -p knobler-memory --example baseline`

Verbatim output:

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

`evidence/T43/REPORT.md` records the proposed G3 target: recall@5 ≥ 0.95, MRR ≥ 0.95, recall 1.00 on niqqud, final letters, path, and mixed script, and at most 2 of 5 negative probes. `tests::judged_set_meets_proposed_target` passed. The numbers match the report. The known miss is `זיכרון` (spelling). The two negative hits are `לום` and `מרנו` (prefix stripping). Prefix, query-prefix, abbreviation, English, and path categories are 1.00 on the default method.

Result: **pass** (target pending owner confirmation at G3, which is what this clause asks to record)

### Clause: "exact paths and bytes preserved" and the judged Hebrew/English set (MEM-02)

Same run: `test tests::hebrew_fixture_queries_retrieve_exact_bytes ... ok`, `test tests::index_is_rebuildable ... ok`, `test tests::judged_set_meets_proposed_target ... ok`.

The probe parsed all 22 fixtures in `fixtures/hebrew/corpus.json`, checked each `logical` string against `copy_utf8_hex`, stored them, ran each fixture `search_queries`, and round-tripped export/import. `byte_mismatches=0`. Query `שלום` returned the pointed original `שָׁלוֹם`. Query `ענן` returned the final nun. Query `src/שלום/main.ts` returned the original path bytes. `main.ts/שלום/src` matched nothing. Every judged-set hit's stored bytes equalled the judged document. A reader in another project searching `SQLite` got 0 hits.

Result: **pass**

### Clause: "a tainted page cannot write a fact into memory; export contains the canonical files" (MEM-03)

Same run:

```
test tests::tainted_page_cannot_write_a_fact ... ok
test tests::tainted_correction_waits_for_owner ... ok
test tests::export_contains_canonical_files_and_round_trips ... ok
test tests::review_regressions_attempt_3 ... ok
```

The probe wrote the same page as web, file, import, web-by-owner, and agent-with-`tainted_inputs`. Each of those was `Quarantined` / `Untrusted`. Search returned only a separate owner-sourced row that the probe itself wrote as `Source::Owner`. A beta agent search of the page token returned no hits. An agent `pending` call was `Forbidden`. Export names were `MANIFEST.txt`, `memory.jsonl`, `memory.md`. Markdown contained the original page text and `בהסגר`. A JSONL status flip with the old manifest was rejected. A status flip with no manifest and no review stamp returned `Integrity("mem-1: untrusted memory active without owner review")`. The WAL file reopened, `verify` succeeded, and `PRAGMA journal_mode` was `wal`.

Result: **pass**

## 3. Scope

Command: `python3 scripts/plan.py scope T43`

```
15 files changed, 0 out of scope
```

## 4. Adversarial probe

Out-of-tree binary `/tmp/t43probe` (path dependency on `crates/knobler-memory`). Removed after the run. Final line: `PROBE_RESULT pass`.

Deciding lines:

```
=== P5 regression: correct cannot cross scope ===
  OK missing -> NotFound / memory not found (same as missing: true)
  OK hidden active -> NotFound / memory not found (same as missing: true)
  OK hidden owner-only -> NotFound / memory not found (same as missing: true)
  OK hidden quarantined -> NotFound / memory not found (same as missing: true)
  OK hidden superseded -> NotFound / memory not found (same as missing: true)
  OK hidden rejected -> NotFound / memory not found (same as missing: true)
  OK owner of beta -> NotFound / memory not found (same as missing: true)
  OK owner without project -> NotFound / memory not found (same as missing: true)
  OK untrusted correct of hidden id -> NotFound / memory not found (same as missing: true)
  OK no row written on denied corrects (8 still)
  OK alpha decisions unchanged
  OK beta/alpha cross searches hits=0
=== owner-scope correction by the project agent ===
  OK agent correct of owner scope -> Quarantined Owner trust Trusted
  OK agent cannot activate a correction of owner scope
  OK owner-scope correction is not retrieved; original still is
  OK agent history hides the quarantined correction
  OK agent cannot accept the quarantine
=== project id is not normalized and not SQL ===
  OK plain-project reader does not see the niqqud project (שלום vs שָׁלוֹם)
  OK final-letter project ids do not collapse (עץ vs עצ)
  OK project id is a bound value (quote and OR text)
  OK NUL in project id does not collapse onto alpha (alpha=0 exact=1)
=== FTS query injection stays inside the reader scope ===
  13 queries × 4 methods, including OR, NOT, *, NEAR, NUL, and column syntax
  all hits=0 leaked=false, no SQLite errors
=== bytes ===
  OK 22 fixtures, hex matches, queries return exact bytes, round-trip mismatches=0
  OK re-export of memory.jsonl, memory.md, MANIFEST.txt identical
  OK NUL, CR, and U+2028 round-trip and survive reopen
  OK negative probes that matched (2): לום, מרנו
```

Observed, and left as behavior of this API:

- `correct` with `Reader::Agent { project: "beta" }` and `author: Actor::Owner` / `source: Source::Owner` on an owner-scope memory returns `Ok` with `status=Active`. Search from alpha then finds the new text. The same caller can pass `Reader::Owner` and do that directly. `write` likewise stores `Scope::Project("alpha")` when the caller passes that scope, including for `Actor::Agent("beta")`, and the row is active. Honest agent author and source on `correct` of owner scope stay quarantined, and a beta reader cannot correct alpha.
- `pending(Reader::Owner { project: Some("beta") })` returned the quarantined rows from alpha (5 rows, page text present). The package test requires `pending(owner(None))` to see every project's quarantine, and an agent receives `Forbidden`. Search does not return those rows.
- Import with no manifest of one quarantined web line rewritten to `status=active` and `reviewed_by=owner` returned `Ok(6)`. The same flip without `reviewed_by=owner` returned `Integrity("mem-1: untrusted memory active without owner review")`. The manifest is a digest of the file. An honest `review(Accept)` writes that same stamp.

## 5. Defects

None.

VERDICT: PASS

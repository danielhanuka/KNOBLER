# Report T83

## 1. Task, branch, base revision, tool and model
- Task: `T83` (role `learning`, phase 7, attempt 3)
- Branch: `task-T83`
- Base revision (merge-base with `main`): `c6c2a5af0ec2c18f7937d91a2dbe4218fe995f28` (`HEAD` before attempt 3 edits: `0f5422d`)
- Tool and model: Antigravity CLI, Gemini 4 Neon (High) (building on attempts 1–2 by Claude Code / Sonnet)

## 2. Environment
- Hardware / OS: Apple Silicon Mac, `Darwin <host>.local 27.2.0 Darwin Kernel Version 27.2.0: Wed Oct 14 23:47:21 PDT 2026; root:xnu-13432.41.4~25/RELEASE_ARM64_T6030 arm64`
- Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- Build target dir: `CARGO_TARGET_DIR=/tmp/t83-target` (workspace-local `target/` is outside write scope)

## 3. Acceptance

### Clause 1 (ACA-01): "any event yields three explanations citing it"
- Exact command:
  ```bash
  CARGO_TARGET_DIR=/tmp/t83-target cargo test -p knobler-learn
  ```
- Verbatim output (deciding lines):
  ```text
  running 15 tests
  test any_event_yields_three_hebrew_explanations_citing_it ... ok
  test cited_values_are_isolated_and_whole_text_cited_and_no_stale_cache ... ok
  test unmatched_event_yields_three_distinct_hebrew_depths ... ok
  test hebrew_corpus_fixtures_preserve_bytes_isolates_and_roundtrip_store ... ok
  test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  ```
- Notes: Covers all 4 `EventKind` variants (`Command`, `Error`, `Diff`, `Decision`), matched and unmatched events, multi-line text, reused ids without stale caching, FSI/PDI directional isolates (`\u{2068}...\u{2069}`), raw logical byte preservation in `Lesson::event_text`, and all 22 fixtures in `fixtures/hebrew/corpus.json`.
- Result: **pass**

### Clause 2 (ACA-02): "exercise completes without touching real projects"
- Exact command:
  ```bash
  CARGO_TARGET_DIR=/tmp/t83-target cargo test -p knobler-learn
  ```
- Verbatim output (deciding lines):
  ```text
  test exercise_runs_in_disposable_project_and_progress_persists ... ok
  test sandbox_cannot_escape_or_sit_in_a_repo ... ok
  test sandbox_refuses_to_replace_a_non_sandbox_directory ... ok
  test run_exercise_cleans_up_sandbox_on_error ... ok
  test builtin_exercises_cover_all_concepts_and_leave_no_sandbox_behind ... ok
  test exercise_errors_follow_hebrew_ux_rules ... ok
  test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  ```
- Notes: Verifies all 7 starter exercises run in disposable projects and persist progress via `save`/`load`; refuses `..`, absolute paths, symlinks, empty paths, marker tampering, non-sandbox pre-existing directories, and in-repo roots (including nonexistent paths and symlinked repo paths, verified never created on disk); cleans up via `Drop` even on error; error messages follow `docs/HEBREW_UX.md` rules 3 and 10.
- Result: **pass**

### Clause 3 (ACA-03): "toggle hides all teaching" & mastered concepts stop being explained by default
- Exact command:
  ```bash
  CARGO_TARGET_DIR=/tmp/t83-target cargo test -p knobler-learn
  ```
- Verbatim output (deciding lines):
  ```text
  test toggle_hides_all_teaching_but_keeps_data ... ok
  test mastered_concepts_stop_being_explained_unless_asked ... ok
  test spaced_review_offers_weak_concepts_when_due ... ok
  test mastered_concepts_excluded_from_spaced_review_until_weakened ... ok
  test store_rejects_corrupt_data_preserves_cr_and_respects_toggle ... ok
  test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  ```
- Notes: Learning-mode switch disables `explain`, `cached_lesson`, `review_due`, and `run_exercise` while preserving local state for `export`/`save`/`load`. Mastered concepts stop being explained unless explicitly requested (`force = true`) and are excluded from `review_due` until weakened by asking or failing an exercise. (Client UI hiding is owned by T84.)
- Result: **pass**

### Additional checks (lint, format, workspace tests, validate, scope)
- Exact commands:
  ```bash
  CARGO_TARGET_DIR=/tmp/t83-target cargo clippy -p knobler-learn --all-targets -- -D warnings
  cargo fmt --check -p knobler-learn
  CARGO_TARGET_DIR=/tmp/t83-target cargo test --workspace --quiet
  python3 scripts/plan.py validate
  python3 scripts/plan.py scope T83
  ```
- Verbatim output:
  ```text
  Checking knobler-learn v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T83/crates/knobler-learn)
  Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.48s
  ...
  96 tasks (16 done), 103 requirements, 17 agents, 0 errors
  12 files changed, 0 out of scope
  ```
- `sh scripts/ci.sh --fast`: **unverified** directly in attempt 3 (supervisor reruns it on submission; Rust workspace tests + `plan.py validate` passed above).
- Device Hebrew visual/VoiceOver/Dynamic Type/clipboard UI audit (`hebrew-check` items requiring Mac/iPhone/web UI): **unverified** (engine crate has no UI surface; owned by T84). Programmatic Hebrew corpus check on all 22 fixtures in `fixtures/hebrew/corpus.json` (logical bytes, RTL base start, balanced FSI/PDI isolates, persistence round-trip): **pass**.

## 4. Fixture hashes (sha256)
- `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json`

## 5. Files added or changed
- `crates/knobler-learn/src/lib.rs`
- `crates/knobler-learn/src/academy/mod.rs`
- `crates/knobler-learn/src/academy/graph.rs`
- `crates/knobler-learn/src/academy/lesson.rs`
- `crates/knobler-learn/src/academy/mastery.rs`
- `crates/knobler-learn/src/academy/exercise.rs`
- `crates/knobler-learn/src/academy/store.rs`
- `crates/knobler-learn/tests/academy.rs`
- `evidence/T83/CHECKPOINT.md`
- `evidence/T83/REPORT.md`

## 6. Requests
- None. (All attempt-2 review static observations S1–S4 are resolved inside T83's write paths; `crates/knobler-learn/src/main.rs` and `academy/` content assets were not needed for the library engine.)

## 7. Open risks and the next action
- Lessons are deterministic and template-driven over the 7-concept seed graph; model-generated explanations through the daemon policy/provenance path and UI surfaces (visual/accessibility Hebrew audit) belong to downstream Academy integration tasks (T84–T86).
- Next action: supervisor runs deterministic checks and dispatches independent review of `task-T83`.

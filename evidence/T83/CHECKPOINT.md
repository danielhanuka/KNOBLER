# Checkpoint T83 — 2026-12-06 03:58 — Antigravity CLI (Gemini 4 Neon High) — Attempt 3

## Done
- **S1 (`crates/knobler-learn/src/academy/exercise.rs`)**: Resolved the deepest existing canonical ancestor before creating any directories in `Sandbox::create`, so passing a nonexistent path (or symlink path) inside a Git repository is refused without ever creating directories inside the repo; rejected empty root, `..` traversal through nonexistent components, broken symlinks, empty relative paths, and `.knobler-academy-sandbox` marker access.
- **S2 (`crates/knobler-learn/src/academy/exercise.rs`, `mod.rs`)**: Added `Drop` cleanup on `Sandbox` (guarded by `symlink_metadata` check on both the directory and marker file) so failed `Academy::run_exercise` calls never leave disposable directories on disk.
- **S3 (`crates/knobler-learn/src/academy/mod.rs`, `graph.rs`)**: Fixed inaccurate doc comments on `Academy::run_exercise` and `ConceptGraph::detect`.
- **S4 (`crates/knobler-learn/src/academy/exercise.rs`)**: Updated `ExerciseError::Display` to follow `docs/HEBREW_UX.md` rules 3 & 10 (Hebrew what happened / what was preserved / what to do next, with `\u{2068}...\u{2069}` directional isolates around inserted values) and implemented `std::error::Error`.
- **Lessons, concepts, mastery, store (`lesson.rs`, `graph.rs`, `mastery.rs`, `store.rs`, `mod.rs`)**:
  - Added `Lesson::event_text` preserving exact unmodified logical event bytes without directional isolates (`docs/HEBREW_UX.md` rule 5), persisted in `store.rs`.
  - Added depth-specific Hebrew fallback bodies for events without matched keywords so all three depths are genuinely distinct.
  - Isolated English terms in `graph.rs` and `exercise::builtin()`, ensured Hebrew-first paragraph start for RTL base direction, and added starter exercises covering all 7 builtin concepts.
  - Excluded mastered concepts from `Mastery::due` spaced review until weakened, used `saturating_add` on review timestamps, escaped/unescaped `\r` in `store.rs`, validated `enabled` and `box_idx` on deserialize, and added toggle-respecting `Academy::cached_lesson`.
- **Tests (`crates/knobler-learn/tests/academy.rs`)**: Expanded from 8 to 15 integration tests (16 total with lib unit test), including regressions for S1–S4 and a test exercising all 22 fixtures in `fixtures/hebrew/corpus.json` for logical byte preservation, RTL starts, balanced directional isolates, and persistence round-trip.
- **Verification**: `cargo test -p knobler-learn` (16 passed), `cargo clippy -p knobler-learn --all-targets -- -D warnings` (clean), `cargo fmt --check -p knobler-learn` (clean), `cargo test --workspace --quiet` (pass), `python3 scripts/plan.py validate` (0 errors), `python3 scripts/plan.py scope T83` (12 files changed, 0 out of scope).
- Wrote final `evidence/T83/REPORT.md`.

## Next
- Supervisor runs deterministic checks and dispatches independent review on `task-T83`.

## Decisions
- Preserved `Lesson`'s rendered Hebrew strings (`beginner`, `practical`, `advanced`) with FSI/PDI isolates (`\u{2068}...\u{2069}`) while adding `Lesson::event_text` for exact raw logical bytes so downstream UI (T84) satisfies both `HEB-02` rendering isolation and clipboard byte round-trip without duplicating parsing.
- Excluded mastered concepts (`score >= MASTERED_SCORE`) from `Mastery::due()` per `docs/LEARNING_SYSTEM.md` ("Mastered concepts stop being explained by default; weak ones are offered for spaced review").

## Open questions / blockers
- none

## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t83-target cargo test -p knobler-learn` -> 1 unit test + 15 integration tests pass.
- `CARGO_TARGET_DIR=/tmp/t83-target cargo clippy -p knobler-learn --all-targets -- -D warnings` -> clean.
- `cargo fmt --check -p knobler-learn` -> clean.
- `python3 scripts/plan.py scope T83` -> `12 files changed, 0 out of scope`.
review attempt 5: all clauses verified, PASS

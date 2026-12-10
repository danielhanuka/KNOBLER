# Review T83 — Claude Code, Sonnet 5.5 (implementer: agy:default, attempt 5)

## 1. Rebuild
- `CARGO_TARGET_DIR=/tmp/t83r-target cargo test -p knobler-learn` → `tests/academy.rs`: 15 passed; 0 failed; unit: 1 passed; doc-tests 0.
- `cargo clippy -p knobler-learn --all-targets -- -D warnings` → clean. `cargo fmt -p knobler-learn --check` → ok.
- Supervisor CHECKS.txt: `ci.sh --fast` exit 0.

## 2. Accept clauses
- Any event yields three explanations citing it (ACA-01): `any_event_yields_three_hebrew_explanations_citing_it`, `cited_values_are_isolated_and_whole_text_cited_and_no_stale_cache`, `unmatched_event_yields_three_distinct_hebrew_depths`, `hebrew_corpus_fixtures_...` all ok. **pass**
- Exercise completes without touching real projects (ACA-02): `exercise_runs_in_disposable_project_and_progress_persists`, `sandbox_cannot_escape_or_sit_in_a_repo`, `sandbox_refuses_to_replace_a_non_sandbox_directory`, `run_exercise_cleans_up_sandbox_on_error`, `builtin_exercises_cover_all_concepts_and_leave_no_sandbox_behind` ok. **pass**
- Toggle hides all teaching; mastered concepts stop being explained (ACA-03): `toggle_hides_all_teaching_but_keeps_data`, `mastered_concepts_stop_being_explained_unless_asked`, `mastered_concepts_excluded_from_spaced_review_until_weakened`, `store_rejects_corrupt_data_..._respects_toggle` ok. **pass**

## 3. Scope
- `python3 scripts/plan.py scope T83` → `12 files changed, 0 out of scope`.

## 4. Adversarial probe (scratch crate in /tmp/t83probe, outside repo)
- `Sandbox::create` with nonexistent paths inside this git worktree (`<wt>/zz-probe/deep`, `<wt>/crates/../zz2`, `<wt>/crates/nope/../x`) → all `Err(Escape)`; `zz-probe` was NOT created on disk (earlier-attempt defect S1 fixed). `git status` clean afterward.
- Root `/tmp/t83probe-ok` (outside any repo) → Ok, sandbox removed on drop.
- Default TMPDIR lies inside the KNOBLER repo and is correctly refused.

## 5. Defects
None blocking. Earlier static concerns S1 (dir created before repo check) and S2 (no cleanup on error) are resolved and verified.

VERDICT: PASS

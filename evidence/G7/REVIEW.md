# Review G7 — Antigravity / Gemini 4 Neon (implementer: claude:sonnet, attempt 4)

## 1. Rebuilt from the task branch at `3b4bce19faf472cca735a73962b77e47d39ef8be`

- Base revision (`main`): `2c02b72df68b877a86ca54e5840b6582696beca5`
- Implementer attempt-4 commit: `06bcb2285d88b9f42792ed752bc4063d8b448133`
- Supervisor checks commit (`HEAD`): `3b4bce19faf472cca735a73962b77e47d39ef8be` (`evidence/G7/CHECKS.txt` ends with `CHECKS: PASS`, `ci: PASS in 97s (--fast)`; skips `apps/mac` inside nested Seatbelt sandbox)

Environment (observed):
- OS / Arch: `macOS 27.2.1 (26B131)`, `arm64`
- Rust / Cargo: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- Node.js: `v24.23.0`
- Swift: `swift-driver version: 1.168.6 Apple Swift version 6.4.2 (swiftlang-6.4.2.1.9 clang-2100.4.1.1)` (`Target: arm64-apple-macosx27.2.0`)
- Python: `Python 3.12.16`

Fixture `shasum -a 256` digests:
```text
cc8305e44deee8cb4272ffe9eadb13fa86d08604eb6580cd2cc9b3fde495b870  evals/golden.json
f80ae2d7c740a5f22b5f2895779fb67354645bc08bfbdb1311666b789102a479  evals/holdout.json
d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
```

Rebuilds & deterministic suites rerun:

1. **Full Rust `knobler-learn` suite:**
   Command:
   ```bash
   CARGO_TARGET_DIR="${TMPDIR%/}/g7-rev4-agy-cargo" cargo test -p knobler-learn
   ```
   Verbatim summary lines (exit 0):
   ```text
   test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s   (unittests src/lib.rs)
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s    (unittests src/main.rs)
   test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out                    (tests/academy.rs)
   test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s    (tests/compounding.rs)
   test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.51s   (tests/evals.rs)
   test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s    (tests/intel.rs)
   test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s   (tests/router.rs)
   test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.56s   (tests/routines.rs)
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s    (Doc-tests knobler_learn)
   ```

2. **Plan validation, scope, Web Surface Kit, Academy 22×3 snapshots, and offline bundle build:**
   Command:
   ```bash
   python3 scripts/plan.py validate && python3 scripts/plan.py scope G7 && npm --prefix web/surface test && node web/surface/academy/test/academy.mjs && node web/surface/build.mjs --emit
   ```
   Verbatim output (exit 0):
   ```text
   100 tasks (76 done), 103 requirements, 17 agents, 0 errors
   4 files changed, 0 out of scope

   > @knobler/surface@0.0.0 test
   > node test/run.mjs && node test/workspace.mjs && node academy/test/academy.mjs

   headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; Academy 3-depth bundle ok; copy bytes match; bundle /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/G7/knobler-surface
   step.review_decide: schema+dispatch pass
   step.review_decide: schema+dispatch pass
   step.review_comment: schema+dispatch pass
   step.review_decide: schema+dispatch pass
   step.review_decide: schema+dispatch pass
   step.gate_output: schema+dispatch pass
   KCP mock: 6 emitted commands accepted
   T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass
   academy: 22 fixtures x 3 depths ok
   academy: 22 fixtures x 3 depths ok
   Built offline bundle in /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/G7/knobler-surface (web/surface/dist is not writable)
   ```

3. **Mac `KnoblerKit`, `KnoblerMac` (`-enable-testing`), `KnoblerApp` typecheck, and `academy_runner` build:**
   Commands:
   ```bash
   OUT="${TMPDIR%/}/g7-rev4-agy-swift"
   rm -rf "$OUT" && mkdir -p "$OUT/cache"
   SDK="$(xcrun --sdk macosx --show-sdk-path)"
   swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
     -parse-as-library -emit-module -emit-library -static -module-name KnoblerKit \
     -o "$OUT/libKnoblerKit.a" -emit-module-path "$OUT/KnoblerKit.swiftmodule" \
     $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift' | sort)
   echo "KnoblerKit exit=$?"
   swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
     -enable-testing -parse-as-library -emit-module -emit-library -static -module-name KnoblerMac \
     -I "$OUT" -L "$OUT" -lKnoblerKit \
     -o "$OUT/libKnoblerMac.a" -emit-module-path "$OUT/KnoblerMac.swiftmodule" \
     $(find apps/mac/Features -name '*.swift' | sort)
   echo "KnoblerMac exit=$?"
   swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
     -parse-as-library -module-name Knobler -typecheck -I "$OUT" \
     $(find apps/mac/App -name '*.swift' | sort)
   echo "KnoblerApp typecheck exit=$?"
   ```
   Output:
   ```text
   KnoblerKit exit=0
   KnoblerMac exit=0
   KnoblerApp typecheck exit=0
   Runner build exit=0
   ```

4. **Prerequisite task review verdicts (`for t in T80 T81 T82 T83 T84 T85 T87; do printf "%s: " "$t"; tail -n 1 "evidence/$t/REVIEW.md"; done`):**
   ```text
   T80: VERDICT: PASS
   T81: VERDICT: PASS
   T82: VERDICT: PASS
   T83: VERDICT: PASS
   T84: VERDICT: PASS
   T85: VERDICT: PASS
   T87: VERDICT: PASS
   ```

## 2. Each `Accept:` clause rerun by me

1. **Hebrew exercise, persisted progress, three depths, and skill change with baseline and rollback (Rust — `knobler-learn --test academy --test evals -- --nocapture`)**
   Command:
   ```bash
   CARGO_TARGET_DIR="${TMPDIR%/}/g7-rev4-agy-cargo" cargo test -p knobler-learn --test academy --test evals -- --nocapture
   ```
   Verbatim output:
   ```text
       Finished `test` profile [unoptimized + debuginfo] target(s) in 0.04s
        Running tests/academy.rs (/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/G7/g7-rev4-agy-cargo/debug/build/knobler-learn/332a7dd46414a479/out/academy-332a7dd46414a479)

   running 15 tests
   test exercise_errors_follow_hebrew_ux_rules ... ok
   test spaced_review_offers_weak_concepts_when_due ... ok
   test cited_values_are_isolated_and_whole_text_cited_and_no_stale_cache ... ok
   test any_event_yields_three_hebrew_explanations_citing_it ... ok
   test mastered_concepts_stop_being_explained_unless_asked ... ok
   test mastered_concepts_excluded_from_spaced_review_until_weakened ... ok
   test store_rejects_corrupt_data_preserves_cr_and_respects_toggle ... ok
   test unmatched_event_yields_three_distinct_hebrew_depths ... ok
   test run_exercise_cleans_up_sandbox_on_error ... ok
   test toggle_hides_all_teaching_but_keeps_data ... ok
   test sandbox_refuses_to_replace_a_non_sandbox_directory ... ok
   test sandbox_cannot_escape_or_sit_in_a_repo ... ok
   test exercise_runs_in_disposable_project_and_progress_persists ... ok
   test hebrew_corpus_fixtures_preserve_bytes_isolates_and_roundtrip_store ... ok
   test builtin_exercises_cover_all_concepts_and_leave_no_sandbox_behind ... ok

   test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

        Running tests/evals.rs (/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/G7/g7-rev4-agy-cargo/debug/build/knobler-learn/8dbc577f882f97d1/out/evals-8dbc577f882f97d1)

   running 11 tests
   test corpus_exposes_only_golden_prompts_and_rejects_split_leaks ... ok
   test proposal_requires_changed_artifact_and_proposal_specific_isolation ... ok
   test metered_unknown_and_nonzero_cost_adapters_are_rejected_before_any_call ... ok
   test rollback_drill_is_mandatory_and_never_reuses_a_nonempty_store ... ok
   test review_must_be_independent_and_comparison_cannot_be_replayed ... ok
   test sensitive_proposal_requires_explicit_owner_approval_not_canary_results ... ok
   ACCEPT promoted=v2-candidate holdout=2/3 -> 3/3; golden=2/2 -> 2/2
   test holdout_tie_cannot_activate_even_with_passing_review_and_canary_history ... ok
   test holdout_win_cannot_hide_a_golden_regression ... ok
   ACCEPT rollback restored=v1-baseline artifact_sha256=sha256:ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b previous_bytes_identical=true
   test acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact ... ok
   test active_can_retire_after_fresh_review_and_rollback_still_restores_baseline ... ok
   test canary_is_bounded_and_shadow_never_changes_routing ... ok

   test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.49s
   ```
   Result: `pass`

2. **Three depths & Hebrew corpus snapshots (Web Surface Kit — `npm --prefix web/surface test` and `node web/surface/academy/test/academy.mjs`)**
   Commands & verbatim output (from Section 1, step 2):
   - `headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; Academy 3-depth bundle ok; copy bytes match; bundle /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/G7/knobler-surface`
   - `academy: 22 fixtures x 3 depths ok`
   Result: `pass`

3. **Hebrew exercise, persisted progress, three depths & WebKit surface (Mac — `AcademyAcceptance.run()` and `await AcademyAcceptance.runSurface()`)**
   Command:
   ```bash
   cat > "$OUT/main.swift" <<'EOF'
   import Foundation
   import KnoblerMac

   @main
   struct Runner {
       static func main() async {
           let r1 = AcademyAcceptance.run()
           print("=== AcademyAcceptance.run() ===")
           print(r1.text)
           print("RESULT \(r1.passed ? "pass" : "fail") failed=\(r1.failedClauses)")
           let r2 = await AcademyAcceptance.runSurface()
           print("=== AcademyAcceptance.runSurface() ===")
           print(r2.text)
           print("RESULT \(r2.passed ? "pass" : "fail") failed=\(r2.failedClauses)")
           exit((r1.passed && r2.passed) ? 0 : 1)
       }
   }
   EOF
   swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
     -parse-as-library -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit \
     -framework AppKit -framework WebKit \
     -o "$OUT/academy_runner" "$OUT/main.swift"
   "$OUT/academy_runner"
   ```
   Verbatim output:
   ```text
   === AcademyAcceptance.run() ===
   T85 academy acceptance (ACA-01, ACA-03)
   CLAUSE PASS: every command, error, decision and diff offers three depths citing the actual event
   evt-cmd: concepts=["git"]
   evt-err: concepts=["build"]
   evt-dec: concepts=["security"]
   evt-diff: concepts=["git", "review"]
   CLAUSE PASS: Hebrew sandbox exercise completes and is removed afterwards
   wrong=false right=true status=נכון. ההתקדמות נשמרה. sandboxLeftovers=0
   CLAUSE PASS: progress persists across a new store instance
   completed=["git-readme"] git=AcademyConceptState(score: 2, boxIndex: 1, nextReview: 1172800) explained=4
   CLAUSE PASS: mastered concepts stop being explained by default; owner can still ask
   auto=nil forced=lesson git=AcademyConceptState(score: 7, boxIndex: 0, nextReview: 1086400)
   CLAUSE PASS: learning mode off hides all teaching, keeps data, and persists the switch
   off: lesson=nil explain=nil offer=false review=[] exercise=learningOff; data kept; switch persisted
   CLAUSE PASS: spaced review offers weak concepts only when due
   due after 1 day: ["git"]
   CLAUSE PASS: Hebrew chrome has no bidi controls and the module installs into the registry
   availability Optional(KnoblerMac.FeatureAvailability.planned(taskID: "T84")) -> Optional(KnoblerMac.FeatureAvailability.active); view constructed
   CLAUSE PASS: sandbox refuses repositories, bad ids and bad file names; errors are reported truthfully
   repo/sub/bad id/bad names refused; messages distinct and not learningOff
   CLAUSE PASS: corrupt progress is backed up, never silently overwritten; duplicate events collapse
   backup=corrupt.corrupt-7-DFCEF3D5-ABDD-45D6-8FE0-DBFBFC2BB802.json kept bytes; events=1
   CLAUSE PASS: native fallback text carries no bidi controls even for hostile events
   stripped; direction by first strong
   RESULT pass
   RESULT pass failed=[]
   === AcademyAcceptance.runSurface() ===
   T85 academy surface acceptance (ACA-01, WebKit)
   WebKit: 3 tabs, depth switch ok, DOM free of bidi controls, event cited (/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/G7/knobler-surface/index.html)
   RESULT pass
   RESULT pass failed=[]
   Runner exit=0
   ```
   Result: `pass`

4. **`Accept: demonstration evidence` audit of `evidence/G7/REPORT.md` (`06bcb22`)**
   - `evidence/G7/REPORT.md` is now a self-contained 7-section report covering task/branch/base/HEAD/tool/model, toolchain versions, all four Phase 7 exit clauses across Rust, Web, and Mac + WebKit (including exact verbatim `ACCEPT promoted=v2-candidate holdout=2/3 -> 3/3; golden=2/2 -> 2/2` and `ACCEPT rollback restored=v1-baseline artifact_sha256=sha256:ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b previous_bytes_identical=true`), full 64-hex `shasum -a 256` digests for `evals/golden.json`, `evals/holdout.json`, and `fixtures/hebrew/corpus.json` (all verified matching our independent rerun), files list, requests, and open risks / `unverified` list.
   - Result: `pass`

## 3. Scope

Command:
```bash
python3 scripts/plan.py scope G7
```
Verbatim output:
```text
4 files changed, 0 out of scope
```

## 4. Adversarial probe

1. **Web Academy snapshot tamper in `$TMPDIR`:**
   Copied `web/` and `fixtures/` into a temp directory, mutated `snap["plain"].beginner = "TAMPERED"` in `web/surface/academy/test/academy.snap.json`, and ran `node "$OUT/web/surface/academy/test/academy.mjs"`:
   ```text
   AssertionError [ERR_ASSERTION]: snapshot drift (UPDATE=1 to accept)
   ADV_SNAP_EXIT=1
   ```
2. **Hostile bidi + XSS + unknown depth probe on `mountLesson`:**
   Fed `\u202E`, `\u202C`, `\u202D`, `\u2066`, `\u2069`, `\u200F` and `<script>`, `<img onerror>`, `<svg onload>` into `event_id`, `event_text`, and all 3 depths, then called `view.show("expert")`:
   ```text
   ADV_HOSTILE_ACADEMY: pass (bidi stripped, zero injected DOM nodes across 3 depths, unknown depth threw RangeError)
   ```
3. **Golden vs holdout split-leak check (`evals/golden.json` vs `evals/holdout.json`):**
   ```text
   golden keys: ['schema', 'tasks'] holdout keys: ['schema', 'tasks']
   ADV_EVAL_SPLIT: golden=2 holdout=3 id_overlap=0 item_overlap=0
   ```
4. **Rust adversarial `evals` & `academy` protections** (verified verbatim in Section 2):
   `holdout_tie_cannot_activate_even_with_passing_review_and_canary_history`, `holdout_win_cannot_hide_a_golden_regression`, `sensitive_proposal_requires_explicit_owner_approval_not_canary_results`, `review_must_be_independent_and_comparison_cannot_be_replayed`, `metered_unknown_and_nonzero_cost_adapters_are_rejected_before_any_call`, `rollback_drill_is_mandatory_and_never_reuses_a_nonempty_store`, `sandbox_cannot_escape_or_sit_in_a_repo`, and `store_rejects_corrupt_data_preserves_cr_and_respects_toggle` all pass.

## 5. Defects

**No blocking product or evidence defects.**

Minor, non-blocking observations:
1. `[Minor / Non-blocking]` In `06bcb22`, implementer (`claude:sonnet`) mislabeled `evidence/G7/REPORT.md:1,3` as `(reviewer role)` and overwrote `evidence/G7/REVIEW.md` because `plan.py brief G7` emits the `reviewer` role focus text for gate tasks. This independent review (Antigravity / Gemini 4 Neon, different model family) replaces `evidence/G7/REVIEW.md` and `evidence/G7/CHECKPOINT.md` after an independent rebuild and rerun.
2. `[Minor / Non-blocking]` `evidence/G7/REPORT.md:8,17` condenses Rust per-binary pass counts and the Mac `swiftc` + 10 `CLAUSE PASS` lines (and writes `macOS 27.2` for `27.2.1`); all underlying counts, `ACCEPT` lines, WebKit output, and full 64-hex fixture hashes match our independent verbatim rerun (recorded in full above).

## Open at requirement level (does not change the verdict)

- `REL-03` spans 10 tasks (`T01, T05, T23, G3, G4, G5, G6, G7, T93, G8`); `docs/TRACEABILITY.md` is regenerated by the supervisor on merge.
- `T86` (iPhone Academy, `ACA-01`) is not a G7 prerequisite.
- Outside-sandbox `swift test --package-path apps/mac`, `xcodegen`/`xcodebuild`, interactive macOS Hebrew UX pass, plus wiring `AcademyFeatureModule` into `FeatureModuleRegistry.defaultRegistry()` and `knobler-learn` into `knoblerd` were outside T81/T83/T85 paths and remain open at product integration level.

VERDICT: PASS
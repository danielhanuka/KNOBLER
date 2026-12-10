# Report T82

1. **Task, branch, base, tool and model**
   - Task T82, branch `task-T82`; task base revision `0617ef53c81aecc9790a57343379fcf9a79e76c7`.
   - Attempt 2 resumed at revision `5bf2c1ec3c47b538dcdefd1dd7759d26a96b984d` after `REVIEW.md` reported silent duplicate-record overwrites.
   - OpenCode / Kimi K3.1 Pro (`opencode-go/kimi-k3.1-pro`). Attempt 1 implementation was Claude Code / Sonnet 5.5; its finished router work was retained.

2. **Environment**
   - macOS, `Darwin 27.2.0 arm64`.
   - `rustc 1.100.1 (20ddd0171 2026-11-25)`; `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
   - Build artifacts used the approved external directory `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T82/opencode/target`.
   - Verification date: 2026-12-09 (IST).

3. **Acceptance**

   **Clause:** “A/B on recorded sim outcomes shows improvement or the router stays on the baseline; the live A/B is accepted in T92.”

   **Exact command:**
   ```sh
   CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T82/opencode/target cargo test -p knobler-learn --test router -- --nocapture
   ```

   **Output (verbatim deciding lines):**
   ```text
   train=400 test=200 baseline=122/200 (0.6100) learned=169/200 (0.8450) decision=adopt
   train=400 test=200 baseline=185/200 (0.9250) learned=185/200 (0.9250) decision=stay-on-baseline
   test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   ```

   **Result: pass.** On deterministic recorded sim outcomes, the learned router improves verified completion by 23.5 percentage points when a better provider exists and stays on the fixed-rule baseline when the baseline is best. Identical providers and insufficient samples also stay on baseline. Live A/B is **unverified here by design** and remains T92's acceptance.

   **Clause (LRN-03):** “Router learns from verified outcomes per provider and task family; exploration never spends money. Accept: Router beats the fixed-rule baseline on the internal benchmark or stays on the baseline.”

   **Exact command:** the same router command above; the benchmark and routing guarantees are tested together in `crates/knobler-learn/tests/router.rs`.

   **Output (verbatim test names, all followed by `ok`):**
   ```text
   test router_adopted_when_it_beats_baseline_on_recorded_outcomes ... ok
   test router_stays_on_baseline_when_baseline_is_best ... ok
   test exploration_only_among_zero_cost_adapters ... ok
   test metered_candidates_are_never_chosen ... ok
   test unadopted_router_returns_baseline ... ok
   test adopted_router_picks_better_provider ... ok
   test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   ```

   **Result: pass.** Outcomes are tallied by `(provider, family)` and learned choices require the sample minimum plus benchmark adoption. Metered candidates return no choice (or `NoEligible` when they are the only candidates), and exploration draws only from zero-cost eligible adapters. Owner pinning, long-step quota avoidance, and fixed-rule fallback remain covered.

   **Review defect resolution — duplicate and inconsistent records:**

   **Exact command:**
   ```sh
   CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T82/opencode/target cargo run -p knobler-learn --quiet -- router-ab evidence/T82/adversarial-duplicates.tsv evidence/T82/adversarial-baseline.tsv sim-a; rc=$?; printf 'exit=%s\n' "$rc"; test "$rc" -eq 1
   ```

   **Output (verbatim):**
   ```text
   line 3: duplicate outcome for task t1 provider sim-a
   exit=1
   ```

   **Exact command:**
   ```sh
   CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T82/opencode/target cargo run -p knobler-learn --quiet -- router-ab evidence/T82/adversarial-families.tsv evidence/T82/adversarial-baseline.tsv sim-a; rc=$?; printf 'exit=%s\n' "$rc"; test "$rc" -eq 1
   ```

   **Output (verbatim):**
   ```text
   line 3: inconsistent family for task t1
   exit=1
   ```

   **Result: pass.** The parser now rejects every repeated `(task_id, provider)` row instead of silently replacing the previous outcome, and rejects conflicting family rows for one task. Unit regressions assert the same errors for inline records.

   **Full crate verification:**

   **Exact command:**
   ```sh
   CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T82/opencode/target cargo test -p knobler-learn
   ```

   **Final rerun output (verbatim suite summaries):**
   ```text
   test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
   test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.39s
   test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.89s
   test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.70s
   test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.56s
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   ```

   **Result: pass on final default rerun (92 tests).** An earlier attempt-2 full-crate run had one failure in the pre-existing, unrelated `pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew` Intel test (`changes: []`, one `status` fault). Its exact isolated rerun passed, and the subsequent unmodified full-crate command above passed every suite. No Intel code was changed.

   **Formatting and scope:**
   ```sh
   rustfmt --edition 2024 --check crates/knobler-learn/src/router/bench.rs crates/knobler-learn/tests/router.rs
   ```
   produced no output and exited 0.
   ```sh
   python3 scripts/plan.py scope T82 && git diff --check
   ```
   produced:
   ```text
   11 files changed, 0 out of scope
   ```

4. **Fixture hashes (sha256)**
   - Deterministic A/B records are generated in `crates/knobler-learn/tests/router.rs` (xorshift; no external recorded-data fixture): `7adf0c333b963060590a73530b5eb520b53c6f398ed521a43146bb3042b5b9de`.
   - `evidence/T82/adversarial-duplicates.tsv`: `160d2f05ea01da689b00948dc618798b343f9223d3d33f1d8895761163ec6ffd`.
   - `evidence/T82/adversarial-baseline.tsv`: `9311783c30c45f90f419ed36b88876f7bdc89aff8a41a9c8f174eeaee2212c97`.
   - `evidence/T82/adversarial-families.tsv`: `e360c8e3f5e4fafc77cc78417341f4addf03eb42cf0534b230260509ed4b6d29`.

5. **Files added or changed**
   - `crates/knobler-learn/src/router/mod.rs`: per-provider/family outcome learning, zero-cost eligibility, exploration, baseline fallback, pinning and quota-aware choice (attempt 1, retained).
   - `crates/knobler-learn/src/router/bench.rs`: held-out recorded-outcome A/B evaluation and strict TSV parsing; attempt 2 adds duplicate-provider and inconsistent-family rejection.
   - `crates/knobler-learn/src/lib.rs`: exports the router module (attempt 1, retained).
   - `crates/knobler-learn/src/main.rs`: offline `router-ab` command (attempt 1, retained); its existing error path now returns exit 1 for ambiguous records.
   - `crates/knobler-learn/tests/router.rs`: deterministic A/B, eligibility/fallback tests, and attempt-2 parser regressions; 16 tests total.
   - `evidence/T82/adversarial-duplicates.tsv`: review reproduction fixture for conflicting duplicate rows.
   - `evidence/T82/adversarial-baseline.tsv`: baseline used by adversarial CLI probes.
   - `evidence/T82/adversarial-families.tsv`: attempt-2 reproduction fixture for conflicting task families.
   - `evidence/T82/CHECKPOINT.md`: resumable attempt-2 status and verification commands.
   - `evidence/T82/REPORT.md`: this report.
   - `crates/knobler-learn/Cargo.toml`: unchanged; no dependency was added.

6. **Requests**
   - None. No contract change, dependency, credential, network call, paid provider, or out-of-scope write was needed.
   - No `Operation not permitted` event occurred in attempt 2; the approved external Cargo target directory was used throughout.
   - MEMORY: Cargo in task worktrees should use the approved external `CARGO_TARGET_DIR` recorded in the report.

7. **Open risks and next action**
   - The internal A/B uses deterministic synthetic sim outcomes; it is not a substitute for the live A/B explicitly deferred to T92.
   - The unrelated Intel status assertion remains intermittently flaky despite passing its isolated rerun and the final full-crate rerun; it was not modified in T82.
   - Wiring `Router::choose` into `knobler-manager` routing is outside T82's write paths.
   - Next action: an independent reviewer should rerun the router suite and both adversarial CLI probes, then issue a fresh verdict. No commit, merge, push, or ledger update was made by this implementer.

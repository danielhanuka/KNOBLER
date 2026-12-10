# Review T82 — DeepSeek V4 Pro (implementer: opencode-go/kimi-k3.1-pro)

1. **Rebuilt from the task branch `task-T82`** at HEAD `5c3a0ae` (base `0617ef53c81aecc9790a57343379fcf9a79e76c7`), using a **fresh** Cargo target dir so nothing was reused from the implementer's cache:
   - `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T82/deepseek/target cargo test -p knobler-learn`
   - Compiled `knobler-learn` and all deps from scratch (21.39s), no warnings.
   - All suites pass: lib 22, main 0, academy 15, compounding 8, evals 11, intel 7, router 16, routines 13 = **92 passed, 0 failed**.

2. **Accept clause rerun by me** — "A/B on recorded sim outcomes shows improvement or the router stays on the baseline; the live A/B is accepted in T92."
   - Command: `CARGO_TARGET_DIR=.../deepseek/target cargo test -p knobler-learn --test router -- --nocapture`
   - Verbatim deciding output:
     ```
     train=400 test=200 baseline=185/200 (0.9250) learned=185/200 (0.9250) decision=stay-on-baseline
     train=400 test=200 baseline=122/200 (0.6100) learned=169/200 (0.8450) decision=adopt
     test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     ```
   - **Result: pass.** The learned router improves verified completion by 23.5pp when a better provider exists and stays on the fixed-rule baseline when the baseline is best. Live A/B is T92's acceptance and is not required here.
   - LRN-03 (learns per provider + task family; exploration never spends money): satisfied by inspection and tests. `Router::record` tallies by `(provider, family)`; `choose` filters to `zero_cost` candidates only (`NoEligible` when none), exploration draws from the same zero-cost pool, adoption requires a benchmark win with no held-out family worse than baseline. Tests `exploration_only_among_zero_cost_adapters`, `metered_candidates_are_never_chosen`, `router_adopted_when_it_beats_baseline_on_recorded_outcomes`, `router_stays_on_baseline_when_baseline_is_best` all pass.

3. **Scope**: `python3 scripts/plan.py scope T82` -> `12 files changed, 0 out of scope`. (`git diff --check` -> exit 0.) The report's "11 files" was a pre-supervisor-commit count; nothing is out of scope.

4. **Adversarial probes** (all with the fresh build):
   - Duplicate provider rows (attempt-1 defect):
     ```
     CARGO_TARGET_DIR=.../deepseek/target cargo run -p knobler-learn --quiet -- router-ab evidence/T82/adversarial-duplicates.tsv evidence/T82/adversarial-baseline.tsv sim-a
     line 3: duplicate outcome for task t1 provider sim-a
     exit=1
     ```
     Fixed: the parser now rejects repeated `(task_id, provider)` rows instead of silently overwriting.
   - Inconsistent family rows: `line 3: inconsistent family for task t1`, exit 1.
   - **New** cross-family fixture (`adversarial-regression.tsv`): sim-b is better on `rust` but worse on `web`.
     ```
     ... router-ab evidence/T82/adversarial-regression.tsv evidence/T82/adversarial-regression-baseline.tsv sim-a,sim-b
     train=60 test=30 baseline=21/30 (0.7000) learned=28/30 (0.9333) decision=adopt
     exit=0
     ```
     Correct: the router learns per family, keeps the better provider on each, and does not regress either family.
   - **New** baseline-excluded probe (adapter list omits the fixed-rule baseline, so the router is forced to use sim-b on `web` where it is worse):
     ```
     ... router-ab evidence/T82/adversarial-regression.tsv evidence/T82/adversarial-regression-baseline.tsv sim-b
     train=60 test=30 baseline=21/30 (0.7000) learned=23/30 (0.7667) decision=stay-on-baseline
     exit=0
     ```
     Correct: the per-family regression guard blocks adoption even though the overall learned rate is higher.
   - Malformed input (bad number, bad `verified` flag, short row) each print `line N: ...` and exit 1, no panic.

5. **Defects**:
   - **Minor (non-blocking):** `crates/knobler-learn/src/main.rs:180` (`Ok::<_, String>(evaluate(&tasks, &baselines, &adapters, &BenchConfig::default()))`) exceeds rustfmt's default line width; `rustfmt --edition 2024 --check crates/knobler-learn/src/main.rs` reports a diff. The implementer's formatting check only covered `bench.rs` and `tests/router.rs`. This is style-only: rustfmt is not enforced by `scripts/ci.sh`, there is no `rustfmt.toml`, and CI (`CHECKS.txt`) passes. It does not affect the Accept clause and does not change the verdict.
   - No functional defects found. The attempt-1 FAIL (silent duplicate-record overwrite) is resolved and confirmed by both the new unit regressions and my CLI probes.

Open at requirement level: the live A/B is accepted in T92, not here, and does not change this verdict.

VERDICT: PASS

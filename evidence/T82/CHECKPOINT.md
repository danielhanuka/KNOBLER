# Checkpoint T82 — 2026-12-09 03:05 IST — DeepSeek V4 Pro (reviewer)

## Done
- Oriented via `plan.py orient`; read CHECKS.txt (supervisor PASS), REPORT.md, prior REVIEW.md, CHECKPOINT.md.
- Rebuilt from a **fresh** target dir (no implementer cache reuse): `CARGO_TARGET_DIR=.../deepseek/target cargo test -p knobler-learn`.
  - All 92 tests pass (22 lib, 0 main, 15 academy, 8 compounding, 11 evals, 7 intel, 16 router, 13 routines).
- Accept clause rerun: `cargo test -p knobler-learn --test router -- --nocapture` -> 16 passed.
  - Deciding lines: `baseline=185/200 (0.9250) learned=185/200 (0.9250) decision=stay-on-baseline` and `baseline=122/200 (0.6100) learned=169/200 (0.8450) decision=adopt`.
- Adversarial probes (fresh build):
  - Duplicate provider rows -> `line 3: duplicate outcome for task t1 provider sim-a`, exit 1 (attempt-1 defect fixed).
  - Inconsistent family -> `line 3: inconsistent family for task t1`, exit 1.
  - NEW cross-family fixture (sim-b better on rust, worse on web) -> `decision=adopt` learned=0.9333: per-family learning correct, no regression.
  - NEW baseline-excluded probe (adapter list omits baseline) -> `decision=stay-on-baseline`: per-family regression guard blocks adoption.
  - Malformed number / bad verified flag / short row -> clean `line N: ...` errors, exit 1, no panic.
- Scope: `python3 scripts/plan.py scope T82` -> `12 files changed, 0 out of scope`. `git diff --check` -> exit 0.
- Intel suite passed 3/3 isolated reruns (no flake reproduced).

## Next
- Write `evidence/T82/REVIEW.md` with verdict, then stop (no commit/merge/push).

## Decisions
- Fresh CARGO_TARGET_DIR under the approved external dir (`.../deepseek/target`) to prove an independent rebuild; keep the two substantive adversarial fixtures, drop the trivial parser one-liners.

## Open questions / blockers
- none. Live A/B remains T92. Pre-existing Intel intermittency did not reproduce (3/3 pass).

## How to verify what is done
- `CARGO_TARGET_DIR=.../deepseek/target cargo test -p knobler-learn --test router -- --nocapture` -> 16 passed with adopt + stay-on-baseline lines.
- `... cargo run -p knobler-learn --quiet -- router-ab evidence/T82/adversarial-duplicates.tsv evidence/T82/adversarial-baseline.tsv sim-a` -> exit 1.
- `... router-ab evidence/T82/adversarial-regression.tsv evidence/T82/adversarial-regression-baseline.tsv sim-a,sim-b` -> `decision=adopt` (learned 0.9333).

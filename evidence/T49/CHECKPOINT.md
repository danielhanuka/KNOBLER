# Checkpoint T49 — 2026-12-09 — OpenCode Gemini 4 Argon (opencode-go/gemini-4-argon)

## Done
- Rebuilt `knobler-context` in release profile at revision `edee1d27d730067ea50f3410b2b0d1f0252f460f`: 28 unit tests and 5 integration tests passed.
- Clause 1 (`same step and repository state yield the same digest`): PASS (`pack::tests::same_state_same_digest_and_taint ... ok` and `pack::tests::repository_change_changes_digest_and_budget_holds ... ok`).
- Clause 2 (`token comparison on recorded sim sessions is reported, otherwise the feature stays off`): PASS (`TOKENS sessions=24 recorded=0 baseline=127368 pack=118344 ratio_permille=929 verified 0->0`; `token_comparison_is_reported_and_synthetic_never_enables ... ok`; `caller_claimed_recorded_sessions_do_not_enable_without_authenticated_evidence ... ok`; `feature::tests::caller_fabricated_recorded_summary_cannot_enable ... ok`).
- Clause 3 (`build time within target`): PASS (`P40 files=10001 pack_build_ms=0 (target 300, release)`, `build_time_on_ten_thousand_files ... ok`).
- Adversarial probe: standalone dependent crate (`adv-probe`) verified that fabricated `Comparison`, caller-claimed `SessionSource::Recorded`, symlink escape, secret-like files (`.env.production`, `id_ed25519`), Unicode line-separator provenance injection (`\u{2028}`), `KNOBLER-DATA` fence delimiter injection, and extreme budgets (`decisions_percent: 250`, `window_lines: 0`) all fail closed and preserve invariants.
- Scope check: `python3 scripts/plan.py scope T49` -> `19 files changed, 0 out of scope`.

## Next
- Write `evidence/T49/REVIEW.md` with `VERDICT: PASS` and stop.

## Decisions
- The prior review's defect (unauthenticated caller-controlled `Comparison` and `SessionSource::Recorded` turning the feature on) is resolved by failing closed in `feature::decide` until authenticated gate-runner session evidence is ingested.

## Open questions / blockers
- none

## How to verify what is done
- `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target cargo test --release -p knobler-context -- --nocapture` -> 28 unit tests + 5 integration tests pass.
- `python3 scripts/plan.py scope T49` -> `19 files changed, 0 out of scope`.

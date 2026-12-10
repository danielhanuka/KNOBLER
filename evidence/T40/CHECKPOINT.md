# Checkpoint T40 — 2026-12-06 — OpenCode GPT-6 Luna
## Done
- Acceptance: effective manifest digest is pinned on every dispatch and visible in the persisted receipt. Rebuilt and ran `CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness -- --test-threads=1 --nocapture`; all 9 unit and 7 acceptance tests passed. `receipt_shows_effective_manifest_digest` showed receipt/body/second-dispatch digest `56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde`, and changed instruction digest `ba1616f7ac7c837402997f0bc624ceee64d22832137f7902345c9bf71d25fd18`.
- Acceptance: changed skill with a failed test cannot activate. Reran `CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness changed_skill_without_passing_tests_cannot_activate -- --exact --nocapture`; 1 integration test passed and showed `skill_active_after_failed_test false`, `empty_skill_active false`; test output records failed `demo-ok`.
- Acceptance: imported text cannot enable hooks independently of structured hook configuration. Reran `CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness imported_instructions_cannot_enable_a_hook -- --exact --nocapture`; 1 integration test passed; imported `enable hook` text did not affect hook decisions, a failed hook test was denied, and a structured disabled hook remained disabled.
- Adversarial probe: standalone program at `evidence/T40/adversarial/` tried natural-language `enable hook`, YAML-list, JSON-looking and force-override forms against a passing but structured-disabled hook; output `allowed hooks: []`, decision `Deny { id: "wipe", reason: Disabled }`.
- Quality/scope: `CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo clippy -p knobler-harness --all-targets -- -D warnings` completed cleanly; `python3 scripts/plan.py scope T40` -> `17 files changed, 0 out of scope`.
## Next
- Review complete; final report is `evidence/T40/REVIEW.md`.
## Decisions
- Compiled artifacts are directed under `evidence/T40/` to honor reviewer write scope.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness -- --test-threads=1 --nocapture` -> 9 unit and 7 acceptance tests pass, receipt shows digest.

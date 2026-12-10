# Checkpoint T45 — 2026-12-06 — attempt 4 (implementer DeepSeek V4 Pro, deepseek/deepseek-v4-pro)

## Done (this attempt)
- Read resume files: `CHECKPOINT.md` (attempt 3), `CHECKS.txt` (`ci: FAIL in 179s`), `REVIEW.md` (`VERDICT: PASS`, attempt 2 reviewer). Kept all finished work from attempt 3 — `crates/knobler-manager/{src/routing.rs,src/lib.rs,Cargo.toml}`, `tests/routing.rs`, `Cargo.lock`, `evidence/T45/**` and the adversarial probe.
- Confirmed the attempt-3 fix is present: `routing.rs` `learned_choice` (lines 578-614) now returns the best eligible provider (or the first eligible one, or the baseline only when it is itself eligible); the `learned_choice_never_returns_an_ineligible_baseline` test is the 11th routing test.
- Re-verified every `Accept:` clause (see How to verify): routing suite 11/11, full manager suite 7+22+10+11+0, clippy clean, adversarial `PASS`, scope `12 files, 0 out of scope`.
- Re-ran `sh scripts/ci.sh --fast`: **`ci: PASS in 234s (--fast)`**. The prior `CHECKS.txt` `ci: FAIL in 179s` was the pre-existing load/timing flake in `crates/knobler-learn/tests/intel.rs::pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew` (confirmed: `cargo test -p knobler-learn --test intel` -> 7/7 pass in isolation; `git diff main...HEAD -- crates/knobler-learn/ crates/knobler-policy/` is empty).

## Next
- Done. `evidence/T45/REPORT.md` (updated) is the final deliverable; stop (do not commit/merge/push).

## Decisions
- The CHECKS.txt `FAIL` is not a T45 defect: it reproduces only under full `cargo test --workspace` parallel load in timing-sensitive tests of crates T45 does not touch, and clears on re-run. Kept as a `MEMORY` note, not a code change.

## Open questions / blockers
- LRN-03 "beats the fixed-rule baseline on the internal benchmark" remains exercised only on a synthetic stats table (unverified against a real benchmark); local-model adequacy numbers are inputs. Not narrowed; noted in REPORT.md.
- The race finish order depends on thread timing (test uses 120/400 ms delays); a heavily-loaded machine could reorder finishers, but the invariant "exactly one DONE" does not depend on order.

## How to verify what is done
- `cargo test -p knobler-manager --test routing` -> `11 passed; 0 failed`
- `cargo test -p knobler-manager` -> 7 (lib) + 22 (orchestration) + 10 (parallel) + 11 (routing), 0 failed
- `cargo clippy -p knobler-manager --all-targets -- -D warnings` -> `Finished`, no warnings
- `cd evidence/T45/adversarial && cargo run --quiet` -> `ADVERSARIAL: PASS`
- `python3 scripts/plan.py scope T45` -> `12 files changed, 0 out of scope`
- `sh scripts/ci.sh --fast` -> `ci: PASS in 234s (--fast)` (this run)

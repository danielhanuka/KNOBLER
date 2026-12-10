# Checkpoint T81 — 2026-12-06 — Grok 4.7 reviewer
## Done
- Accept clause "promoted only after beating baseline on holdout": rebuilt `knobler-learn` and reran the acceptance test. Holdout 2/3 -> 3/3, golden 2/2. An independent probe rejected a holdout tie, a holdout loss, and a golden regression.
- Accept clause "rollback drill restores the prior version": same acceptance test restored `v1-baseline` with identical bytes. The probe restored a different baseline, including the Hebrew prefix `שלום`, byte for byte, from both the isolated drill store and `SkillLifecycle::rollback`.
- Adversarial probe `evidence/T81/probe` also rejected a missing drill, a draft-to-active jump, a non-independent reviewer, a failed review, a metered adapter (0 calls), and a policy-path proposal with a holdout win but no owner approval. Canary at 1000 bp stayed near 10%.
- Scope: `15 files changed, 0 out of scope`. Supervisor `evidence/T81/CHECKS.txt`: `CHECKS: PASS`.
## Next
- Review is written in `evidence/T81/REVIEW.md` with `VERDICT: PASS`. No further T81 implementation.
## Decisions
- The implementer's BLOCKED claim is stale. `d3c5666` is on this branch and the supervisor CI log passes. The Accept clauses are checkable in this sandbox.
- A one-task corpus can score a win because `activate` trusts the comparison recorded by `evaluate_candidate`. It does not bypass a comparison that used `evals/holdout.json`.
## Open questions / blockers
- none
## How to verify what is done
- `cargo test -p knobler-learn --offline --test evals acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact -- --exact --nocapture` -> holdout `2/3 -> 3/3`, rollback `previous_bytes_identical=true`
- `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T81/review-probe-target cargo run --offline --manifest-path evidence/T81/probe/Cargo.toml --quiet` -> `PROBE ok`

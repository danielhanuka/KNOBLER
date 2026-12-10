# Checkpoint T117 — 2026-12-10 — Claude Code, Opus 5.5 (reviewer)
## Done
- Implementer: step.complete refused (NotAuthorized) in crates/knoblerd/src/rpc.rs; run.resume ignores client `steps`, completes none; test inverted.
- Review: all three Accept clauses rerun in scratch clone $TMPDIR/t117-rev @ b9a2095: T93 probe refused/ignored, no step.completed; gate-passed step DONE once after stop/restart/resume; cargo test -p knoblerd all ok. Scope 0 out of scope. REVIEW.md written, VERDICT: PASS.
## Next
- none (supervisor merges)
## Decisions
- Duplicate journal step.completed on plan.approve replay is pre-existing (same on 07974c7), recorded as observation O1, not a T117 defect.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t117-target cargo test -p knoblerd` -> all ok
- Append T93 probe (KNOBLER-wt/T93/evidence/T93/probes/rpc_forged_done_t93review.rs.txt) in a scratch clone -> not_authorized and completed_steps []

# Checkpoint T93 — 2026-12-10 — Claude Code claude-opus-5-5 (attempt 8 reviewer)
## Done
- Clause 1: pass (findings ranked in REVIEW.md §5, reproductions in probes/).
- Clause 2: FAIL. F1 reproduced independently in scratch clone $TMPDIR/t93-a8opus @ 5c52c85. Fix tasks T104, T105, T106 and T107 retested with 0 failed. No ledger task for F1.
- Attempt 9 (sonnet-5-5): facts unchanged (main ae17538, crates unchanged, no F1 task); REVIEW.md gains attempt-9 section, VERDICT: FAIL.
- Attempt 9 rereview (opus-5-5): main 25ba433 (LEAD_LOG only); F1 probe rerun in $TMPDIR/t93-a9opus, still reproduces; no F1 task; VERDICT: FAIL.
- Attempt 10 (sonnet-5-5): crates identical to main, no F1 task yet; probe not rerun (unverified); VERDICT: FAIL.
## Next
- Lead: file the F1 runtime task (crates/knoblerd/**, ORC-03/SEC-01), add it to T93's prerequisites, and do not redispatch T93 before it merges.
## Decisions
- FAIL, not BLOCKED: clause 2 is checkable here and fails.
## Open questions / blockers
- The SEC-05 live Seatbelt read needs a non-nested session: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials` (unverified).
## How to verify what is done
- `tail -n 1 evidence/T93/REVIEW.md` -> `VERDICT: FAIL`
- Attempt 11 (sonnet-5-5 reviewer): crates identical to main 25ba433, no F1 task; CHECKS.txt red on knobler-learn intel but 3/3 pass on rerun (flake, F9); VERDICT: FAIL. Lead action unchanged.
- Attempt 11 cross-model reviewer (opus-5-5): HEAD 1941d07, crates identical to main 25ba433; F1 probe rerun in $TMPDIR/t93-a11opus, still reproduces; T104-T107 retests 0 failed; no F1 task (T114 does not cover it); CHECKS PASS; VERDICT: FAIL.
- Attempt 12 (sonnet-5-5 reviewer): T117 merged on main ba42541 (F1 fixed). Probe on main: step.complete refused, run.resume re-marks nothing; knoblerd suite 0 failed. VERDICT: PASS. Branch needs a main sync before merge.
- Attempt 12 cross-model reviewer (opus-5-5): HEAD 9f9ead4 contains main ba42541 (crates identical). Extended F1 probe (probes/rpc_forged_done_t93a12opus.rs.txt) refused on every variant, event log holds only run.resumed; knoblerd + workspace/providers/sandbox suites 0 failed; only the engine journal sets complete_step. New LOW: step.complete refusal reuses a misleading not_authorized Hebrew text. VERDICT: PASS.

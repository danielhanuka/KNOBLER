# Checkpoint T37 — 2026-12-06 — Grok 4.7 implementer (attempt 5)
## Done
- Review FAIL is fixed. `MenuBarHelper.approve` reads `clock.unix()` again after `biometric.evaluate` and returns `.rejected(.expired)` before `sign` and `plan.approve` when that instant is `>= draft.expiresAt`. `sign` and `verify` receive that same post-await instant.
- Harness rebuilt with `swiftc` into `.build/t37-manual` and run as `T37Harness.app`. Exit 0. Log: `evidence/T37/acceptance.log`. A second run also exited 0.
- New clause passed: `clock=1700000500 expires=1700000050 sent=0 keySigns=0 enclaveSigns=0`.
- p95 handoff passed: median of medians 2667 ns, worst p95 3125 ns, budget 800 ms / 1600 ms. Banner delivery and a live Touch ID prompt stayed unverified.
- `apps/mac/Tests/KnoblerMacTests` typecheck exit 0. `python3 scripts/plan.py scope T37` -> `13 files changed, 0 out of scope`.
## Next
- Reviewer reruns the harness and the expiry-during-biometric case (`duringEvaluation` moves the clock to `expiresAt + 450`). Expect `rejected(.expired)` and `sent=0`.
## Decisions
- The pre-prompt expiry check stays, so an already-dead plan does not ask for Touch ID. The second check closes the await gap.
- Expiry during `evaluate` rejects before `sign`, so `signCount` stays 0.
## Open questions / blockers
- none in this task's paths. App launch still does not call `NotifyIntegration.startIfNeeded()` (`apps/mac/App` is outside the write paths). The login-item bundle is still not embedded.
## How to verify what is done
- `DYLD_LIBRARY_PATH=.build/t37-manual .build/t37-manual/T37Harness.app/Contents/MacOS/T37Harness` -> `RESULT pass`
- Line `CLAUSE PASS: approval that expires during Touch ID is rejected before signing` with `sent=0 keySigns=0`

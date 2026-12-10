# Checkpoint T85 — 2026-12-09 15:30 — Antigravity / Gemini 4 Neon (reviewer, attempt 3)
## Done
- Rebuilt offline Surface Kit bundle (`node web/surface/build.mjs --emit`) and ran T84 academy surface tests (`node web/surface/academy/test/academy.mjs` -> `academy: 22 fixtures x 3 depths ok`).
- Confirmed `swift build --package-path apps/mac` is blocked by nested Seatbelt sandbox (matches `evidence/T85/CHECKS.txt` `CHECKS: PASS`).
- Rebuilt `KnoblerKit`, `KnoblerMac` (`-enable-testing`), and typechecked `Knobler` app target via `swiftc` (all exit 0).
- Compiled and ran standalone acceptance driver (`AcademyAcceptance.run()` and `await AcademyAcceptance.runSurface()`): all 10 clauses `CLAUSE PASS`, both `RESULT pass`.
- Compiled and ran independent adversarial probe (`adv_probe3.swift`): confirmed Attempt 2 Defect 1 is fixed (no repo mutation for `repo/untracked-sub/nested`, `link-to-repo/via-symlink-dir`, or dangling symlink), valid new root cleans up leftovers, read-only sandbox maps to `.io` (not `learningOff`), read-only corrupt progress preserves original untouched, zero bidi controls / Arabic commas in `apps/mac/Features/Academy/*.swift`, and real WebKit `AcademySurfaceCoordinator` mount/remount/XSS/copy checks pass.
- Verified scope via `python3 scripts/plan.py scope T85` -> `10 files changed, 0 out of scope`.
- Wrote `evidence/T85/REVIEW.md` with `VERDICT: PASS`.
## Next
- Supervisor merge and outside-sandbox SwiftPM/Xcode verification by lead (`swift test --package-path apps/mac` and `xcodegen`/`xcodebuild`).
## Decisions
- Verdict is `PASS`: Attempt 2's blocking Defect 1 (creating directories inside a real Git repo before rejecting `.insideRepository`) is fixed for nested non-existent subdirs and repo symlinks, and all `Accept:` clauses (`sandbox exercise completed in Hebrew; progress persists`, `ACA-01`, `ACA-03`) pass. A synthetic caller-supplied `symlink/../escape` URL edge case and three small UI/probe polish items are recorded as non-blocking `[Minor]` defects.
## Open questions / blockers
- none
## How to verify what is done
- `python3 scripts/plan.py scope T85` -> `10 files changed, 0 out of scope`
- `tail -n 1 evidence/T85/REVIEW.md` -> `VERDICT: PASS`

# Checkpoint T98 — 2026-12-09 20:06 — Antigravity CLI / Gemini 4 Neon (High) (reviewer)
## Done
- Independently verified all read-only preflight facts (macOS 27.2.1 / Xcode 27.2 / Swift 6.4.2 / XcodeGen 2.46.0, physical iPhone 16 Pro iOS 27.2.1 build 24B156 unlocked & Developer Mode enabled, Apple Development identity OU=<TEAM_ID>, no provisioning profiles and no `app.knobler.ios` installed).
- Confirmed `xcodegen` (both `apps/ios` and `apps/mac`, and adversarial `--project /tmp/t98-probe-ios`) and `xcodebuild` are blocked inside the supervisor Seatbelt sandbox with `Operation not permitted` on `/var/folders/.../T/`.
- Audited `evidence/T98/REPORT.md` and found defects in the proposed lead commands (placeholders + missing `-skipPackagePluginValidation` per D-15 + missing signing flags for Mac, missing `CODE_SIGN_STYLE=Automatic` for iOS, missing verbatim outputs).
- Wrote `evidence/T98/REVIEW.md` with `VERDICT: BLOCKED` and corrected unsandboxed lead/owner commands.
## Next
- Owner/lead runs the exact unsandboxed commands in `evidence/T98/REVIEW.md` section 6 on the Mac with the physical iPhone connected and unlocked, records the signed launch outputs and provisioning profile `ExpirationDate`, and signs off T98.
## Decisions
- Verdict is `BLOCKED` (not `PASS`, because launches and provisioning expiry are unverified and T98 must not be ticked prematurely; not `FAIL`, because no sandboxed agent can run `xcodegen`/`xcodebuild` inside the supervisor Seatbelt profile).
## Open questions / blockers
- Signed build/launch on Mac and physical iPhone and provisioning profile `ExpirationDate` require an unsandboxed terminal outside the agent Seatbelt sandbox.
## How to verify what is done
- `python3 scripts/plan.py scope T98` -> `3 files changed, 0 out of scope`
- `git status -s` -> `M evidence/T98/CHECKPOINT.md`, `?? evidence/T98/REVIEW.md`
- `tail -n 1 evidence/T98/REVIEW.md` -> `VERDICT: BLOCKED`

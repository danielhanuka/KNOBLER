# Checkpoint T128 — 2026-12-11 — Codex GPT-6

## Done

- Long-history layout and STOP. Chat gives WebKit and the native transcript fallback an explicitly sized viewport. STOP and the composer are outside it. Long plan and Ask details have bounded overflow. The existing T124 pending-Ask geometry test passed.
- Menu. A restored stopped run offers Resume and invokes `run.resume`. New Conversation shows a Hebrew reason while stopped or when the project already has a conversation. The real-daemon runtime test passed, including the journal event and the first conversation creation.
- Relaunch regression. Two saved 30-message scenarios passed with native AppKit hit routing. The old layout failed the oversized-plan scenario with zero transcript height and STOP below the window.
- Packages and Hebrew. Both direct XCTest and Swift Testing package suites passed, with existing host-confinement/live-model skips. The three Python Hebrew fixture checks passed.

## Next

- Follow the host commands in REPORT.md to run SwiftPM and build the Release app. Capture the real-daemon relaunch screenshot at the minimum window size, click Resume, and record the matching journal events and keyboard/VoiceOver checks.

## Decisions

- Kept the transcript viewport common to both renderers and kept native controls outside its scroll area.
- Assigned ⌘⇧N to New Conversation to preserve the standard New Window shortcut.

## Open questions / blockers

- Both SwiftPM package manifests failed with `sandbox-exec: sandbox_apply: Operation not permitted`.
- The task sandbox cannot launch the Release app. Installed WebKit rendering, the real-daemon relaunch screenshot and UI-triggered Resume are unverified.

## How to verify what is done

- `bash "$TMPDIR/t128-command-check/check.sh"` ran the direct suites successfully.
- See REPORT.md for the targeted fixed and baseline regression commands and the outside-sandbox `xcodebuild` command.

## Reviewer (attempt 1)
- Read diff and test; `swift test --package-path apps/mac --filter T128` fails in this sandbox (`sandbox-exec: sandbox_apply: Operation not permitted`). Screenshot and real-daemon Resume clauses cannot be run here. See REVIEW.md.

## Attempt 2 — 12 Dec 2026
- Lead reproduced a failure in the installed shell with WebKit: see `LEAD_NOTE.md` and `lead-ui/`. The previous isolated chat test is insufficient. Shell fix and shell/WebKit regression are in progress.
- `swift test --package-path apps/KnoblerKit` and `swift test --package-path apps/mac` both failed at manifest evaluation with `sandbox-exec: sandbox_apply: Operation not permitted`. Do not bypass the sandbox; host verification is required.
- `PYTHONDONTWRITEBYTECODE=1 python3 fixtures/hebrew/test_fixtures.py -v` passed all three checks. Installed-app Hebrew, screenshot and UI Resume evidence remain unverified in this sandbox.

## Attempt 2 — shell layout rework
- The lead's installed-app finding showed that bounding the transcript alone did not bound the `NavigationSplitView`. `MainShellView` now sizes the split view to its window geometry and places the detail in a separate bounded geometry container, preventing the restored WebKit document's ideal size from determining the outer shell size. Real app verification remains unverified in the sandbox.
- `swift test --package-path apps/mac --filter T128` -> `sandbox-exec: sandbox_apply: Operation not permitted`; the host must run the regression and installed-app checks.

## Attempt 2 — shell regression test
- Added a test hosting `MainShellView` with a persisted 30-message history and the actual offline Surface Kit bundle in `WKWebView`. It checks shell-relative geometry and accessibility hit targets for the native controls at two window sizes. The bundle is built in a temporary directory from the existing Surface Kit builder.
- `swift test --package-path apps/mac --filter T128ChatRelaunchTests` exited 1 before compilation: `sandbox-exec: sandbox_apply: Operation not permitted`. Compilation, execution, and whether this new shell test fails against the previous revision are **unverified**. The installed-app screenshot and Resume event evidence also remain unverified in this sandbox.
- Next: run the targeted test on the host, fix any compile or runtime issues, and demonstrate failure against the prior revision before using it as acceptance evidence.

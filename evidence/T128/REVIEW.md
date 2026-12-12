# Review T128 (attempt 1, reviewer: Claude Sonnet 5.5)

## Commands and observed output
- `cat evidence/T128/CHECKS.txt` → `CHECKS: PASS` (`ci.sh --fast`; the apps/mac step is **SKIP**, SwiftPM blocked in the sandbox).
- `swift test --package-path apps/mac --filter T128` → `error: 'mac': Invalid manifest ... sandbox-exec: sandbox_apply: Operation not permitted`. This is the same SwiftPM manifest block the implementer hit. `swift test --package-path apps/KnoblerKit` has the same cause. I could not rerun either suite.
- `git diff 7c8a6c6 --stat -- . ':!evidence'` → six files, all in app/Mac paths: ChatFeatureModule.swift, MainShellView.swift, KnoblerApp.swift, HebrewCatalog.swift, MacOwnerScenarioTests.swift and the new T128ChatRelaunchTests.swift. `git diff main` also lists crates, web and scripts files, but those are main drifting ahead of the branch point, not task edits.

## Code read (not executed)
- The transcript now sits in a `GeometryReader` with an explicit frame and `.clipped()`. Plan rows and Ask cards are bounded with `ViewThatFits` plus `ScrollView`, which addresses the cause of the vertical overflow.
- STOP is a shared `stopButton` rendered in both the proposal and no-proposal branches of the plan card. It is native and outside the transcript, so history cannot push it away.
- `T128ChatRelaunchTests` persists 30 long multi-line Hebrew messages (plus an oversized-plan variant), builds a `ManagerController` from that state, hosts `ChatFeatureView` in an `NSWindow` at 690x620 and 950x900, and asserts the frames for transcript, plan card, STOP, composer and Resume. It also asserts that each frame lies inside the host bounds, does not overlap the transcript, and hit-tests to the host. By its own report it fails on the base revision for the oversized-plan case, and the standard-plan case passes on both. That is a weaker "fails on old code" than the Accept clause asks for. I could not reproduce that claim.

## Accept clauses
1. A 30-message test passes and fails on the old code: **not reproduced here**. The test is well-formed on reading. The standard-plan variant does not discriminate.
2. REPORT.md screenshot of the relaunched app with a long history against a real `knoblerd`, and Resume after STOP producing run events: **absent**. The report itself marks it unverified and BLOCKED. The lead must run it on the host.
3. `swift test --package-path apps/KnoblerKit` and `apps/mac` pass: **not runnable in this sandbox**.

## Defects
None found by reading. Menu commands (MainShellView/KnoblerApp) were not exercised.

## Open at requirement level
Keyboard-only and VoiceOver runs, a Hebrew-keyboard run, and largest-text and dark-mode checks (MAC-01, HEB-01).

## Lead must run outside the sandbox
```sh
export DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer
swift test --package-path apps/KnoblerKit
swift test --package-path apps/mac
(cd apps/mac && xcodegen generate && xcodebuild -scheme Knobler -configuration Release -derivedDataPath "${TMPDIR%/}/t128-dd" build)
open -na "${TMPDIR%/}/t128-dd/Build/Products/Release/Knobler.app"
```
Then follow REPORT.md steps 1–3: relaunch with a long history, capture the screenshot, press Resume, and run `kn events` to show `run.stopped` and `run.resumed`.

VERDICT: BLOCKED

## Lead finding, 12 Dec 2026 (outside the sandbox) — see LEAD_NOTE.md
The installed scenario FAILS: on relaunch with the owner's long history the real app lays the chat out 1917 pt tall in an 879 pt window, so Resume, the plan card, STOP and the message field are all outside the window (accessibility frames in `lead-ui/ax-tree.txt`, screenshot in `lead-ui/`). Packages pass and the new test does fail on the old code, but the test does not host the real shell and WebKit Surface, so it misses this. Rework: fix the layout in the real `MainShellView` hierarchy and make the test cover that hierarchy.

VERDICT: FAIL


---
# Review T128 (attempt 2, reviewer: Claude Sonnet 5.5) at 5068b9d

## Commands and observed output
SwiftPM inside the sandbox needs a scratch path outside the worktree (`--scratch-path ${TMPDIR%/}/…`); with it everything ran here.
- `DEVELOPER_DIR=Xcode-27.2 KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/mac --scratch-path …` → `Executed 14 tests, with 0 failures`; `Test run with 33 tests in 10 suites passed`.
- `--filter T128` → `Executed 3 tests, with 0 failures` (includes `testRestoredLongHistoryFitsRealShellWithWebKitSurface`, which hosts the real `MainShellView` with the WebKit Surface and 30 long messages).
- `swift test --package-path apps/KnoblerKit --scratch-path …` → `Executed 31 tests, with 3 tests skipped and 0 failures`; Swift Testing `9 tests in 3 suites passed`, `5 tests in 1 suite passed`.
- Adversarial "fails on old code": I tried to restore `MainShellView.swift` from d3d4674 and re-run, but the sandbox denies writes outside evidence/ (`operation not permitted`; the file was not touched, `git status` shows only evidence files). **Not reproduced by me.** The lead's note records exactly this run: `Executed 3 tests, with 2 failures` (`planCard ... must fit in the shell at (920.0, 879.0)`, `No hit at planCard`). I accept it as a lead-run record, not as my own observation.
- Screenshot `lead-ui/02-fixed-relaunch-long-history.png` inspected: window with sidebar, Resume banner below the toolbar, transcript in a bounded area, pending Ask, plan card with STOP (עצירה) and approve, and the message field, all on screen, RTL mirrored.
- Real-daemon Resume/STOP: LEAD_NOTE.md records AXPress on the real buttons producing exactly `run.resumed` then `run.stopped` (journal 643→645) and AX frames inside the 920×879 window with hit tests OK. I did not repeat this (no GUI access here); it rests on the lead's record.

## Code read
- `MainShellView` detail pane framed with `minHeight: 0, maxHeight: .infinity`; toolbar and sidebar menu commands now use `runtime.*UnavailableReason` and are disabled with a `.help` reason (Hebrew catalog strings added), and `performRunCommand` resumes a stopped run. This covers requirement (3). STOP stays a native control outside the transcript.

## Accept clauses
1. 30-message test passes; fails on old code: passes (mine); old-code failure per lead run (2 failures on d3d4674 shell). PASS, with the failure leg taken from the lead record.
2. Screenshot of relaunched app, real knoblerd, plan card/STOP/composer visible, Resume producing run events: screenshot and event evidence are in LEAD_NOTE.md and lead-ui/. PASS on the lead's record.
3. KnoblerKit and mac package tests: PASS (rerun here).

## Defects
- Minor: `REPORT.md` is stale. It still says the real-daemon screenshot and Resume are "Unverified" and does not link `lead-ui/02-fixed-relaunch-long-history.png` or the 12 Dec section of LEAD_NOTE.md. Accept says REPORT.md shows them; the lead should add the link/paste before merge. Documentation only; the behaviour is verified.
- None found in code.

## Open at requirement level
Keyboard-only and VoiceOver runs, Hebrew keyboard, largest text, dark-mode and WebKit scrolling checks (MAC-01, HEB-01); owner sign-off.

VERDICT: PASS

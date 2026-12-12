# T128 — lead run outside the sandbox, 11–12 Dec 2026

Branch `task-T128` at `d3d4674` (implementation `d78a26f`). Plain macOS shell, Xcode 27.2, `DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer`.

## Packages
- `KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/KnoblerKit` → `Executed 31 tests, with 0 failures`.
- `KNOBLERD_BIN=… swift test --package-path apps/mac` → `✔ Test run with 33 tests in 10 suites passed`; `--filter T128ChatRelaunch` → 2 tests, 0 failures.

## "Fails on the old code"
Base `7c8a6c6` plus only the geometry observers (`lead-base-backport.diff`: region names `planCard`, `stop`, `composer`, `resume` and their `.observeChatLayout` calls) and the new test file. Result on the base:
```
XCTAssertGreaterThan failed: ("0.0") is not greater than ("0.0") - Transcript must retain a scroll viewport at (690.0, 620.0)
XCTAssertTrue failed - planCard at (16.0, 244.79, 658.0, 548.0) must fit at (690.0, 620.0)
XCTAssertTrue failed - stop at (28.0, 756.79, 128.0, 24.0) must fit at (690.0, 620.0)
XCTUnwrap failed - No hit at the center of stop
testLongHistoryAndExtendedPlan… failed; testLongHistoryRelaunch… passed
```
The extended-plan case discriminates; the standard-plan case does not (as REPORT.md says).

## Installed scenario: FAIL
- Release app: `xcodegen generate && xcodebuild -scheme Knobler -configuration Release -skipPackagePluginValidation build` → `Contents/Resources/surface/index.html` present, ad-hoc signed.
- Daemon and `kn` from this branch (`cargo build --release`) in `~/.local/opt/knobler-t128-candidate/bin`; `kn service install`; `kn doctor` → all checks passed, ollama `qwen2.5-coder:7b`.
- App relaunched with the owner's real long history (`~/Library/Application Support/Knobler/session.json`, 349 KB, project `knobler-test-project-3fc3c9441fde397`, stopped run).
- Window 920×879 at y=33 (screen visible area 70–949, so the whole window is on screen). Accessibility tree of the running app (`lead-ui/ax-tree.txt`): the split view is laid out 1917 pt tall (y −460…1457); the transcript group gets 1287 pt instead of the remaining space; therefore
  - `resume-run` at y −376 (above the window),
  - `chat-plan-card` at y 1123–1392, `emergency-stop` at y 1356, `message-composer` at y 1417 (all below the window bottom at 912).
- Screenshot `lead-ui/01-relaunch-long-history-controls-offscreen.png`: only the transcript is visible; no plan card, STOP, composer or Resume.
- The owner tried STOP and Resume in this window: the journal has no new event (last write 10 Dec 19:18; `kn events` shows no `run.stopped`/`run.resumed` after 10 Dec 17:12).

Diagnosis (unverified): the unit test hosts `ChatFeatureView` alone in a fixed `NSHostingView` with the native Surface fallback, so it never sees the real hierarchy. In the app the view sits in `MainShellView`'s `NavigationSplitView` with the WebKit Surface; something in that hierarchy gives the transcript a minimum height near its document height, and the split view grows past the window. The fix must hold in the real shell, and the test must host the real shell (or the same container) with the WebKit Surface, or it does not cover the defect.

VERDICT (lead, installed scenario): FAIL

## Lead re-verification of the fix, 12 Dec 2026 (task-T128 at 5068b9d)

Fix: `MainShellView` detail `VStack` gets `.frame(minWidth: 0, maxWidth: .infinity, minHeight: 0, maxHeight: .infinity)` instead of GeometryReader containment. Root cause (bisected on the real app by the fixing agent, not re-bisected by the lead): the pane's native wrapping, fixed-height cards (plan card -500 pt, pending Asks -172 pt) were measured at degenerate widths for the split view's minimum size; that minimum (~1917 pt) drove the screen-clamped window. The WebKit view is not the cause. The GeometryReader version of attempt 2 hid the height but lost the toolbar safe area (Resume under the toolbar, its hit returned AXToolbar).

Host runs (DEVELOPER_DIR=Xcode 27.2, KNOBLERD_BIN=target/debug/knoblerd):
- `swift test --package-path apps/KnoblerKit`: `Executed 31 tests, with 0 failures`; Swift Testing `9 tests in 3 suites passed`, `5 tests in 1 suite passed`.
- `swift test --package-path apps/mac`: `Executed 14 tests, with 0 failures (0 unexpected)`; `Test run with 33 tests in 10 suites passed`.
- T128 filter with `MainShellView.swift` from d3d4674 (the shell that produced 1917 pt in the installed run), test unchanged: `Executed 3 tests, with 2 failures` —
  `T128ChatRelaunchTests.swift:231 ... planCard at (16.0, 1039.079833984375, 658.0, 268.0) must fit in the shell at (920.0, 879.0)`;
  `:242 ... No hit at planCard`. File restored afterwards.
- Not covered by the unit test: the toolbar safe-area overlap of the GeometryReader variant (an unattended test window gives SwiftUI no top safe area); covered by the real-app check below.

Real app (Release build of 5068b9d, owner's state, installed knoblerd from task-T128), accessibility frames:
```
AXWindow        0 33 920 879
AXSplitGroup    0 33 920 879
resume-run      26 117 88 24     hit at centre: AXButton resume-run       HIT-OK
chat-plan-card  15 578 659 269   hit at centre: AXGroup chat-plan-card    HIT-OK
emergency-stop  28 810 128 24    hit at centre: AXButton emergency-stop   HIT-OK
message-composer 109 872 565 24  hit at centre: AXTextField message-composer HIT-OK
```
Screenshot: `lead-ui/02-fixed-relaunch-long-history.png` (banner with Resume below the toolbar, transcript, pending Ask, plan card with STOP, composer, all visible).

Controls reach the daemon (AXPress on the real buttons, lead, 22:59 UTC 11 Dec): journal went from 643 to 645 events, exactly `run.resumed` (causation `mac-9-2E97A807`) then `run.stopped` (`mac-11-18CA7B1F`) on run-1; nothing else in between; the run was left stopped as found.

VERDICT (lead, installed scenario): PASS. Pending: independent review; owner sign-off.

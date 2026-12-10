# Report T85

1. **Task**: T85, branch `task-T85`, attempt 2, Claude Sonnet 5.5, role apple-mac.
2. **Environment**: macOS 27.2 arm64, Xcode 27.2 `swiftc`. `swift build` fails in this sandbox (see item 6); I built with direct `swiftc`.
3. **What was built** (all under `apps/mac/Features/Academy/`):
   - `AcademyEngine.swift`: Mac mirror of the T83 engine (`crates/knobler-learn/src/academy`): same 7 concepts, keywords, three Hebrew depths citing the event id and text (inserted values wrapped in FSI/PDI at run time), Leitner review, mastery scoring (asked -1, unaided +1, exercise right +2 / wrong -2, mastered at 6), seven starter exercises, disposable-directory sandbox that is always removed.
   - `AcademyStore.swift`: `ObservableObject` store, JSON persistence (`~/Library/Application Support/Knobler/academy-progress.json`), event mapper from KCP history events (command / error / diff / decision), `explain(force:)`, learning-mode switch, exercises.
   - `AcademyFeatureModule.swift`: `AcademyFeatureModule.install(into:)` (replaces the planned `academy` slot), `AcademyFeatureView` (RTL; events list with "הסבר לי", depth picker, progress, review, exercises, learning-mode toggle) and a reusable `ExplainThisButton` for any command/error/decision row.
   - `AcademyCopy.swift`, `AcademyAcceptance.swift` (self-contained acceptance, same pattern as `SpecsAcceptance`).
4. **Acceptance** (exact commands, output saved in `evidence/T85/acceptance-output.txt`):
   ```sh
   T=$TMPDIR/sw; mkdir -p $T
   swiftc -parse-as-library -emit-module -emit-library -static -module-name KnoblerKit -o $T/libKnoblerKit.a -emit-module-path $T/KnoblerKit.swiftmodule $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift')
   swiftc -parse-as-library -emit-module -emit-library -static -module-name KnoblerMac -I $T -L $T -lKnoblerKit -o $T/libKnoblerMac.a -emit-module-path $T/KnoblerMac.swiftmodule $(find apps/mac/Features -name '*.swift')
   # probe main.swift: import KnoblerMac; MainActor.assumeIsolated { print(AcademyAcceptance.run().text) }
   swiftc -I $T -L $T -lKnoblerMac -lKnoblerKit -o $T/probe/run $T/probe/main.swift && $T/probe/run
   ```
   Verbatim result (abridged to deciding lines; full text in the evidence file): all 7 clauses `CLAUSE PASS`, `RESULT pass`.
   - "sandbox exercise completed in Hebrew": clause 2: `wrong=false right=true status=נכון. ההתקדמות נשמרה. sandboxLeftovers=0`. **pass** (headless; the UI path is unverified).
   - "progress persists": clause 3, a second store instance reads `completed=["git-readme"]`, git score and 4 explained event ids. **pass**.
   - ACA-01: clause 1 checks command, error, decision and diff events: each depth contains the event id, the event text, the kind label and Hebrew, and the three depths differ. **pass** (lesson text is generated locally, not by the daemon).
   - ACA-03: clauses 4-5: mastered concept gives no automatic explanation and no offer, but an explicit ask works; with learning off, no lesson, no offer, no review, exercises refused, data unchanged, and the switch persists. **pass** at model level; the view hides the teaching pane when off (`AcademyFeatureView.body`), **unverified visually**.
5. **Scope**: run `python3 scripts/plan.py scope T85` (not run by me; only Academy files and `evidence/T85/` were written).
6. **Sandbox limits**: `swift build --disable-sandbox` fails with `unable to write manifest ... XCBuildData ... Operation not permitted`, and `--build-system native` fails with an I/O error, as in T57. `@State` macros do not expand under bare `swiftc`, so view state lives in the store. Atomic file writes are denied under this sandbox, so `FileAcademyPersistence.save` falls back to a direct write when the atomic one fails.
7. **Not verified**: SwiftUI rendering and interaction, host-browser/Surface Kit check promised by T84 (I render natively, not via the Academy Surface Kit bundle), `swift test`, `xcodebuild`.

## Attempt 2: fixes for REVIEW.md defects 1-6 (all under `apps/mac/Features/Academy/`)
1. **Surface Kit**: `AcademyFeatureView` now mounts the T84/T96 Academy surface (`window.knoblerSurface.academy`) in a non-persistent, `file://`-only `WKWebView` (`AcademySurfaceView`), using `context.surfaceBundleURL` or `SurfaceBundleLocator`. Without a bundle it shows a notice and a native fallback in which every bidi control (FSI/PDI, event-supplied RLO) is stripped (`AcademyBidi.strip`). New `AcademyAcceptance.runSurface()` is the host-browser check: real WebKit, 3 tabs, depth switching, DOM free of bidi controls, hostile event cited. Result: `RESULT pass`.
2. **Errors**: submit errors map to distinct Hebrew messages (what happened / what was kept / what next) via `AcademyExerciseError.messageHebrew`; no longer reported as learning-off.
3. **Sandbox**: validates exercise id (`[A-Za-z0-9_-]+`) and file name (no `/`, `\\`, control chars, `.`, `..`, marker); refuses a root inside any `.git` ancestor (`.insideRepository`); writes a `.knobler-academy-sandbox` marker and removes only marked directories.
4. **Corrupt progress**: copied to `academy-progress.corrupt-<ts>-<uuid>.json` before fresh progress is written, with a Hebrew notice; if the backup fails the original is not overwritten (saves blocked).
5. **Hebrew UX**: Arabic commas replaced; LTR forced only on code/command blocks; event rows use first-strong direction; the answer field follows the RTL view.
6. **Events**: `add` dedupes by id and caps at 200; mapper uses the event's own `at` (ISO-8601) with the store clock as fallback.

Acceptance (full output in `evidence/T85/acceptance-output.txt`; built with the `swiftc` commands from attempt 1 plus `-swift-version 5`, driver calls `AcademyAcceptance.run()` then `runSurface()`): 10 `CLAUSE PASS` (original 7 plus: sandbox guards, corrupt backup + dedupe, bidi-free native fallback), then surface `RESULT pass`. App target typecheck exit 0. `plan.py scope T85`: `10 files changed, 0 out of scope`.
The acceptance sandbox root moves to `/private/tmp` when `TMPDIR` is inside a repository, as the new guard requires.

Still unverified: visual SwiftUI rendering, `swift build/test`, `xcodebuild` (lead runs the commands under Requests). Open requests are unchanged.

## Requests (outside my paths; lead or another task)
- `apps/mac/App` or `FeatureModuleRegistry.defaultRegistry()`: call `AcademyFeatureModule.install(into: registry)` (the default registry still shows `academy` as `planned(T84)`). Until then the module is not shown.
- Other modules (Terminal, Activity, Chat, History, Notify) need an `ExplainThisButton(store:event:)` on their rows for explain-this "on every command, error and decision"; today it is only in the Academy pane's event list. The store should be one shared instance (e.g. from the app runtime).
- Daemon bridge: `academy.*` KCP commands are not served yet; the Mac engine is a local mirror and should switch to the daemon (`academy.explain`, progress) when it lands, since the daemon owns state.
- Add `apps/mac/Tests/KnoblerMacTests/AcademyAcceptanceTests.swift` calling `AcademyAcceptance.run()` and asserting `passed`.
- Lead to run outside the sandbox: `swift test --package-path apps/mac` and `xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -derivedDataPath $TMPDIR/dd build` after `xcodegen generate --spec apps/mac/project.yml`.

## Attempt 3 — fix for REVIEW defect 1 (repository mutation)
- Change: `apps/mac/Features/Academy/AcademyEngine.swift` `AcademySandbox.run` checks the deepest existing ancestor (symlinks resolved) for a `.git` before `createDirectory`; throws `.insideRepository` without touching the repo.
- Test: `AcademyAcceptance` clause "sandbox refuses repositories…" now covers nested non-existent subdirs and a symlink into the repo, and asserts the repo listing is exactly `[".git"]`.
- Verified (swiftc build of KnoblerKit + KnoblerMac, driver calling `AcademyAcceptance.run()` and `runSurface()`): every `CLAUSE PASS`, `RESULT pass` twice.
- `swift build`/`swift test` and `xcodebuild`: unverified here (nested Seatbelt blocks SwiftPM); lead should run `swift test --package-path apps/mac` outside the sandbox.

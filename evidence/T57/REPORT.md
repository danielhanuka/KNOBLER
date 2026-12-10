# Report T57
1. Task T57, branch `task-T57`, base 5a3b48b, Claude Code / Sonnet 5.5.
2. Environment: macOS 27.2 (arm64), Xcode 27.2 swiftc. `swift build`/`swift test` FAIL inside this sandbox
   (`unable to write manifest ... XCBuildData ... Operation not permitted`, also with `--disable-sandbox` and a TMPDIR scratch path;
   `--build-system native` gives an `output-file-map.json` I/O error). So SwiftPM results are **unverified**.
   Substitute: plain `swiftc` (KnoblerKit emitted as a module, then `Features/**`, then `App/KnoblerApp.swift`).
3. Acceptance
   - "preset switch works": `swiftc ... -o harness main.swift Features/**/*.swift KnoblerKit.o && harness <dir>`; output in
     `evidence/T57/harness-output.txt` (ends `ALL PASS`): beginner hides terminal, professional shows it and fronts workspace,
     palette runs the preset switch. Result: pass (harness, not the SwiftUI UI; UI click-through unverified).
   - "quit and reopen restores panes, files, terminals and scroll positions": harness writes layout, module, workspace root, open files,
     active terminal and scroll positions, builds a second `LayoutModel` on the same file and compares: pass (state equal, each field checked).
     Corrupt file moved aside and recovered: pass. NOT verified: a real app quit/relaunch, the SwiftTerm scroll replay
     (`DaemonTerminalView.scroll(toFraction:)`, inside `#if canImport(SwiftTerm)`, never compiled here), and the editor's scroll position
     (web surface gives no scroll event; `ScrollKey.file` storage exists, nothing feeds it) — a gap, not claimed.
   - MAC-08 (palette): palette lists find-in-project, go-to-definition, stage hunk, review (harness check). The actions themselves are T54's
     `WorkspaceModel.perform`; the palette brings the workspace to front and hands the action over via `WorkspacePaletteRelay`. Not run on a real repo: unverified.
   - Type-check: `swiftc -typecheck` of all Features, App, and the new test file: no errors except the Swift Testing macro plugin missing from bare swiftc.
4. Fixtures: none.
5. Files: new `Features/Layout/{LayoutCopy,LayoutState,LayoutModel,CommandPalette}.swift`, `Tests/KnoblerMacTests/LayoutRestorationTests.swift`;
   changed `App/KnoblerApp.swift` (⇧⌘P, preset menu items, flush on quit), `Features/Shell/MainShellView.swift` (runtime.layout, palette sheet, sidebar filter/visibility),
   `Features/Registry/FeatureModuleRegistry.swift` (context.layout), `Features/Workspace/{WorkspaceModel,WorkspaceFeatureModule}.swift`,
   `Features/Terminal/{TerminalFeatureModule,TerminalScreenView,TerminalSessionModel}.swift`, `evidence/T57/*`.
6. Requests: none. `Data.write(.atomic)` and `FileManager.temporaryDirectory` are denied in the sandbox (Operation not permitted); worked around in code (rename), not circumvented.
   Lead must run outside the sandbox:
   `swift test --package-path apps/mac` and
   `xcodegen generate --spec apps/mac/project.yml && xcodebuild -scheme Knobler -destination 'platform=macOS' build`;
   then launch, press ⇧⌘P, pick the professional preset, open a file and terminal, scroll, quit, relaunch.
7. Risks: existing `TerminalPaneTests` were not compiled against the changed `TerminalPaneState` init and the new `TerminalScreen.scroll(toFraction:)` requirement (default provided); both behind SwiftTerm.

## Attempt 2 — fixes for REVIEW.md (FAIL)
- Defect 1: `DaemonTerminalView.scroll(toFraction:)` now calls public `terminalView.scroll(toPosition:)` (SwiftTerm 1.99.5 `AppleTerminalView.swift:5010`). Not recompiled against SwiftTerm this attempt: unverified.
- Defect 2: editor scroll is sampled every 0.5 s (`WorkspaceSurfaceHost.editorScrollTop`) into `ScrollKey.file` and re-applied after `openEditor` (`setEditorScrollTop`). Needs a real-app run: unverified.
- Defect 3: restore uses `ServiceEndpoint.resolve(...)`, awaits `host.load(page:)` before presenting the editor. Palette relay `try?` swallow and `.openReview` not changed: still open.
- Defect 4: palette presets, saved layouts, `go.*`, `workspace.*` and digit shortcuts now update both `LayoutModel` and `ManagerController`. Test tightened (no `||`).
- Defect 5: Up/Down arrows move palette selection; search folds through `HebrewBidi.normalizeForSearch` (niqqud query test added).
- Defect 6: `layout.save` gives numbered names (no overwrite); delete-layout palette entries; corruption notice banner in `MainShellView`. No rename text-input UI: still open.
- Defect 7: non-finite scroll ignored; corrupt backup name has a UUID suffix.
- Defect 8: temp dirs use `$TMPDIR`.
- Checks: `swiftc` emit-module of `Features/**` against KnoblerKit and `-typecheck` of `LayoutRestorationTests.swift`: no type errors (link step needs KnoblerKit, not run). `swift test` / `xcodebuild`: unverified (sandbox); lead runs the commands in item 6 above. `python3 scripts/plan.py scope T57`: `18 files changed, 0 out of scope`.

## Attempt 3 — fixes for REVIEW.md defects (appended)
Changed (all under apps/mac/Features):
- D1 `WorkspaceSurfaceHost.editorScrollTop/setEditorScrollTop`: use CodeMirror `scrollDOM` only when it overflows, else `document.scrollingElement`; `editorScrollTop` returns `Double?` (nil when no editor). `presentEditorAndWait` awaits `loadTask`. `LayoutModel.recordScroll` returns early when the value is unchanged (no publish, no disk write).
- D2 `WorkspaceFeatureViewModel.runPaletteAction`: awaits `restoreTask`, calls `presentReview()` for `.openReview`, reports `WorkspaceFailure` via new `WorkspaceModel.report` into the Hebrew status line. Both view call sites use it.
- D3 `MainShellView`: saved-layout name uses the lowest free index.
- D4 Terminal pane default endpoint and the folder picker use `ServiceEndpoint.resolve`.
- D5 (openFiles switcher UI) NOT done: non-blocking; `openFiles` is persisted but has no tab strip. Left for a follow-up.

Verification (swiftc direct builds; `swift test` / SwiftPM remain blocked by nested Seatbelt):
- `swiftc -typecheck` of apps/mac/Features against KnoblerKit+SwiftTerm: no errors.
- Reviewer probes rebuilt against the new code (probe and probe_e2e, with the relay probe changed to call `runPaletteAction`):
  `PASS webkit.editor_scroll_restored readBack=400`, `PASS adv.scroll.unchanged_no_churn publishCount=0`, `PASS adv.palette.save_delete_save_no_overwrite`, `PASS adv.workspace.restore_preserves_editor_scroll 350.0`, `PASS adv.workspace.palette_relay_race_and_error statusHebrew=החיפוש ריק.`, `PASS e2e.terminal.reopen_scroll`, all preset probes PASS.
- unverified: full `swift test`, interactive SwiftUI launch/quit/relaunch.

Lead must run outside the sandbox: `swift test --package-path apps/mac` and `xcodegen generate --spec apps/mac/project.yml && xcodebuild -scheme Knobler -destination 'platform=macOS' build`.

## Attempt 4 addendum (review defect 1)
- Change: `apps/mac/Features/Workspace/WorkspaceFeatureModule.swift` — `restoreSession` reopens all recorded open files (active last, missing ones removed via `recordClosedFile`); new `openFilePaths`, `switchToFile`, `closeFile`; tab strip in the detail view shows when more than one file is open.
- Command: `swiftc -typecheck -I <KnoblerKit module> -module-name KnoblerMac -parse-as-library $(find apps/mac/Features -name '*.swift')` → exit 0, no errors.
- unverified: the multi-file reopen probe and the interactive UI (not rerun here). `closeFile` has no UI button yet.
- Lead, outside the sandbox: `swift test --package-path apps/mac`; `xcodegen generate --spec apps/mac/project.yml && xcodebuild -scheme Knobler -destination 'platform=macOS' build`; launch, open two files, quit, relaunch and check both tabs return.

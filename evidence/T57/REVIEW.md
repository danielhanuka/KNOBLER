# Review T57 — OpenCode / GPT-6 Luna (implementer: claude:sonnet)

## 1. Rebuilt from task branch
- Revision: `914785dd1f6c849f1f57a9e9b8277d3f35a0c8b7` (`task-T57`).
- Environment: macOS 27.2.1, arm64, Swift 6.4.2, Xcode 27.2.
- Rebuilt all `apps/mac/Features/**/*.swift` into a fresh KnoblerMac module/library (dependencies from the existing SwiftTerm 1.99.5 and KnoblerKit build artifacts in the approved T57 temp directory):
  ```
  D="$HOME/Developer/KNOBLER/.knobler-dev/tmp/T57/t57-review4"
  DEP="$HOME/Developer/KNOBLER/.knobler-dev/tmp/T57/t57-review3"
  swiftc -emit-library -emit-module -enable-testing -module-name KnoblerMac -parse-as-library -I "$DEP" -emit-module-path "$D/KnoblerMac.swiftmodule" $(find apps/mac/Features -name '*.swift' -print | sort) "$DEP/KnoblerKit.o" "$DEP/SwiftTerm.o" -o "$D/libKnoblerMac.dylib"
  ```
  Result: exit 0. Only warnings: ineffective `@preconcurrency` conformance and deprecated `installTap` API.
- App target typecheck:
  ```
  swiftc -typecheck -parse-as-library -I "$D" -I "$DEP" -module-name KnoblerApp apps/mac/App/KnoblerApp.swift
  ```
  Result: exit 0, no output.
- `swift test --package-path apps/mac` was attempted and could not run due to the nested Seatbelt:
  ```
  error: 'mac': Invalid manifest (compiled with: [...])
  sandbox-exec: sandbox_apply: Operation not permitted
  ```
  This is a sandbox limitation, not a pass. The supervisor's `CHECKS.txt` likewise records that CI skipped apps/mac.

## 2. Task Accept rerun
- Clause: “preset switch works; quit and reopen restores panes, files, terminals and scroll positions.”
- Rebuilt and ran the preset/state probe against the newly rebuilt KnoblerMac library:
  ```
  swiftc -parse-as-library -I "$D" -I "$DEP" -L "$D" -Xlinker -rpath -Xlinker "$D" "$DEP/probe.swift" -lKnoblerMac -o "$D/probe"
  mkdir -p "$D/knobler-surface"
  cp "$HOME/Developer/KNOBLER/.knobler-dev/tmp/T57/knobler-surface/index.html" "$D/knobler-surface/index.html"
  TMPDIR="$D/" "$D/probe"
  ```
  Deciding output (verbatim):
  ```
  PASS preset.default.beginner
  PASS preset.switch.professional
  PASS preset.palette.syncs_controller :: before=chat controller=workspace layout=workspace
  PASS preset.switch.back.beginner :: controller=chat layout=chat
  PASS shortcut.persisted :: controller=diff layout=diff reopened=diff
  PASS reopen.state.equal
  PASS reopen.fields
  PASS swiftterm.scroll_to_fraction :: before=1.0 after=0.34946236559139787 canScroll=true
  PASS webkit.editor_scroll_restored :: set=400 readBack=Optional(400.0) metrics={"scrollDOM_scrollHeight":5482,"scrollDOM_clientHeight":5482,"scrollDOM_scrollTop":0,"doc_scrollHeight":5500,"doc_clientHeight":700,"doc_scrollTop":400}
  ```
  `reopen.fields` checks sidebar/pane selection, workspace root, both open file paths and active file, terminal ID, terminal/file scroll values, and saved layout after loading a new `LayoutModel` from disk.
- Adversarial end-to-end file/terminal reopen probe against a live `knoblerd` and the rebuilt library (temporary daemon data was put under `evidence/T57/.review-tmp` to keep its Unix socket path below the platform limit, then cleaned):
  ```
  swiftc -parse-as-library -I "$D" -I "$DEP" -L "$D" -Xlinker -rpath -Xlinker "$D" "$D/probe_e2e-multifile.swift" -lKnoblerMac -o "$D/probe_e2e-multifile"
  EVID="$PWD/evidence/T57/.review-tmp"
  mkdir -p "$EVID/knobler-surface"
  cp "$HOME/Developer/KNOBLER/.knobler-dev/tmp/T57/knobler-surface/index.html" "$EVID/knobler-surface/index.html"
  TMPDIR="$EVID/" "$D/probe_e2e-multifile"
  rm -rf "$EVID"
  ```
  Verbatim output:
  ```
  PASS e2e.terminal.reopen_scroll :: tid=pty-1 restoredTid=pty-1 saved=Optional(0.24299065420560748) beforeQuit=0.24299065420560748 afterReopen=0.24299065420560748
  PASS adv.workspace.palette_relay_race_and_error :: statusHebrew=החיפוש ריק.
  התוצאות הקודמות נשארו.
  מזינים טקסט לחיפוש.
  OBS multifile savedOpenFiles=["secondary.txt", "hello.txt"] restoredEditor=hello.txt tabs=["secondary.txt", "hello.txt"]
  PASS e2e.workspace.multifile_restore :: tabs=["secondary.txt", "hello.txt"] active=hello.txt
  PASS e2e.workspace.switch_secondary :: active=secondary.txt
  PASS adv.workspace.restore_preserves_editor_scroll :: savedBefore=350.0 scrollAfterRestoreAndPoll=Optional(350.0) openPath=hello.txt
  ```
  Result: **pass** for the task clause. Presets and state round-trip; the workspace restore reopens both files, the second is selectable, the terminal and editor restore their scroll position. This verified model/module restoration and real WKWebView/SwiftTerm behavior, not an interactive full-app quit/relaunch.

## 3. Scope
- Command: `python3 scripts/plan.py scope T57`
- Verbatim output: `19 files changed, 0 out of scope`
- `git status --short`:
  ```
   M evidence/T57/CHECKPOINT.md
   M evidence/T57/REVIEW.md
  ```
  No product-code changes by reviewer.

## 4. Adversarial probes
- Same rebuilt preset probe tested non-finite scroll values and two corrupt-state recoveries in the same second:
  ```
  PASS adv.nan.no_poison :: files=["before.swift", "after.swift"] scroll=nil
  PASS adv.corrupt.same_second :: stillThere=false backups=["layout-state.corrupt-1796821207-89B2BEC5.json", "layout-state.corrupt-1796821207-B2285A14.json"]
  PASS adv.scroll.unchanged_no_churn :: publishCount=0 rewritten=false
  ```
- The two-file reopen case was the targeted adversarial test for the previous review defect; both files restore as tabs and switching to the secondary file succeeds.

## 5. Defects
- None found against the task's own Accept clause.

## Open at requirement level
- MAC-08's separate real-repository search/palette-stage/go-to-definition acceptance was not part of this task's own Accept clause and was not repeated in this review attempt. Its broader language-diagnostics/UI coverage remains requirement-level.
- A full interactive SwiftUI app quit/relaunch was not possible here; component-level restore and live daemon/WebKit/SwiftTerm paths above passed. Lead should run outside this sandbox:
  `xcodegen generate --spec apps/mac/project.yml && xcodebuild -scheme Knobler -destination 'platform=macOS' build`
  then launch the app, switch presets, open two files and a terminal, scroll, quit and relaunch.

VERDICT: PASS

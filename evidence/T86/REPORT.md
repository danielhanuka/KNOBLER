# Report T86
1. **Task** T86, branch `task-T86`, base eed17a4, Claude Code Sonnet 5.5, role apple-ios.
2. **Environment**: macOS 27.2 arm64, Xcode 27.2 `swiftc`. `swift build` fails here: `You don't have permission to save the file "repositories" in the folder ".build"` and `sandbox-exec: sandbox_apply: Operation not permitted`. `@State` macros do not expand under bare `swiftc` (existing `PhoneRootView.swift` fails for this reason), so I built only the Academy files and kept view state in the store.
3. **Acceptance**
   - "lesson progress matches the Mac" (ACA-01 progress part):
     ```sh
     T=$TMPDIR/sw; mkdir -p $T/probe
     swiftc -swift-version 5 -parse-as-library -emit-module -emit-library -static -module-name KnoblerKit -o $T/libKnoblerKit.a -emit-module-path $T/KnoblerKit.swiftmodule $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift')
     swiftc -swift-version 5 -parse-as-library -emit-module -emit-library -static -module-name KnoblerPhone -I $T -L $T -lKnoblerKit -o $T/libKnoblerPhone.a -emit-module-path $T/KnoblerPhone.swiftmodule apps/ios/Features/Academy/*.swift
     # main.swift: import KnoblerPhone; let r = await AcademyAcceptance.run(); print(r.text)
     swiftc -swift-version 5 -I $T -L $T -lKnoblerPhone -lKnoblerKit -o $T/probe/run $T/probe/main.swift && $T/probe/run
     ```
     Output (full text in `evidence/T86/acceptance-output.txt`, sha256 62724381629fed6c9dac53e03f072277c4312f8a47a53b37d209601c30ccc1ab): six `CLAUSE PASS` lines, then `RESULT pass`. Deciding lines: `after sync phone == mac; git score=2, completed=["git-readme"], explained=["evt-cmd", "evt-dec"], pending=0`; `decoded git score=3 box=2, depth=practical ... round trip equal` (a Mac-format JSON file decodes on the phone).
     Result: **pass at model level**. The "Mac" in the test is a second `AcademyStore` running the same engine (`AcademyEngine.swift` is byte-identical to the Mac's, `evidence/T86/parity-diff.txt`), not the real Mac app or daemon: **unverified against a real Mac**.
   - ACA-01 "any event offers beginner, practical and advanced explanations citing the actual event": clause 1 covers command, error, decision and diff events: each depth contains the event id and text, is Hebrew, and the three differ. **pass** (lesson text is generated locally; the daemon does not serve `academy.*` yet).
   - Learning off hides all teaching and syncs to the Mac: clause 6, **pass** (model level).
   - iOS typecheck: `swiftc -typecheck -target arm64-apple-ios17.0 -sdk iphoneos` on all Academy files (with KnoblerKit module built for iOS): no errors. **pass**.
   - SwiftUI rendering, `swift test`, `xcodebuild`: **unverified** (sandbox).
   - Scope: `python3 scripts/plan.py scope T86` -> `0 files changed, 0 out of scope` (files untracked at that time).
4. **Fixture hashes**: none beyond the output hash above.
5. **Files** (all new, `apps/ios/Features/Academy/`): `AcademyEngine.swift` (Mac mirror, identical), `AcademyCopy.swift` (Mac copy plus two sync strings), `AcademyStore.swift` (Mac store plus operation journal, `applyMacSnapshot`, `acknowledge`, `apply(ops:)`), `AcademySync.swift` (ops, journal files, `AcademyProgressSource`, `sync`), `AcademyPhoneView.swift` (reading, review, exercises, sync button), `AcademyAcceptance.swift`. Evidence: `CHECKPOINT.md`, `REPORT.md`, `acceptance-output.txt`, `parity-diff.txt`.
6. **Requests** (outside my paths)
   - Wire `AcademyPhoneView(store:source:)` into `apps/ios/Features/Phone/PhoneRootView.swift` as a tab, feed `store.ingest(history)` from the controller and `ExplainThisButton`-style entry points from other tabs.
   - Daemon/contract: `academy.progress` (returns `AcademyProgress` JSON, same schema as `academy-progress.json`) and `academy.apply` (accepts `[AcademyOp]`, returns the count applied) so a real `AcademyProgressSource` can be written. Until then no transport exists and sync runs only in tests.
   - Mac (`apps/mac/Features/Academy`): add `AcademyOp` replay (`apply(ops:)`) so the Mac can receive phone work; today only the phone copy has it.
   - Add `apps/ios/Tests/KnoblerIOSTests/AcademyAcceptanceTests.swift` asserting `await AcademyAcceptance.run().passed`.
   - Surface Kit (T84/T96) is not embedded on the phone: the iOS target has no bundle or locator; native view used. Bundling the surface and a WKWebView host is a follow-up.
   - Lead outside the sandbox: `swift test --package-path apps/ios`, then `xcodegen generate --spec apps/ios/project.yml && xcodebuild -project apps/ios/KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS Simulator,name=iPhone 16' build`.
   - MEMORY: `@State` macros do not expand under bare swiftc in agent sandboxes; keep view state in the ObservableObject for sandbox-built modules.
7. **Open risks**: sync is conflict-free only for operations; settings (learning on/off, depth) are last-replayed-wins, not time-ordered across devices. Real-device and real-Mac parity unverified.

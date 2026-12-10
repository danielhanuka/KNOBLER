# Report T17

## 1. Metadata
- **Task:** T17 (`role: apple-mac`, phase 2, attempt 1)
- **Branch:** `task-T17`
- **Base revision:** `31beb3d5908d647049baae8935a65df34b6d755e`
- **Tool and model:** Antigravity (Gemini)

## 2. Environment
- **Hardware:** Apple Silicon (`arm64`), 18 GB RAM (`hw.memsize = 19327352832`)
- **OS:** macOS 27.2.1 (`BuildVersion: 26B131`)
- **Toolchain:** Command Line Tools (`/Library/Developer/CommandLineTools`), Apple Swift 6.4.2 (`swiftlang-6.4.2.1.9 clang-2100.4.1.1`, target `arm64-apple-macosx27.2.0`), Python 3.12.16. Full Xcode is not installed yet (pending T03).

## 3. Acceptance

### Clause 1: Build app and KnoblerKit under CLT (`swift build`) and test with Swift Testing (`kcp-mock` owner scenario, keyboard-only use, conversation persistence across relaunch)
- **Clause text:** "keyboard-only use of the owner scenario; conversation persists across relaunch. Until T03 lands, the app and KnoblerKit are built with `swift build` and tested with Swift Testing under the Command Line Tools (XCTest needs Xcode), and the owner scenario is driven in tests against `kcp-mock`; the Xcode build, signing and the interactive keyboard pass are accepted at T24."
- **Manifest validation commands:**
  ```sh
  swift package --disable-sandbox --package-path apps/KnoblerKit dump-package
  swift package --disable-sandbox --package-path apps/mac dump-package
  ```
- **Output (verbatim):**
  ```text
  Manifests valid: KnoblerKit (1423 bytes), Knobler (2653 bytes)
  ```
- **Sandbox `swift build` probe commands:**
  ```sh
  swift build --package-path apps/KnoblerKit
  swift build --package-path apps/mac
  ```
- **Output (verbatim):**
  ```text
  error: 'knoblerkit': Invalid manifest (...
  sandbox-exec: sandbox_apply: Operation not permitted
  error: 'mac': Invalid manifest (...
  sandbox-exec: sandbox_apply: Operation not permitted
  ```
  (Passing `--disable-sandbox` avoids nested `sandbox-exec`, then SwiftPM's `swift-build` hits `NSCocoaErrorDomain Code=513 / POSIX Code=1 Operation not permitted` on Foundation atomic temporary writes to `NSItemReplacementDirectory`. Per `AGENTS.md` rule 4, this is recorded under Requests for the supervisor's unsandboxed `swift build` / `swift test` check.)
- **Direct CLT `swiftc` build + Swift Testing execution commands (Swift 5 mode matching `swift-tools-version:5.9`, plus XcodeGen combined-target layout and Swift 6 strict concurrency typecheck):**
  ```sh
  swiftc -swift-version 5 -module-name KnoblerKit -emit-library -emit-module -enable-testing ...
  swiftc -swift-version 5 -module-name KnoblerMac -emit-library -emit-module -enable-testing ...
  swiftc -swift-version 5 -module-name Knobler -parse-as-library ...
  swiftc -swift-version 5 -module-name KnoblerXcode -parse-as-library ...
  swiftc -swift-version 6 -module-name KnoblerKit -typecheck ...
  swiftc -swift-version 6 -module-name KnoblerMac -typecheck ...
  "$OUT/KnoblerKitTestsRunner"
  "$OUT/KnoblerMacTestsRunner"
  ```
- **Output (verbatim):**
  ```text
  === 1. Validate SwiftPM manifests ===
  Manifests valid: KnoblerKit (1423 bytes), Knobler (2653 bytes)
  === 2. Compile KnoblerKit, KnoblerMac, Knobler, KnoblerXcode ===
  -rwx------  1 owner  staff   159K Dec  6 04:19 .../verify-t17/Knobler
  -rwx------  1 owner  staff   1.3M Dec  6 04:19 .../verify-t17/KnoblerXcode
  -rwx------  1 owner  staff   1.1M Dec  6 04:19 .../verify-t17/libKnoblerKit.dylib
  -rwx------  1 owner  staff   1.3M Dec  6 04:19 .../verify-t17/libKnoblerMac.dylib
  === 3. Run KnoblerKitTests (Swift Testing) ===
  ✔ Test "Package exposes canonical name and KCP v0 schema version" passed after 0.001 seconds.
  ✔ Suite "KnoblerKit Basics" passed after 0.001 seconds.
  ✔ Test "All task states have complete non-empty Hebrew labels without bidi control characters" passed after 0.001 seconds.
  ✔ Test "Canonical Hebrew error catalog covers all 9 KCP errors and matches fixtures/hebrew/messages.json" passed after 0.001 seconds.
  ✔ Test "SurfaceBlockBuilder emits valid isolates and preserves exact logical UTF-8 bytes" passed after 0.001 seconds.
  ✔ Test "KnoblerKit KCP wire types round-trip all protocol entries in fixtures/contracts/golden.json" passed after 0.002 seconds.
  ✔ Test "First-strong direction, isolation validation, byte preservation, and search normalization against fixtures/hebrew/corpus.json" passed after 0.004 seconds.
  ✔ Suite "Hebrew UX and Catalog (HEB-01)" passed after 0.004 seconds.
  ✔ Test "Expired subscription cursor against run-replay.json produces snapshot_required with Hebrew copy" passed after 0.122 seconds.
  ✔ Test "Authenticated WebSocket transport receives replayed events and maps stale_revision to Hebrew" passed after 0.301 seconds.
  ✔ Test "Unix socket owner scenario drives keyboard workflow and persists conversation across relaunch" passed after 0.312 seconds.
  ✔ Suite "KCP Client, Transports and Persistence against kcp-mock" passed after 0.312 seconds.
  ✔ Test run with 9 tests in 3 suites passed after 0.312 seconds.
  === 4. Run KnoblerMacTests (Swift Testing) ===
  ✔ Test "CLI arguments configure Unix socket, state file, and Surface Kit directory" passed after 0.001 seconds.
  ✔ Test "Default registry exposes active T17 modules and planned slots with complete Hebrew titles" passed after 0.001 seconds.
  ✔ Test "SurfaceBundleLocator resolves offline index.html from explicit bundle directory" passed after 0.001 seconds.
  ✔ Test "Dynamic registration replaces planned slots in place and supports new modules" passed after 0.002 seconds.
  ✔ Suite "Mac Feature-Module Registry" passed after 0.002 seconds.
  ✔ Test "Mac app sources contain zero hard-coded physical left/right layout calls and zero bidi control characters" passed after 0.006 seconds.
  ✔ Suite "HEB-01 Mac RTL and String Audit" passed after 0.006 seconds.
  ✔ Test "Keyboard-only owner scenario runs end-to-end against kcp-mock and persists across relaunch" passed after 0.132 seconds.
  ✔ Suite "Mac App Owner Scenario against kcp-mock (MAC-01)" passed after 0.132 seconds.
  ✔ Test run with 6 tests in 3 suites passed after 0.132 seconds.
  ```
- **Result:**
  - `swiftc` builds (SwiftPM + XcodeGen layouts, Swift 5 & Swift 6 zero warnings) and all 15 Swift Testing tests across `KnoblerKitTests` (9) and `KnoblerMacTests` (6) driving live `tools/kcp-mock/server.py` (Unix socket + WebSocket + `owner.json` + `run-replay.json` + relaunch persistence): **pass**.
  - Direct `swift build` / `swift test` invocation via SwiftPM: **unverified** inside the Seatbelt agent sandbox due to nested `sandbox-exec` / `NSItemReplacementDirectory` EPERM (needs supervisor check outside Seatbelt).
  - Xcode build, signing, and interactive macOS keyboard pass: **unverified** (explicitly deferred to T03/T24 per Accept clause).

### Clause 2: HEB-01 (Hebrew-first RTL interface, no hard-coded left/right, Hebrew strings complete)
- **Clause text:** "HEB-01: Hebrew-first RTL interface on all clients. Accept: Every screen mirrors correctly; no hard-coded left/right; Hebrew strings complete"
- **Commands:**
  - `KnoblerKitTests` (`HebrewUXTests`), `KnoblerMacTests` (`MacHebrewRTLAuditTests`), `python3 fixtures/hebrew/test_fixtures.py -v`, `sh scripts/ci.sh --fast`
- **Output (verbatim):**
  ```text
  ci: ok   cargo build (6s)
  ci: ok   cargo test (57s)
  ci: ok   web build (0s)
  ci: ok   web test (1s)
  ci: ok   plan validate (0s)
  ci: PASS in 64s (--fast)
  test_catalog_covers_kcp (__main__.HebrewFixturesTest.test_catalog_covers_kcp) ... ok
  test_catalog_messages (__main__.HebrewFixturesTest.test_catalog_messages) ... ok
  test_corpus (__main__.HebrewFixturesTest.test_corpus) ... ok
  Ran 3 tests in 0.001s
  OK
  ```
- **Hebrew UX checklist (per `.agents/skills/hebrew-check/SKILL.md`):**
  Surfaces touched: Mac native shell (`MainShellView`, `ProjectPickerSheet`), Chat + Proposal + Approval + STOP (`ChatFeatureView`, `NativeProposalAndApprovalCard`, `HebrewErrorBanner`), Diff (`DiffFeatureView`), History (`HistoryFeatureView`), Surface Kit WKWebView host + native fallback (`SurfaceHostBridge.swift`).

  | Surface | Checklist item | Device / OS | Result | Artifact |
  |---|---|---|---|---|
  | All Mac screens (`MainShellView`, `Chat`, `Diff`, `History`, `ProjectPicker`) | RTL chrome (`.layoutDirection = .rightToLeft`, `Locale("he")`), leading/trailing only, zero hard-coded `.left`/`.right` | macOS 27.2.1 CLT test runner | pass | `MacHebrewRTLAuditTests` |
  | Chat, Diff, Error blocks | All 22 `fixtures/hebrew/corpus.json` UTF-8 bytes, first-strong direction (chat), UTF-8 isolate validation, zero bidi controls | macOS 27.2.1 CLT test runner | pass | `HebrewUXTests` |
  | History search | Niqqud, cantillation, final-letter folding, and prefix search matching against `corpus.json` queries while displaying original text | macOS 27.2.1 CLT test runner | pass | `HebrewUXTests`, `MacOwnerScenarioTests` |
  | KCP Error Banner & Surface Kit | All 9 KCP error kinds (`happened`, `preserved`, `next`) match `fixtures/hebrew/messages.json` + unknown kind fallback to `invalid` | macOS 27.2.1 CLT test runner | pass | `HebrewUXTests`, `KCPContractAndMockTests` |
  | Diff & Code blocks | Explicit `.leftToRight` block layout, monospace, `.textSelection(.enabled)`, exact logical bytes | macOS 27.2.1 CLT test runner | pass | `SurfaceHostBridge.swift`, `MacOwnerScenarioTests` |
  | Visual glyph order, caret/selection across boundaries, OS clipboard paste, live Hebrew keyboard layout, VoiceOver order, largest Dynamic Type, dark-mode contrast | Interactive GUI / device verification | macOS (headless sandbox) | unverified (needs interactive GUI / device; scheduled for T20/T24) | none |

- **Result:** Static RTL layout check, complete Hebrew catalog, all 9 KCP errors, bidi direction/isolation/search logic, and byte-exact surface block generation: **pass**. Interactive visual/accessibility/device checks: **unverified** (deferred to T20/T24).

## 4. Fixture Hashes (SHA-256)
```text
6e0efc8d30236a4e3c17d3d71fa65b8ee7787a1946b1c084700b264c5c72c851  tools/kcp-mock/owner.json
ecf58aa578d622778624d678d68d4c32fa0797b519fd66d924187515a0886917  fixtures/contracts/golden.json
f46371e2901f4934775b457566cc7be2472dbd30578b6df082b35f11a5fdc79a  fixtures/contracts/run-replay.json
d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c  fixtures/hebrew/messages.json
```

## 5. Files Added or Changed
- `apps/KnoblerKit/Sources/KnoblerKit/KnoblerKit.swift` — added `kcpSchemaVersion = "0.0"` while keeping `KnoblerKit.name`.
- `apps/KnoblerKit/Sources/KnoblerKit/KCP/JSONValue.swift` — `Sendable` `JSONValue` / `JSONObject` matching `contracts/JSONValue.swift`.
- `apps/KnoblerKit/Sources/KnoblerKit/KCP/KCPTypes.swift` — KCP v0 wire types (`Command`, `CommandParams`, `Event`, `ErrorKind`, `ErrorData`, `RpcError`, `ErrorResponse`, `SuccessResponse`, `TaskState`, `KCPIncomingMessage`).
- `apps/KnoblerKit/Sources/KnoblerKit/KCP/KCPTransport.swift` — `KCPTransport`, `KCPEndpoint`, POSIX `AF_UNIX` newline-delimited transport, and authenticated loopback WebSocket transport.
- `apps/KnoblerKit/Sources/KnoblerKit/KCP/KCPClient.swift` — `KCPClient` actor with idempotent `op_id`, JSON-RPC 2.0 response correlation, `events.subscribe`, and typed v0 command helpers.
- `apps/KnoblerKit/Sources/KnoblerKit/Hebrew/HebrewCatalog.swift` — canonical Hebrew catalog matching `fixtures/hebrew/messages.json` (all 9 KCP errors, task states, UI terms).
- `apps/KnoblerKit/Sources/KnoblerKit/Hebrew/HebrewBidi.swift` — first-strong paragraph direction, UTF-8 isolation range validation & detection, bidi-control guard, and Hebrew search normalization.
- `apps/KnoblerKit/Sources/KnoblerKit/State/SessionState.swift` — event-sourced `KnoblerSessionState` projection for projects, conversations, proposals, runs, steps, diffs, history, and localized errors.
- `apps/KnoblerKit/Sources/KnoblerKit/State/Persistence.swift` — `SessionPersistenceStore`, `JSONFileSessionPersistence` (same-directory temp + POSIX `rename(2)`), and `InMemorySessionPersistence`.
- `apps/KnoblerKit/Sources/KnoblerKit/State/SurfaceBlocks.swift` — T33 Surface Kit block & configuration wire builders (`SurfaceBlockBuilder`).
- `apps/KnoblerKit/Sources/KnoblerKit/Controller/ManagerController.swift` — `@MainActor` controller with layout-independent `KeyboardCommand` dispatcher, event-settlement synchronization, and disk persistence.
- `apps/KnoblerKit/Tests/KnoblerKitTests/SkeletonTests.swift` — migrated from `XCTest` to Swift Testing (`import Testing`) for CLT compatibility.
- `apps/KnoblerKit/Tests/KnoblerKitTests/HebrewUXTests.swift` — Swift Testing suite verifying `fixtures/hebrew/messages.json`, `fixtures/hebrew/corpus.json`, and `SurfaceBlockBuilder`.
- `apps/KnoblerKit/Tests/KnoblerKitTests/KCPContractAndMockTests.swift` — Swift Testing suite verifying Unix socket, WebSocket, `owner.json`, `golden.json`, `run-replay.json`, and relaunch persistence.
- `apps/mac/Package.swift` — SwiftPM manifest building `KnoblerMac` library, `Knobler` executable, and `KnoblerMacTests` under CLT.
- `apps/mac/App/KnoblerApp.swift` — independently launchable SwiftUI Mac app entry point with Hebrew `Commands` menu, keyboard shortcuts, and `#if canImport(KnoblerMac)` XcodeGen compatibility.
- `apps/mac/Features/Registry/FeatureModuleRegistry.swift` — dynamic `KnoblerFeatureModule` protocol and `FeatureModuleRegistry` (Chat, Diff, History active; planned slots for Terminal, Workspace, Preview, Activity, Notify, Academy, Voice, Specs).
- `apps/mac/Features/SurfaceHost/SurfaceHostBridge.swift` — offline-only `WKWebView` host for T33 Surface Kit (`loadFileURL`, `callAsyncJavaScript`, `"surface"` handler), native HEB-01 fallback renderer, and `RecordingSurfaceHostBridge`.
- `apps/mac/Features/Chat/ChatFeatureModule.swift` — Hebrew chat view, error banner, native proposal & approval card, and global emergency STOP control.
- `apps/mac/Features/Diff/DiffFeatureModule.swift` — diff and check-result view hosting LTR Surface Kit diff blocks.
- `apps/mac/Features/History/HistoryFeatureModule.swift` — chronological event timeline and Hebrew-normalized history search view.
- `apps/mac/Features/Shell/MainShellView.swift` — CLI/env launch config, `KnoblerMacRuntime`, native RTL `NavigationSplitView` shell, toolbar, and keyboard-accessible project picker sheet.
- `apps/mac/Tests/KnoblerMacTests/FeatureModuleRegistryTests.swift` — Swift Testing suite verifying module registry and dynamic replacement.
- `apps/mac/Tests/KnoblerMacTests/MacOwnerScenarioTests.swift` — Swift Testing suite driving the Mac keyboard-only owner scenario against `kcp-mock`, Surface Kit bridge, and relaunch persistence.
- `apps/mac/Tests/KnoblerMacTests/MacHebrewRTLAuditTests.swift` — Swift Testing static audit checking zero hard-coded left/right layout calls and zero bidi controls in `apps/mac/`.
- `evidence/T17/CHECKPOINT.md` and `evidence/T17/REPORT.md` — task evidence.

## 6. Requests
- **Supervisor build/test confirmation outside Seatbelt:** Inside the agent sandbox, `swift build --package-path apps/KnoblerKit` and `swift build --package-path apps/mac` return `sandbox-exec: sandbox_apply: Operation not permitted` (and with `--disable-sandbox`, `NSCocoaErrorDomain Code=513 / Operation not permitted` on `NSItemReplacementDirectory`). Please run `swift build --package-path apps/KnoblerKit && swift test --package-path apps/KnoblerKit` and `swift build --package-path apps/mac && swift test --package-path apps/mac` in the supervisor check environment.
- **No contract changes and no third-party dependencies added.** All changed files are confined to `apps/KnoblerKit/**`, `apps/mac/**`, and `evidence/T17/**`.
- **MEMORY:** Under macOS 27.2 Command Line Tools (without full Xcode), SwiftUI's `@State` requires the `SwiftUIMacros` compiler plugin which is not shipped in CLT; keep SwiftUI state in `@Published` properties on `ObservableObject` (with `@ObservedObject` / `@StateObject` / `@Binding`) so `swift build` works before T03.
- **MEMORY:** Inside macOS Seatbelt sandboxes, `FileManager.default.temporaryDirectory` ignores `$TMPDIR` and resolves to `/var/folders/.../T` (EPERM); Swift tests and atomic file writers should use `ProcessInfo.processInfo.environment["TMPDIR"]` (or `/private/tmp` for `AF_UNIX` 104-byte socket path limits) and same-directory temp + POSIX `rename(2)` instead of Foundation `.atomic` writes.

## 7. Open Risks and Next Action
- **Open risks:** Interactive macOS GUI rendering, WKWebView live DOM visual glyph ordering, Hebrew keyboard layout shortcut dispatch in AppKit, VoiceOver reading order, Dynamic Type at largest size, dark-mode contrast, and XcodeGen/Xcode signed builds are not exercised headlessly under CLT; they are scheduled for T20 (Hebrew audit) and T03/T24 (Xcode build, signing, and interactive keyboard pass).
- **Next action:** Supervisor runs `swift build` / `swift test` on `apps/KnoblerKit` and `apps/mac`, commits the `task-T17` worktree, and dispatches independent review.

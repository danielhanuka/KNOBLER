BLOCKED: T72 cannot wire the sync root into the shipped iOS app within its assigned paths. The lead must authorize or apply the entry-point change below and run the build and device checks outside the task sandbox.

# Report T72

1. iOS offline sync, branch `task-T72`, base `eed17a4270257cac4f7dc6716f7488e9486c42ad`, Codex GPT-6.
2. arm64 macOS 27.2.1 (26B131), Apple Swift 6.4.2, Xcode 27.2 toolchain, XcodeGen 2.46.0. No phone or simulator was used.
3. Acceptance

### Offline draft is accepted or rejected with reason

Drafts are stored per pairing and project with the original plan ID and revision. A newer confirmed revision rejects a stale draft locally. Otherwise the command includes the original revision so the daemon can reject a concurrent change. A refusal or missing reply retains the text. A durable in-flight marker prevents replay after an interruption.

Run these commands from the repository root:

```sh
swift build --package-path apps/ios
swift test --package-path apps/ios
```

Both hit these errors:

```text
error: You don’t have permission to save the file “repositories” in the folder “.build”.
sandbox-exec: sandbox_apply: Operation not permitted
```

Direct store and probe type-check passed. The executable probe's persistence step was blocked. A standalone Foundation write with the same atomic option reproduced this error:

```text
Error Domain=NSCocoaErrorDomain Code=513 "You don’t have permission to save the file “state.json” in the folder “knobler-t72-probe-io”."
NSUnderlyingError: Error Domain=NSPOSIXErrorDomain Code=1 "Operation not permitted"
```

To rerun the store probe outside the task sandbox, from the repository root:

```sh
build_dir="$(mktemp -d /tmp/knobler-t72.XXXXXX)"
swiftc -emit-module -emit-library -module-name KnoblerKit -target arm64-apple-macosx14.0 -o "$build_dir/libKnoblerKit.dylib" $(rg --files apps/KnoblerKit/Sources -g '*.swift') &&
swiftc -target arm64-apple-macosx14.0 -I "$build_dir" -L "$build_dir" -lKnoblerKit -Xlinker -rpath -Xlinker "$build_dir" -o "$build_dir/sync-probe" apps/ios/Features/Sync/OfflineSyncStore.swift evidence/T72/SyncProbe.swift &&
"$build_dir/sync-probe"
```

Result: **unverified**. The probe contains assertions for acceptance with the original revision, local stale rejection, authorization refusal, exact draft bytes, relaunch recovery and suppression of replay. The production paired method allowlist in `crates/knoblerd/src/phone.rs` currently denies `conversation.send`. Once the entry point is wired, the expected production behavior for a matching paired draft is a Hebrew authorization refusal with the text preserved.

### UI shows last confirmed state and age

```sh
swiftc -frontend -parse apps/ios/Features/Sync/*.swift
python3 fixtures/hebrew/test_fixtures.py -v
```

The parser returned zero with no output. Fixture check:

```text
test_catalog_covers_kcp (__main__.HebrewFixturesTest.test_catalog_covers_kcp) ... ok
test_catalog_messages (__main__.HebrewFixturesTest.test_catalog_messages) ... ok
test_corpus (__main__.HebrewFixturesTest.test_corpus) ... ok
```

Direct full feature type-check hit the nested sandbox denial and SwiftUI reported `external macro implementation type 'SwiftUIMacros.StateMacro' could not be found for macro 'State()'`.

Result: **unverified**. The view shows the persisted revision, available run state, and elapsed age. The Hebrew copy lists sleep, power off and network loss as possible causes of an unavailable Mac. Replaying the same sequence leaves the cached confirmation time unchanged. The scene lifecycle disconnects on background and reconnects when active.

Lead build after wiring the entry point, from the worktree root and outside the task sandbox:

```sh
cd apps/ios
xcodegen generate
xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```

On a paired iPhone, receive a confirmed run status, put the Mac to sleep or disconnect the phone, then open the draft sheet. Verify that the revision and run state stay fixed while the age increases. Save a Hebrew/Latin draft, background and relaunch the app, reconnect, and verify that the text survives and the reason is shown. Repeat with a Mac-side change to the tracked plan revision. Confirm that restoring the connection after backgrounding still permits the existing phone commands.

| Surface | Fixture / checklist | Device | Result |
| --- | --- | --- | --- |
| Draft editor | corpus.json logical text, mixed RTL/LTR visual order, caret/selection, clipboard bytes | iPhone | unverified (needs device) |
| Draft editor | Keyboard-only Hebrew input and paste | iPhone | unverified (needs device) |
| Draft sheet | VoiceOver order, largest Dynamic Type, dark mode contrast | iPhone | unverified (needs device) |
| Age and revision | Hebrew locale, direction of digits, age growth through reconnect | iPhone | unverified (needs device) |
| Draft outcome | messages.json catalog and preserved text in the refusal UI | iPhone | unverified (needs device) |

4. Fixture hashes
   - `corpus.json`: `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3`
   - `messages.json`: `dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c`
5. Files
   - `OfflineSyncStore.swift` persists drafts and confirmed state and applies revision and outcome rules.
   - `OfflineSyncView.swift` renders Hebrew status, age, draft editor and outcomes.
   - `OfflinePhoneRootView.swift` hosts the sync sheet alongside the existing phone tabs and manages scene lifecycle.
   - `SyncProbe.swift` contains standalone store acceptance assertions.
   - `CHECKPOINT.md` records outcomes and the next steps.
6. Requests
   - In `apps/ios/App/KnoblerApp.swift`, replace `PhoneRootView(runtime: runtime)` with `OfflinePhoneRootView(runtime: runtime)`. This entry point is outside the task write scope.
   - The task sandbox denied SwiftPM manifest/plugin sandbox creation and Foundation atomic replacement. Rerun the specified checks outside the sandbox.
7. Lead review should decide whether successful submission of conversation drafts is desired for paired phones. That requires a separate decision about paired RPC authorization. The existing allowlist is sufficient to exercise the explicit refusal path.

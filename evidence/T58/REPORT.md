# Report T58

1. Task T58 (Attempt 5), branch `task-T58`, base revision `ee297b0214e0c843a543a834e5fb5d045848cfa5` (fixes uncommitted in worktree), tool Antigravity, model Gemini 4 Neon (High).

2. Environment:
   - Hardware / OS: `arm64`, macOS `27.2.1` (`26B131`)
   - Swift: `swift-driver version: 1.168.6 Apple Swift version 6.4.2 (swiftlang-6.4.2.1.9 clang-2100.4.1.1)`, target `arm64-apple-macosx14.0` (host `arm64-apple-macosx27.2.0`)
   - Xcode: `Xcode 27.2` (`27B52`), SDK `MacOSX27.2.sdk`
   - XcodeGen: `2.46.0`

3. Acceptance:

### Clause A (MAC-09) — "owner and agent edit the same plan with tracked changes"

- Exact commands:

```bash
SDK="$(xcrun --sdk macosx --show-sdk-path)"
OUT="/tmp/t58-swiftc"
rm -rf "$OUT" && mkdir -p "$OUT/cache"
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -I "$OUT" -L "$OUT" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -module-name KnoblerKit -emit-library -emit-module -enable-testing \
  -emit-module-path "$OUT/KnoblerKit.swiftmodule" -o "$OUT/libKnoblerKit.dylib" \
  $(find apps/KnoblerKit/Sources/KnoblerKit -name "*.swift" | sort)
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -I "$OUT" -L "$OUT" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -module-name KnoblerMac -emit-library -emit-module -enable-testing \
  -emit-module-path "$OUT/KnoblerMac.swiftmodule" -o "$OUT/libKnoblerMac.dylib" \
  $(find apps/mac/Features -name "*.swift" | sort) -lKnoblerKit
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -I "$OUT" -L "$OUT" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -parse-as-library -module-name Knobler -typecheck \
  $(find apps/mac/App -name "*.swift" | sort)
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -I "$OUT" -L "$OUT" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -parse-as-library -module-name T58Harness -o "$OUT/T58Harness" \
  evidence/T58/harness/Sources/main.swift -lKnoblerMac -lKnoblerKit
DYLD_LIBRARY_PATH="/tmp/t58-swiftc" /tmp/t58-swiftc/T58Harness | tee evidence/T58/acceptance.log
```

- Output, verbatim (Specs section of `evidence/T58/acceptance.log`, exit 0):

```
T58 specs acceptance (MAC-09)
CLAUSE PASS: registry install replaces the planned specs slot
installed in place shortcut 8
CLAUSE PASS: owner and agent edit the same plan with tracked changes
owner=insertion agent=replacement working="# תוכנית הערה: בדיקה⏎⏎שלב ראשון: בניית הסביבה.⏎"
CLAUSE PASS: inline review shows inserted and deleted runs in document order
deleted=1 inserted=1
CLAUSE PASS: accept folds a change in; reject leaves the base untouched
rejected=agent accepted=owner held_retry=admitted_and_stale_surfaced all=true
CLAUSE PASS: mermaid fence is detected and prose stays byte-exact
blocks=3 mermaid=1 nested=1 surface_blocks=4
CLAUSE PASS: word diff and UTF-8 / bidi guards protect document bytes
edits=1 guards=ok
CLAUSE PASS: plan.revise payload carries document_id, base_revision, markdown and changes
author=owner kind=insertion doc=spec-1
CLAUSE PASS: Hebrew chrome has no bidi controls
46 strings
CLAUSE PASS: view and dictation bar construct and dictate into spec editor at caret
view+dictation ok
RESULT pass
```

- Result: **pass** — `SpecCoEditor` and `SpecWorkspaceStore` track owner and agent edits against the same plan revision (`plan.revised` ingestion is idempotent by `seq` and validates bidi controls before creating documents), surface `inlineSegments()` / `SpecsFeatureView.inlineReview`, retry held overlapping agent edits on resolve while surfacing stale/admitted outcomes, split prose/Mermaid/non-Mermaid `.code` fences including nested 4-backtick and `~~~` fences, and integrate `CaretTextEditor` + `DictationBar` into `SpecsFeatureView`.

### Clause B (MAC-10) — "dictated Hebrew with English terms lands at the caret and is confirmed before sending"

- Exact command: same `T58Harness` run above.
- Output, verbatim (Voice section of `evidence/T58/acceptance.log`, exit 0):

```
T58 voice acceptance (MAC-10)
CLAUSE PASS: registry install replaces the planned voice slot
installed in place shortcut 9
CLAUSE PASS: dictated Hebrew with English terms lands at the caret
caret=79 inserted="בדיקת ה-API על שרת web" scalar_snap=ok
CLAUSE PASS: dictation is confirmed before sending and rejects bidi controls
refused-then-sent sent="הסטטוס: עדכון סטטוס ל-done" bidi_rejected=ok
CLAUSE PASS: cancel discards the transcript, stops the engine, and inserts nothing
cancelled stopCount=1
CLAUSE PASS: scripted engine feeds the session to pending confirmation
pending="מחברים את ה-API ל-daemon"
CLAUSE PASS: English terms are isolated without touching bytes
plain_ranges=2 mixed_ranges=3
CLAUSE PASS: Hebrew chrome has no bidi controls
34 strings
CLAUSE PASS: view and targets construct cleanly and send preserves draft on failure
view ok default=AppleSpeechRecognizer draft_preserved=true
RESULT pass

T58 harness RESULT pass
```

- Result: **pass** — `VoiceFeatureViewModel` defaults to `AppleSpeechRecognizer`, observes `DictationSession` changes, requests Speech/Microphone permissions, dispatches recognizer callbacks on `@MainActor`, stops the engine on stop/cancel, isolates plain English terms (`API`, `web`, `daemon`) alongside versioned tokens, snaps mid-scalar UTF-8 offsets cleanly without `U+FFFD`, rejects bidi control characters without fallback, inserts confirmed transcripts at the `CaretTextEditor` caret for both chat and editor targets, and sends via `controller.perform(.sendDraftMessage)` without wiping the draft on error.

### Hebrew UX checklist (HEB-01..HEB-10)

- Static RTL/bidi scan across all 14 Swift files in `apps/mac/Features/Specs/` and `apps/mac/Features/Voice/`:

```
checked_files=14 violations=0
RTL_AUDIT_CHECK_DONE
```

- Surfaces touched: `SpecsFeatureView`, `VoiceFeatureView`, `DictationBar`, `CaretTextEditor`, `SpecsCopy`, `VoiceCopy`.
- Chrome & error strings (`SpecsCopy.audited` = 46 strings; `VoiceCopy.audited` = 34 strings): **pass** (all non-empty, zero bidi control characters, three-part Hebrew errors).
- Bidi control rejection & byte preservation (`SpecUTF8`, `DictationSession.receiveTranscript`, `DictationSession.insert`, `SpecDocumentParser`): **pass**.
- Fence direction (`SpecsFeatureView.previewBlocks(for:)`): **pass** (non-Mermaid fences emit `.code` LTR; Mermaid fences emit `.markdown` with LTR first-strong char).
- Physical device checks (live `he-IL` microphone dictation with `SFSpeechRecognizer`, WKWebView Mermaid visual rendering, VoiceOver reading order, Dynamic Type at largest size, dark mode contrast, copy/paste clipboard SHA-256 round-trip in running app): **unverified (needs device / outside sandbox)**.

### Build and Scope Verification

- `swift build --package-path apps/mac --scratch-path /tmp/t58-spm-scratch`: **unverified inside sandbox** (`sandbox-exec: sandbox_apply: Operation not permitted` compiling `Package.swift` manifest).
- Direct `swiftc` build of `KnoblerKit`, full `KnoblerMac`, `Knobler` app typecheck, and `T58Harness`: **pass** (exit 0, zero warnings/errors).
- `python3 scripts/plan.py scope T58`: `20 files changed, 0 out of scope` (**pass**).
- Exact commands the lead must run **outside the sandbox**:

```bash
xcodegen generate --quiet --spec apps/mac/project.yml && \
xcodebuild -quiet -project apps/mac/Knobler.xcodeproj -scheme Knobler \
  -destination "platform=macOS" -derivedDataPath "$PWD/apps/mac/.build/xcode" \
  CODE_SIGNING_ALLOWED=NO build
```

and for the SwiftPM package and test suite:

```bash
swift build --package-path apps/mac && swift test --package-path apps/mac
```

4. Fixture hashes: none (in-process Swift string literals; no external fixture files modified or read).

5. Files added or changed:
   - `apps/mac/Features/Specs/SpecsCopy.swift` — Hebrew chrome and three-part error copy for specs/plans.
   - `apps/mac/Features/Specs/SpecDocument.swift` — author/range/change types, byte-exact `SpecDocumentParser` with variable-length fences (`>= 3` backticks/tildes), and `SpecUTF8` guards.
   - `apps/mac/Features/Specs/SpecCoEditingModel.swift` — `SpecDiff`, `SpecCoEditor` tracked changes, `inlineSegments()`, and `reviseChanges(documentID:)`.
   - `apps/mac/Features/Specs/SpecDaemon.swift` — `SpecDaemonClient.revise` sending `plan.revise`.
   - `apps/mac/Features/Specs/SpecWorkspaceStore.swift` — workspace store with `plan.revised` ingestion, held-revision retry surfacing, and bidi validation.
   - `apps/mac/Features/Specs/SpecsFeatureModule.swift` — `SpecsFeatureModule` + `SpecsFeatureView` with `CaretTextEditor`, `DictationBar`, `previewBlocks(for:)`, and inline review.
   - `apps/mac/Features/Specs/SpecsAcceptance.swift` — MAC-09 acceptance clauses including held-revision retry and nested-fence regressions.
   - `apps/mac/Features/Voice/VoiceCopy.swift` — Hebrew chrome and three-part error copy (including `daemonMissing`, `chatDraft`, `editorDraft`, `VoiceFailure.from`).
   - `apps/mac/Features/Voice/DictationEngine.swift` — `DictationEngine` protocol, `ScriptedDictationEngine`, `AppleSpeechRecognizer` (Speech+Audio authorization, `@MainActor` dispatch), and `DictationTranscriptProcessor`.
   - `apps/mac/Features/Voice/DictationSession.swift` — `@MainActor` `DictationSession`, strict bidi rejection, UTF-8 scalar boundary snapping, and UTF-16 `NSRange` caret insertion.
   - `apps/mac/Features/Voice/CaretTextEditor.swift` — `NSViewRepresentable` `NSTextView` exposing live `NSRange` caret/selection without `.left`/`.right` layout calls.
   - `apps/mac/Features/Voice/DictationBar.swift` — reusable dictation confirmation bar using `@StateObject` (avoids `@State` macro sandbox issues under `swiftc`).
   - `apps/mac/Features/Voice/VoiceFeatureModule.swift` — `VoiceFeatureModule`, `VoiceFeatureViewModel` (defaults to `AppleSpeechRecognizer`), and `VoiceFeatureView` with target composers.
   - `apps/mac/Features/Voice/VoiceAcceptance.swift` — MAC-10 acceptance clauses and adversarial regressions.
   - `evidence/T58/harness/Package.swift` — SwiftPM harness package.
   - `evidence/T58/harness/Sources/main.swift` — async harness entry point running `SpecsAcceptance` and `VoiceAcceptance`.
   - `evidence/T58/acceptance.log` — verbatim `T58Harness` output.
   - `evidence/T58/CHECKPOINT.md` — updated attempt 5 checkpoint.
   - `evidence/T58/REPORT.md` — this report.

6. Requests:
   - Wire `SpecsFeatureModule.install(into:)` and `VoiceFeatureModule.install(into:)` into `FeatureModuleRegistry.defaultRegistry()` (outside T58 write paths; tracked by T95).
   - Define daemon-side `plan.revise` / `plan.revised` schema semantics in KCP / daemon (outside T58 write paths).
   - `Operation not permitted`: `swift build` hits nested `sandbox-exec: sandbox_apply: Operation not permitted` compiling `Package.swift`; worked around using direct `swiftc` builds into `/tmp/t58-swiftc` and avoided `@State` macro in `DictationBar.swift` so `SwiftUIMacros.StateMacro` does not invoke nested `sandbox-exec` under `swiftc`.
   - MEMORY: Under macOS seatbelt sandboxes, SwiftUI `@State` triggers `SwiftUIMacros.StateMacro` via `swift-plugin-server`, which fails with `sandbox-exec: sandbox_apply: Operation not permitted`; use `@StateObject` with a small `ObservableObject` wrapper when `swiftc` must compile UI views inside the seatbelt.

7. Open risks and the next action:
   - Live `he-IL` speech recognition, microphone permission prompts, WKWebView visual Mermaid rendering, VoiceOver, Dynamic Type, and dark mode contrast require running the built `Knobler.app` outside the sandbox on hardware.
   - Next action: lead/supervisor runs `xcodegen`/`xcodebuild` and `swift test` outside the sandbox and schedules independent review.

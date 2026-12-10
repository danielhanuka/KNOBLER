# Review T58 — DeepSeek V4 Pro, deepseek-v4-pro (implementer: agy:default, reporting as Antigravity/Gemini 4 Neon)

## 1. Rebuilt from the task branch at `de5fc74145fce2f96f1a691fa52a02d2eddce650`

Environment: Apple arm64, macOS 27.2.1 (`26B131`), Swift 6.4.2 (`swiftlang-6.4.2.1.9 clang-2100.4.1.1`), Xcode 27.2.0.

```bash
SDK="$(xcrun --sdk macosx --show-sdk-path)"
OUT="/tmp/t58-review-swiftc"
rm -rf "$OUT" && mkdir -p "$OUT/cache"
# 1. KnoblerKit
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -I "$OUT" -L "$OUT" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -module-name KnoblerKit -emit-library -emit-module -enable-testing \
  -emit-module-path "$OUT/KnoblerKit.swiftmodule" -o "$OUT/libKnoblerKit.dylib" \
  $(find apps/KnoblerKit/Sources/KnoblerKit -name "*.swift" | sort)          # EXIT 0
# 2. KnoblerMac (Specs + Voice + all Features)
swiftc ... -module-name KnoblerMac -emit-library -emit-module -enable-testing \
  -emit-module-path "$OUT/KnoblerMac.swiftmodule" -o "$OUT/libKnoblerMac.dylib" \
  $(find apps/mac/Features -name "*.swift" | sort) -lKnoblerKit               # EXIT 0
# 3. Knobler app typecheck
swiftc ... -parse-as-library -module-name Knobler -typecheck \
  $(find apps/mac/App -name "*.swift" | sort)                                 # EXIT 0
# 4. T58Harness
swiftc ... -parse-as-library -module-name T58Harness -o "$OUT/T58Harness" \
  evidence/T58/harness/Sources/main.swift -lKnoblerMac -lKnoblerKit           # EXIT 0
```

Result: **all four compile targets exit 0 with no warnings/errors.** This closes the 19 compile errors the prior review found (`SpecsAcceptance.swift` 17 + `SpecsFeatureModule.swift` 2).

`swift build --package-path apps/mac` still fails **inside the seatbelt** with `error: 'mac': Invalid manifest … sandbox-exec: sandbox_apply: Operation not permitted` while compiling `Package.swift` — a sandbox restriction, not a code error (documented in the report; lead runs it outside).

## 2. Each `Accept:` clause rerun by me

Command (both clauses run by the same harness binary):

```bash
DYLD_LIBRARY_PATH="/tmp/t58-review-swiftc" /tmp/t58-review-swiftc/T58Harness
```

Output (verbatim), exit 0:

```
T58 specs acceptance (MAC-09)
CLAUSE PASS: registry install replaces the planned specs slot
CLAUSE PASS: owner and agent edit the same plan with tracked changes
CLAUSE PASS: inline review shows inserted and deleted runs in document order
CLAUSE PASS: accept folds a change in; reject leaves the base untouched
CLAUSE PASS: mermaid fence is detected and prose stays byte-exact
CLAUSE PASS: word diff and UTF-8 / bidi guards protect document bytes
CLAUSE PASS: plan.revise payload carries document_id, base_revision, markdown and changes
CLAUSE PASS: Hebrew chrome has no bidi controls
CLAUSE PASS: view and dictation bar construct and dictate into spec editor at caret
RESULT pass

T58 voice acceptance (MAC-10)
CLAUSE PASS: registry install replaces the planned voice slot
CLAUSE PASS: dictated Hebrew with English terms lands at the caret
CLAUSE PASS: dictation is confirmed before sending and rejects bidi controls
CLAUSE PASS: cancel discards the transcript, stops the engine, and inserts nothing
CLAUSE PASS: scripted engine feeds the session to pending confirmation
CLAUSE PASS: English terms are isolated without touching bytes
CLAUSE PASS: Hebrew chrome has no bidi controls
CLAUSE PASS: view and targets construct cleanly and send preserves draft on failure
RESULT pass

T58 harness RESULT pass
```

- **Clause A (MAC-09) — "owner and agent edit the same plan with tracked changes":** **pass.** `SpecCoEditor` + `SpecWorkspaceStore` fold owner `submitDraft()` and agent `plan.revised` into the same `SpecCoEditor` against a shared `baseRevision`; `plan.revised` ingestion is idempotent by `seq`, validates bidi before creating documents, retries held overlapping agent edits on resolve and surfaces stale/admitted outcomes; `inlineSegments()` + `reviewPane` + `SpecsFeatureView.inlineReview` render tracked changes in document order; `previewBlocks(for:)` splits prose/Mermaid/non-Mermaid `.code` via `SpecDocumentParser` (variable-length fences).
- **Clause B (MAC-10) — "dictated Hebrew with English terms lands at the caret and is confirmed before sending":** **pass.** `DictationSession` moves a transcript to pending confirmation (never sends directly); `confirm(into:caretUTF8:)` / `confirm(into:selectionUTF16:)` insert at the exact caret with UTF-8 scalar-boundary snapping; `send` refuses while pending; `VoiceFeatureViewModel` defaults to `AppleSpeechRecognizer`, requests Speech+Mic authorization, isolates plain English terms (`API`, `web`, `daemon`), and `send(controller:)` calls `controller.perform(.sendDraftMessage)` while preserving the draft on failure.

## 3. Scope

```bash
python3 scripts/plan.py scope T58
```

Output:

```
22 files changed, 0 out of scope
```

## 4. Adversarial probe

Independent probe `evidence/T58/review-probe.swift` (separate `@main` binary, public API only, no reuse of `SpecsAcceptance`/`VoiceAcceptance`). Compile: `swiftc … -parse-as-library -module-name ReviewProbe -o "$OUT/ReviewProbe" evidence/T58/review-probe.swift -lKnoblerMac -lKnoblerKit` (exit 0). Run: `DYLD_LIBRARY_PATH="$OUT" "$OUT/ReviewProbe"`.

```
PASS  P1 mid-scalar UTF-8 snap  newText=APIאבג caret=3
PASS  P2 caret clamp low/high  low=Xאבג high=אבגX
PASS  P3 bidi rejection partial+final
PASS  P4 confirm inserts clean transcript
PASS  P5 UTF-16 surrogate-pair selection snap (no U+FFFD)
PASS  P6 english term isolation  plain=2 mixed=3
PASS  P7 nested 4-backtick fence intact  blocks=1
PASS  P8 prose/code/mermaid split byte-exact  blocks=4 surfaces=4
PASS  P9 held edit surfaced (stale) / admitted (reject)  accept=true reject=true
PASS  P10 bidi control in new agent doc rejected

REVIEW PROBE RESULT: pass
```

These directly re-exercise the ten defects the prior review found (Probe A–F there): mid-scalar UTF-8 caret corruption → snapped, no `U+FFFD` (P1); bidi control rejection in `receiveTranscript` (P3); plain-English term isolation (P6); 4-backtick nested fence (P7); held overlapping agent edit surfaced as stale on accept and admitted on reject (P9); bidi control in a new agent document rejected with no document created (P10). New cases: caret clamping below/above bounds (P2) and UTF-16 selection splitting a surrogate pair (P5) both snap cleanly.

Static scan of `apps/mac/Features/{Specs,Voice}`: **0** literal bidi control scalars, **0** hard-coded `.left`/`.right` layout calls; no `@State` (only `@StateObject`, consistent with the sandbox/`SwiftUIMacros` workaround).

## 5. Defects

None found. All ten defects from the prior `REVIEW.md` (attempt 1) are fixed and re-verified above.

## Open at requirement level (do not change the verdict)

- `swift build --package-path apps/mac && swift test --package-path apps/mac` and `xcodegen generate && xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -destination "platform=macOS" CODE_SIGNING_ALLOWED=NO build` — the lead must run these outside the seatbelt (the seatbelt blocks SwiftPM manifest compilation).
- Live `he-IL` microphone dictation with `SFSpeechRecognizer`, WKWebView visual Mermaid rendering, VoiceOver, Dynamic Type, dark-mode contrast: device-only, unverified in this sandbox.
- Registering `SpecsFeatureModule`/`VoiceFeatureModule` in `FeatureModuleRegistry.defaultRegistry()` and daemon-side `plan.revise`/`plan.revised` semantics: outside T58 write paths (tracked by T95 / daemon tasks).

VERDICT: PASS

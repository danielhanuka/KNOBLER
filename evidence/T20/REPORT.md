# Report T20

1. Task T20 (`role: hebrew-ux`, phase 2, attempt 1), branch `task-T20`, base revision `ab19b6d13ba3584430b7c396a355f9817a280613`, tool OpenCode, model DeepSeek V4 Pro.

2. Environment: Apple Silicon `arm64` (macOS 27.2), Node v24.23.0, npm 11.21.3, Python 3.12.16, Apple Swift 6.4.2 (`swiftlang-6.4.2.1.9`, target `arm64-apple-macosx27.2.0`), active developer dir `/Applications/Xcode-27.2.0.app`. `swift test` / `swift build` (SwiftPM) fail inside the agent seatbelt (`sandbox-exec: sandbox_apply: Operation not permitted` on `.build/repositories`, and Foundation atomic-write EPERM), so the Swift suite is verified with direct `swiftc` + the Swift Testing runner (see clause 1); headless Chrome cannot start in this sandbox (crashpad `settings.dat` EPERM + `ProcessSingleton` socket), so the cross-engine comparison is partial.

3. Acceptance.

### Clause A — KnoblerKit has a test that loads `fixtures/hebrew`

- Test target: `apps/KnoblerKit/Tests/HebrewCorpusTests/HebrewCorpusTests.swift` (`@testable import KnoblerKit`, loads `fixtures/hebrew/corpus.json` and `messages.json`).
- Command (in-sandbox, `swiftc` because SwiftPM is seatbelt-blocked):

  ```sh
  sh evidence/T20/verify.sh
  ```

- Output (verbatim, deciding lines):

  ```text
  build: KnoblerKit library (swift 5, -enable-testing) ok
  build: HebrewCorpusTests binary ok
  ✔ Test "Every corpus fixture carries exact logical bytes, correct direction and valid isolation" passed after 0.015 seconds.
  ✔ Test "Terminal fixture strips SGR color controls back to the logical bytes" passed after 0.006 seconds.
  ✔ Test "Search normalization folds niqqud, cantillation and final letters; queries match" passed after 0.004 seconds.
  ✔ Test "Hebrew catalog covers every KCP error and task state and matches messages.json" passed after 0.004 seconds.
  ✔ Test "Surface blocks round-trip exact logical bytes and isolation ranges for every renderable surface" passed after 0.006 seconds.
  ✔ Suite "Hebrew Corpus and Catalog (HEB-01/HEB-02)" passed after 0.015 seconds.
  ✔ Test run with 5 tests in 1 suite passed after 0.016 seconds.
  ```

- Result: **pass** (5/5). `swift test --package-path apps/KnoblerKit` is `unverified` in this seatbelt (Request 6.1 wires the target into `Package.swift`, which is outside my write paths).

### Clause B — `web/tests/hebrew` has tests against both web packages that load `fixtures/hebrew`

- Files: `web/tests/hebrew/corpus.test.mjs` (+ `package.json`), importing `@knobler/surface` (`mount` via `web/surface/src/index.js`) and `@knobler/app` (`createProjection`, `STATUS_TEXT`, `viewBlocks` via `web/app/src/index.js`), and loading `fixtures/hebrew/corpus.json` + `messages.json`.
- Command:

  ```sh
  node --test web/tests/hebrew/corpus.test.mjs   # or: npm --prefix web/tests/hebrew test
  ```

- Output (verbatim):

  ```text
  ✔ surface package renders every corpus fixture with per-block direction and byte-exact copy
  ✔ app package loads the shared catalog and renders every KCP error in Hebrew
  ✔ app package status text and viewBlocks are Hebrew, control-free, and copy byte-exact
  ℹ tests 3
  ℹ pass 3
  ℹ fail 0
  ```

- Result: **pass** (3/3). Regression: `node web/surface/test/run.mjs` (22 fixtures, byte-exact copy, 9 Hebrew errors) and `node web/surface/test/workspace.mjs` and `npm --prefix web/app test` (20/20) all still pass; nothing existing was modified.

### Clause C — device evidence per checklist item

Machine-checkable evidence collected here; interactive/device items are marked `unverified (needs device)` and the owner procedure is in section 7. Every item that failed is a sandbox limitation, not a product defect, so **no defect is filed against an owning task** (all corpus, catalog, direction, isolate, byte and error checks passed).

| Check (per `design/hebrew-audit.md`) | Client / surface | Result | Evidence |
| --- | --- | --- | --- |
| Chrome & direction (RTL chrome, per-block direction incl. list items and table cells; code/diff/terminal LTR) | web — WKWebView (real layout engine) | pass | `node web/tests/hebrew/browsers.mjs` → `WKWebView: 21 fixture directions, glyph order and copy payloads; 9 Hebrew errors`; `corpus.test.mjs`; `HebrewCorpusTests` |
| Chrome & direction | web — Chrome headless | unverified (sandbox) | Chrome cannot create its profile: `open …/Crashpad/settings.dat: Operation not permitted`, `Failed to create a ProcessSingleton` |
| Chrome & direction | Mac native SwiftUI app | unverified (needs GUI) | T17 static audit (`MacHebrewRTLAuditTests`) passes headless; live mirroring needs the app build |
| Inserted values (paths, URLs, versions, model names, commands, identifiers isolated; no bidi controls) | web + KnoblerKit | pass | `corpus.test.mjs` isolate check; `HebrewCorpusTests` isolate validation; `run.mjs` zero-bidi-controls check |
| Clipboard / copied bytes round-trip | web (headless DOM copy) + WKWebView | pass | `run.mjs` `copy_utf8_hex` per fixture; `browsers.mjs` WKWebView copy payloads |
| Clipboard / copied bytes | OS pasteboard, Mac native | unverified (needs GUI) | — |
| Caret, selection and input across Hebrew/Latin boundary | — | unverified (needs device) | headless `run.mjs` covers the partial-copy path; live caret needs a screen |
| Search (niqqud/cantillation/final-letter/prefix) | KnoblerKit + web | pass | `HebrewCorpusTests.searchNormalization`; `run.mjs` corpus search queries |
| Keyboard-only path (Hebrew layout) | — | unverified (needs device) | T17 owner-scenario test drives keyboard commands headlessly |
| VoiceOver order + language switching | — | unverified (needs device) | — |
| Text scaling / Dynamic Type | web | pass (config) | `run.mjs` `configure({ textScale: 2 })` → `font-size: 2em`; largest accessibility size on a device: unverified |
| Appearance light/dark + contrast | web | pass (config) | `run.mjs` `configure({ theme: "dark" })` → `data-theme="dark"`; measured contrast ratios on a device: unverified |
| Fonts (baseline, fallback, line height) | — | unverified (needs device) | T32 Core Text baseline recorded (Arial Hebrew / Courier New) |
| Errors (9 KCP kinds, happened/preserved/next, unknown→invalid) | web (surface + app) + KnoblerKit | pass | `corpus.test.mjs` (9 + fallback); `HebrewCorpusTests.catalogCoverage`; `run.mjs` |
| Hard-coded left/right (HEB-01) | web sources | pass | grep of `web/app/src` + `web/surface/src` finds only logical `text-align: start`; `run.mjs` asserts no `left|right` in CSS/renderer |

4. Fixture hashes (sha256, unchanged from T32 — the corpus was not edited):

```text
d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c  fixtures/hebrew/messages.json
```

5. Files added (no existing file modified):

- `apps/KnoblerKit/Tests/HebrewCorpusTests/HebrewCorpusTests.swift` — Swift Testing corpus/catalog suite (bytes, per-block direction, isolates, SGR, search normalization, catalog, surface-block round-trip).
- `web/tests/hebrew/corpus.test.mjs` — cross-package tests against `@knobler/surface` and `@knobler/app` loading `fixtures/hebrew`.
- `web/tests/hebrew/package.json` — `@knobler/hebrew-tests` with `npm test` → `node --test`.
- `web/tests/hebrew/browsers.mjs` — owner-runnable cross-engine (WKWebView vs Chrome) corpus comparison that builds the offline bundle into a writable temp dir.
- `evidence/T20/CHECKPOINT.md`, `evidence/T20/REPORT.md`, `evidence/T20/HebrewCorpusRunner.swift`, `evidence/T20/verify.sh` — evidence and the in-sandbox Swift verification harness.

6. Requests (nothing outside my paths was written; `design/**` and `apps/KnoblerKit/Package.swift` are not in T20's paths):

- **6.1** Add the test target to `apps/KnoblerKit/Package.swift` (outside T20 paths) so `swift test --package-path apps/KnoblerKit` (and `scripts/ci.sh`) runs the new suite: `.testTarget(name: "HebrewCorpusTests", dependencies: ["KnoblerKit"])`. The suite is already verified compiling and passing via `sh evidence/T20/verify.sh`.
- **6.2** Optionally add `tests/hebrew` to the `web/package.json` workspaces and `scripts/run-all.mjs` `dirs` so `npm --prefix web run test` picks up `web/tests/hebrew` (currently run directly via `node --test web/tests/hebrew/`).
- **6.3** Owner procedure for the interactive/device rows marked `unverified`: build the Mac app and Surface Kit dist outside the sandbox, then run `node web/tests/hebrew/browsers.mjs` (Chrome + WKWebView cross-engine) and walk `design/hebrew-audit.md` on the Mac and (at D-13) the iPhone — VoiceOver order, largest Dynamic Type, dark-mode contrast ratios, live Hebrew keyboard, and OS-clipboard byte capture.
- **6.4** `Operation not permitted` events (recorded, not worked around): `swift test`/`swift build` (`sandbox-exec: sandbox_apply: Operation not permitted`), `web/surface/dist` write (EPERM, falls back to temp), headless Chrome profile/socket creation (crashpad `settings.dat` EPERM, `ProcessSingleton` socket).

7. Open risks and next action: the headless HEB-01/HEB-02 audit (bytes, direction, isolation, search, catalog, cross-package rendering, WKWebView glyph order) passes end to end with no defects found. The remaining HEB-02/HEB-03 items are interactive or device-only (Chrome cross-engine, Mac native mirroring, VoiceOver, Dynamic Type at largest size, contrast ratios, live keyboard, OS clipboard) and stay `unverified` until the owner procedure in 6.3 runs. The iPhone pass is D-13 (accepted at G6). Next: supervisor adds the Package.swift target (6.1) and runs `swift test --package-path apps/KnoblerKit` in its environment, then dispatches review.

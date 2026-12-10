# T20 Outside-Sandbox Verification (Lead/Owner)

- Timestamp: 2026-12-09 02:18 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T20` (branch `task-T20`)

## 1. Cross-engine rendering comparison (`WKWebView` vs `Chrome`)

Command:
```sh
node web/tests/hebrew/browsers.mjs
```

Output:
```text
WKWebView: 21 fixture directions, glyph order and copy payloads; 9 Hebrew errors
Chrome: 21 fixture directions, glyph order and copy payloads; 9 Hebrew errors
WebKit framework: 22625
Chrome: Google Chrome 158.0.8127.108
cross-engine glyph order matches
```

Result: **PASS** (exit 0).

## 2. macOS OS Pasteboard UTF-8 round-trip (`pbcopy` / `pbpaste`)

Verified every fixture (`22/22`) in `fixtures/hebrew/corpus.json` by writing `copy_utf8_hex` bytes via `pbcopy`, reading back via `pbpaste`, and asserting exact byte-for-byte equality:

```text
OS pasteboard UTF-8 round-trip PASS: 22/22 fixtures matched byte-for-byte
```

Result: **PASS** (22/22).

## 3. Remaining interactive rows

- Interactive Mac GUI pass (native SwiftUI mirroring, VoiceOver spoken order, largest Dynamic Type visual inspection, dark-mode contrast ratios, live Hebrew keyboard caret traversal) remains tracked for `T23` (owner test card on the installed Mac build).
- Post-merge Requests 6.1 (`apps/KnoblerKit/Package.swift` `HebrewCorpusTests` target) and 6.2 (`web/package.json` + `web/scripts/run-all.mjs` `tests/hebrew` wiring) are applied on `main` immediately after `T20` merges.

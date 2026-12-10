# Checkpoint T20 — 2026-12-06 08:20 IST — OpenCode / DeepSeek V4 Pro

## Done
- `apps/KnoblerKit/Tests/HebrewCorpusTests/HebrewCorpusTests.swift` — Swift Testing suite (5 tests) loading `fixtures/hebrew/corpus.json` + `messages.json`: exact logical UTF-8 bytes, per-block direction oracle (chat/list/table/code/diff/terminal), isolation validation + token extraction, terminal SGR strip, search normalization (niqqud/cantillation/final-letter/prefix), catalog completeness, surface-block round-trip. Verified passing via `sh evidence/T20/verify.sh` (swiftc + Swift Testing runner; `swift test` is seatbelt-blocked).
- `web/tests/hebrew/corpus.test.mjs` + `package.json` — cross-package tests against `@knobler/surface` (mount) and `@knobler/app` (createProjection/STATUS_TEXT/viewBlocks) loading `fixtures/hebrew`; 3/3 pass (`node --test web/tests/hebrew/corpus.test.mjs`, and `npm --prefix web/tests/hebrew test`).
- `web/tests/hebrew/browsers.mjs` — owner-runnable cross-engine (WKWebView vs Chrome) corpus comparison building the offline bundle into a writable temp dir. In-sandbox: **WKWebView passes** (21 fixtures, glyph order, copy payloads, 9 errors); Chrome headless is blocked by the sandbox (crashpad `settings.dat` EPERM + `ProcessSingleton` socket).
- `evidence/T20/REPORT.md` written (clauses A/B/C, fixture hashes, files, requests, open risks).
- Regression re-run: `python3 fixtures/hebrew/test_fixtures.py -v` (3 OK), `node web/surface/test/run.mjs`, `node web/surface/test/workspace.mjs`, `npm --prefix web/app test` (20/20) — all pass, no existing file modified.

## Next
- (Supervisor) add `.testTarget(name: "HebrewCorpusTests", dependencies: ["KnoblerKit"])` to `apps/KnoblerKit/Package.swift` (Request 6.1), then run `swift test --package-path apps/KnoblerKit` in its environment.
- (Supervisor/owner) run the interactive/device rows from Request 6.3 outside the sandbox (Chrome cross-engine, Mac native mirroring, VoiceOver, Dynamic Type, contrast, live keyboard, OS clipboard); iPhone pass at D-13.

## Decisions
- `apps/KnoblerKit/Package.swift` and `design/**` are outside T20's task paths, so the manifest target and the `design/hebrew-audit.md` evidence table are not edited; they are Requests. Evidence lives in `evidence/T20/REPORT.md`.
- Swift suite verified with direct `swiftc` (matches T17/T55/T56 pattern) because SwiftPM cannot run in the agent seatbelt.

## Open questions / blockers
- none blocking — all headless HEB-01/HEB-02 checks pass with zero defects filed.

## How to verify what is done
- `sh evidence/T20/verify.sh` -> `Test run with 5 tests in 1 suite passed`.
- `node --test web/tests/hebrew/corpus.test.mjs` -> 3 pass, 0 fail.
- `python3 fixtures/hebrew/test_fixtures.py -v` -> 3 OK (corpus/catalog self-check).

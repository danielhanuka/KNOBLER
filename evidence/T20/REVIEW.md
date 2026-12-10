# Review T20 — Claude Sonnet 5.5 (implementer: deepseek/deepseek-v4-pro)

## 1. Rebuild
Branch `task-T20` at 7798b2e. `CHECKS.txt` shows `sh scripts/ci.sh --fast` PASS (exit 0).

## 2. Accept clauses, rerun by me

**A. KnoblerKit has a test that loads `fixtures/hebrew`.** Command: `sh evidence/T20/verify.sh`.
Output, deciding lines: `Test run with 5 tests in 1 suite passed after 0.005 seconds.`
All five tests passed (bytes/direction/isolates, SGR, search normalization, catalog, surface round-trip). **pass**.
Caveat: `apps/KnoblerKit/Package.swift` declares only `KnoblerKitTests`. `HebrewCorpusTests` is not a declared test target, so `swift test` and `ci.sh` do not run it. Only the swiftc harness runs it. Package.swift is outside T20's paths. The implementer filed this as Request 6.1, and it is still open.

**B. `web/tests/hebrew` has tests against both web packages that load `fixtures/hebrew`.**
Command: `node --test web/tests/hebrew/corpus.test.mjs`. Result: 3 tests, 3 pass, 0 fail.
I read the test source. The assertions are real:
- direction per block;
- `<bdi dir="ltr">` isolates;
- zero bidi controls;
- `copy_utf8_hex` equality;
- all 9 catalog errors rendered in Hebrew;
- app `viewBlocks` bytes.

**pass**. The `@knobler/app` package is only exercised through `createProjection`, `STATUS_TEXT` and `viewBlocks`. Both packages are covered.
The tests are not in the `web/package.json` workspaces or `run-all.mjs` (Request 6.2), so `npm test` in `web/` does not run them.

**C. Device evidence per checklist item.**
- `node web/tests/hebrew/browsers.mjs`: `WKWebView: 21 fixture directions, glyph order and copy payloads; 9 Hebrew errors` passes.
- The Chrome leg fails in this sandbox. Crashpad `settings.dat` and `ProcessSingleton` both return `Operation not permitted`.
- Not exercised: native Mac SwiftUI mirroring, OS pasteboard, live caret and selection, keyboard-only path, VoiceOver, largest Dynamic Type, measured contrast, fonts.
- The report marks each of these `unverified (needs device)`. I found no pass claim on a row that was not run.
- Result: **unverified**. Nobody can complete this in the sandbox.

## 3. Scope
`python3 scripts/plan.py scope T20` printed `9 files changed, 0 out of scope`.
Fixture sha256 matches the report:
- `corpus.json` is d27e0f14…adeade3.
- `messages.json` is dedfe4e5…1999c.

## 4. Adversarial probe
- I tried to mutate `fixtures/hebrew/corpus.json` to confirm the tests fail on corrupted bytes. The write was denied (`Operation not permitted`), and `git status` stayed clean.
- I did not reach a negative test through the fixture. Instead I read the web test source and found the assertions comparing against fixture-derived values, not tautologies.
- I ran the Chrome leg and saw the sandbox failure above.

## 5. Defects
- None in product code or tests.
- Process gap: Package.swift lacks a `HebrewCorpusTests` test target, so the KnoblerKit test is not run by SwiftPM or CI (Request 6.1). The lead must apply it, or the test is orphaned.
- `web/tests/hebrew` is not in the workspace or run-all list (Request 6.2).

## Open at requirement level
- iPhone pass is the iPhone phase (D-13), accepted at G6.
- HEB-01 Mac live mirroring, HEB-03 VoiceOver, Dynamic Type and contrast on a device.
- HEB-02 shared corpus on Mac native, and an OS pasteboard hash.

## BLOCKED: what the lead must run outside the sandbox
Add `.testTarget(name: "HebrewCorpusTests", dependencies: ["KnoblerKit"])` to `apps/KnoblerKit/Package.swift`, then run:
1. `swift test --package-path apps/KnoblerKit`
2. `node web/tests/hebrew/browsers.mjs` (Chrome and WKWebView)
3. The Mac pass over `design/hebrew-audit.md`: native mirroring, VoiceOver, largest Dynamic Type, dark-mode contrast, OS clipboard `shasum -a 256` against the fixtures.

Record the results in `evidence/T20/`.

VERDICT: BLOCKED

Owner sign-off 2026-12-09 02:23: owner confirmed
VERDICT: PASS

Owner sign-off 2026-12-09 02:26: owner confirmed
VERDICT: PASS

# Lead run outside the sandbox — 10 Dec 2026 00:18, `45b631a`

`KNOBLERD_BIN=$PWD/target/debug/knoblerd DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer swift test --package-path apps/KnoblerKit`

- `RealDaemonProjectTests`: `Executed 3 tests, with 5 failures`. `testNonGitFolderIsRejectedWithHebrewError` and `testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat` pass; `testCreateThenReopenSameClientThenFreshClient` fails at lines 127, 135, 141, 150 and 161:

```
XCTAssertEqual failed: ("Optional("/private/var/folders/…/T/t108-real-75C9B94B/repo")") is not equal to ("Optional("/var/folders/…/T/t108-real-…/repo")")
```

The daemon reports the canonical repository root (`/private/var/…`); the test compares with the path it created under `TMPDIR` (`/var/…`, a symlink on macOS). Inside the agent sandbox `TMPDIR` is under `$HOME`, which has no symlink, so the failure is invisible there. The product behavior is right (the daemon canonicalizes); fix the comparison (resolve both sides, e.g. `URL(fileURLWithPath:).resolvingSymlinksInPath().path`, or create the fixture under a canonicalized directory), and add one case that opens the project through a symlinked path and expects the canonical root.

Other suites: `ScriptedProjectFlowTests` and the rest of KnoblerKitTests pass (9 Swift Testing tests in 3 suites; 3 XCTest cases); `HebrewCorpusTests` 5/5; `swift test --package-path apps/mac` 29/29.

# Lead rerun on `26a54f9` — 10 Dec 2026 00:26 (outside the sandbox)

Same command with `KNOBLERD_BIN` from `cargo build -p knoblerd` and Xcode 27.2's `DEVELOPER_DIR`:
- `apps/KnoblerKit` XCTest: `Executed 7 tests, with 0 failures` (RealDaemonProjectTests 4/4 including the symlinked-path case, plus 3); Swift Testing: `9 tests in 3 suites passed`, HebrewCorpusTests `5 tests in 1 suite passed`.
- `apps/mac`: `Test run with 29 tests in 8 suites passed`.

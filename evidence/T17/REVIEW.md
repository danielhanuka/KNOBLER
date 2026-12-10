# Review T17 — Grok 4.7 (implementer: agy:default)

Reviewed branch `task-T17` at `5551109472c615ef32db3183dd24c2cd509866ac`. Toolchain: Apple Swift 6.4.2 (`swiftlang-6.4.2.1.9`), Command Line Tools at `/Library/Developer/CommandLineTools`. No full Xcode (`xcode-select -p` is the CLT). Supervisor `evidence/T17/CHECKS.txt` is `sh scripts/ci.sh --fast` (exit 0). That run does not build or test the Swift packages.

## 1. Rebuilt from the task branch at 5551109472c615ef32db3183dd24c2cd509866ac

`swift package --disable-sandbox dump-package` for `apps/KnoblerKit` and `apps/mac` exited 0.

Literal `swift build` / `swift test` stop inside this seatbelt before compilation:

```text
swift build --package-path apps/KnoblerKit
error: You don’t have permission to save the file “repositories” in the folder “.build”.
sandbox-exec: sandbox_apply: Operation not permitted

swift build --disable-sandbox --scratch-path /tmp/t17-review/kit-scratch --cache-path /tmp/t17-review/kit-cache
error: unable to write manifest to '.../XCBuildData/.../manifest.json':
NSCocoaErrorDomain Code=513 ... NSPOSIXErrorDomain Code=1 "Operation not permitted"

swift build --disable-sandbox --build-system native --scratch-path /tmp/t17-review/kit-native
error: encountered an I/O error (code: 1) while reading .../output-file-map.json
```

A one-line probe shows why: `Data.write(options: .atomic)` returns the same EPERM, and `Data.write(options: [])` succeeds. SwiftPM’s build systems use the atomic path. The package directory is also not writable (`touch apps/KnoblerKit/.build-write-probe` → `Operation not permitted`). Recorded, not worked around.

The same compiler then built the package sources with plain writes under `/tmp/t17-review/swiftc` (`swiftc -swift-version 5 -target arm64-apple-macosx14.0 -enable-testing`). Results:

```text
kit-lib exit=0
mac-lib exit=0
mac-app exit=0
```

Products: `libKnoblerKit.dylib`, `libKnoblerMac.dylib`, and Mach-O executable `Knobler` (arm64). Swift 6 `-typecheck` of KnoblerKit, KnoblerMac, and `apps/mac/App/KnoblerApp.swift` (`-parse-as-library`) exited 0 with no diagnostics. Swift 5 library and app compiles printed no warnings.

Tests were linked against `Testing.framework` and run with `DYLD_LIBRARY_PATH=/Library/Developer/CommandLineTools/Library/Developer/usr/lib` so `lib_TestingInterop.dylib` loads. Entry point: `Testing.__swiftPMEntryPoint()`.

## 2. Each Accept: clause rerun by me

### Clause: keyboard-only owner scenario against `kcp-mock`; conversation persists across relaunch

Command: `/tmp/t17-review/swiftc/KnoblerKitTests` and `/tmp/t17-review/swiftc/KnoblerMacTests`.

KnoblerKit (deciding lines):

```text
✔ Test "Unix socket owner scenario drives keyboard workflow and persists conversation across relaunch" passed after 0.498 seconds.
✔ Test "Authenticated WebSocket transport receives replayed events and maps stale_revision to Hebrew" passed after 0.488 seconds.
✔ Test "Expired subscription cursor against run-replay.json produces snapshot_required with Hebrew copy" passed after 0.287 seconds.
✔ Test "KnoblerKit KCP wire types round-trip all protocol entries in fixtures/contracts/golden.json" passed after 0.003 seconds.
✔ Test run with 9 tests in 3 suites passed after 0.499 seconds.
kit-tests-run exit=0
```

Mac app (deciding lines):

```text
✔ Test "Keyboard-only owner scenario runs end-to-end against kcp-mock and persists across relaunch" passed after 0.154 seconds.
✔ Suite "Mac App Owner Scenario against kcp-mock (MAC-01)" passed after 0.154 seconds.
✔ Test "CLI arguments configure Unix socket, state file, and Surface Kit directory" passed after 0.001 seconds.
✔ Test "Default registry exposes active T17 modules and planned slots with complete Hebrew titles" passed after 0.001 seconds.
✔ Test "Dynamic registration replaces planned slots in place and supports new modules" passed after 0.126 seconds.
✔ Test run with 6 tests in 3 suites passed after 0.155 seconds.
mac-tests-run exit=0
```

The Mac test drives `KeyboardCommand` through `KnoblerMacRuntime` against live `tools/kcp-mock/server.py`: project picker, Hebrew send, proposal, approval, run, diff (⌘2), history search (⌘3), STOP, then a new `KnoblerMacRuntime` on the same state file. Shortcuts for that path are wired in `apps/mac/App/KnoblerApp.swift`. Result: **pass**.

Xcode build, signing, and the interactive keyboard pass: **unverified**. The Accept line defers them to T24, and this machine has Command Line Tools only.

### Clause: HEB-01 — screens mirror, no hard-coded left/right, Hebrew strings complete

Commands: the same Swift Testing binaries, plus `python3 fixtures/hebrew/test_fixtures.py -v`.

```text
✔ Test "Canonical Hebrew error catalog covers all 9 KCP errors and matches fixtures/hebrew/messages.json" passed after 0.001 seconds.
✔ Test "First-strong direction, isolation validation, byte preservation, and search normalization against fixtures/hebrew/corpus.json" passed after 0.005 seconds.
✔ Test "All task states have complete non-empty Hebrew labels without bidi control characters" passed after 0.001 seconds.
✔ Test "SurfaceBlockBuilder emits valid isolates and preserves exact logical UTF-8 bytes" passed after 0.002 seconds.
✔ Suite "Hebrew UX and Catalog (HEB-01)" passed after 0.005 seconds.
✔ Test "Mac app sources contain zero hard-coded physical left/right layout calls and zero bidi control characters" passed after 0.008 seconds.
✔ Suite "HEB-01 Mac RTL and String Audit" passed after 0.008 seconds.

test_catalog_covers_kcp ... ok
test_catalog_messages ... ok
test_corpus ... ok
Ran 3 tests in 0.002s
OK
```

A separate search of `apps/mac` and `apps/KnoblerKit` sources found no physical `.left` / `.right` layout. Chrome uses `.leading` and `layoutDirection = .rightToLeft` with `Locale("he")` on `MainShellView`. Paths, diffs, code, timestamps, and task ids use `.leftToRight`. Result for the headless clause: **pass**.

Hebrew checklist (skill `.agents/skills/hebrew-check/SKILL.md`):

| Surface | Item | Device / OS | Result |
|---|---|---|---|
| Mac shell, chat, diff, history, project picker | RTL chrome, logical alignment, no physical left/right | macOS CLT, arm64, Swift Testing | pass |
| Chat and error blocks | 9 KCP errors match `fixtures/hebrew/messages.json`; corpus bytes, direction, isolates, search | same | pass |
| Diff and code blocks | LTR environment, logical text preserved | same (static) | pass |
| Visual glyph order, caret across a Hebrew/Latin boundary, clipboard bytes, live Hebrew keyboard, VoiceOver, largest Dynamic Type, dark-mode contrast | interactive GUI | unverified (needs interactive GUI; Accept defers the interactive pass to T24) | unverified |

## 3. Scope

```text
$ python3 scripts/plan.py scope T17
28 files changed, 0 out of scope
```

## 4. Adversarial probe

Extra Swift Testing suite compiled against the same `libKnoblerKit.dylib` (`/tmp/t17-review/AdversarialTests.swift`), live `kcp-mock`, owner script. Run exit 0.

What I tried, and what happened:

- Blank draft (`" \n\t "`) does not call the daemon. `currentRev` stays 0.
- `openProject("not-the-demo")` returns `not_authorized` with `HebrewCatalog` copy. The script does not advance. `openProject("demo")` still runs.
- Owner text `אנא בדוק את tests/demo.txt ואת https://example.com/a?x=1, ואז v1.2.3.` is stored and reloaded with equal UTF-8 bytes. Role order is owner, then manager. Proposal paths, approved state, diff, and `workPreserved` survive a new `ManagerController` on the same file.
- History search for niqqud `בְּדִיקָה` matches `conversation.answered`. `zzzz-not-a-term` does not.
- A second STOP after the script is exhausted returns Hebrew `invalid`. The run stays `stopped` with `workPreserved == true` and `currentRev == 10`.
- Two overlapping `sendDraftMessage` calls keep one owner line and one manager line, owner first.
- Resetting `lastSeq` and `currentRev` to 0 while leaving history on disk, then reconnecting, does not duplicate messages (`history.count` stays 10, owner text unchanged) after 200 ms.
- A controller with empty memory, connected after the script has already run, applies the replay: `history=10`, roles `["manager"]`. The owner line is absent. `owner.json` commits `conversation.answered` only, so the owner sentence exists in the local session file written by `recordAcceptedOwnerMessage`. The file relaunch above restores it.
- Replacing the session file with `NOT JSON` makes `ManagerController.init` take the empty state (`try? persistence.load()` in `apps/KnoblerKit/Sources/KnoblerKit/Controller/ManagerController.swift`). Saves use a same-directory temp file and `rename(2)`, so a crash during `save` leaves the previous file.
- First-strong direction: `"... 12"` is RTL, `"OK בדיקה"` is LTR, `"בדיקה OK"` is RTL. Detected isolates on a Hebrew sentence with a path, URL, and version are non-empty, valid, and the logical text contains no bidi controls.

## 5. Defects

None that break the acceptance clauses. Headless MAC-01 and HEB-01 checks passed on this rebuild. Interactive mirroring, VoiceOver, Dynamic Type, contrast, Xcode signing, and the live keyboard pass remain unverified and are the T24 acceptance, as the task’s Accept line says.

VERDICT: PASS

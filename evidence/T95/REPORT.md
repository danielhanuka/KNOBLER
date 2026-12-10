BLOCKED: `swift build --package-path apps/mac` still cannot execute under the supervisor Seatbelt profile. Attempt 7 reconfirmed both the denied `apps/mac/.build/repositories` write and `sandbox-exec: sandbox_apply: Operation not permitted` before source compilation. Even with dependency resolution, scratch and cache under the pre-approved task temporary directory, both SwiftPM build engines fail on Foundation atomic writes. The implementation builds and all 19 Mac tests pass through the direct-`swiftc` evidence harness, but the required SwiftPM build and the Mac steps in fast CI fail before compilation. The lead must run the commands in section 6 outside the sandbox, or change the out-of-scope sandbox/check configuration.

# Report T95

## 1. Task

T95, branch `task-T95`, base revision `6db7aa1baa4527c793e8b3c6db6e219f548fc291`, current revision `f58b56881c9c8dac53397a18512eff02e59f7512` plus uncommitted attempt-7 evidence. Attempt 1: claude:sonnet. Attempt 2: Claude Code, Claude Sonnet 5.5. Attempts 3–7: OpenCode, Kimi K3.1 Pro. Attempt 7 preserved the product implementation, reran every available check and changed no product source.

## 2. Environment

- arm64; macOS 27.2.1 (`26B131`), supervisor Seatbelt sandbox.
- `swift-driver version: 1.168.6 Apple Swift version 6.4.2 (swiftlang-6.4.2.1.9 clang-2100.4.1.1)`
- `Target: arm64-apple-macosx27.2.0`; package target macOS 14.
- Xcode 27.2 (`27B52`), XcodeGen 2.46.0; native app build remains unavailable inside this sandbox.
- Freshly resolved pinned checkout: `$TMPDIR/mac-spm/checkouts/SwiftTerm`, commit `ec2cb009ad72ff56ef7046c5977278ea674f4f85`, exact Git tag `v1.99.5` (package version `1.99.5`).

## 3. Acceptance

Attempt-7 common verification command:

```
sh evidence/T95/swiftc-test.sh "$TMPDIR/mac-spm/checkouts/SwiftTerm"
```

Deciding output (full log: `evidence/T95/mac-tests-attempt7.txt`):

```
SwiftTerm checkout: ec2cb009ad72ff56ef7046c5977278ea674f4f85
built: SwiftTerm KnoblerKit KnoblerMac Knobler
✔ Test run with 19 tests in 6 suites passed after 0.947 seconds.
```

Exit 0. This harness compiles the package sources and every file in the Mac test-target directory with `swiftc`; it supplies SwiftPM's generated `Bundle.module` and generated SwiftTerm sources itself. It is supporting evidence, not a substitute for the required SwiftPM check. The only diagnostics were two warnings that `@preconcurrency` has no effect on `DaemonTerminalView`'s `TerminalViewDelegate` conformance.

### A symlink inside the project that points outside it can be neither read nor written through the workspace, with a Hebrew error

Command: the common harness above. Output:

```
✔ Test "a symlinked directory and a symlinked file cannot be read" passed after 0.002 seconds.
✔ Test "writes through a symlink are refused and nothing lands outside" passed after 0.004 seconds.
✔ Test "a dangling directory link that points outside, and a link loop, are refused" passed after 0.003 seconds.
✔ Test "a link target that climbs out through another link is refused" passed after 0.004 seconds.
✔ Test "ordinary files and new files inside the project still work" passed after 0.005 seconds.
✔ Suite "Workspace confinement (T95: symlink escape from T54 review)" passed after 0.006 seconds.
```

The tests cover linked directories and files, dangling links, a link loop, a link target containing `..`, nested writes, and ordinary/new in-root files. They assert that outside content is unchanged, no outside file is created, and path failures use the Hebrew `WorkspaceFailure` path. `WorkspaceFiles.swift` resolves links component by component and returns Hebrew happened/preserved/next text. A link swapped between the check and filesystem use (TOCTOU) is not covered and remains unverified.

Result: **pass** under the direct-`swiftc` harness.

### `swift build --package-path apps/mac` succeeds with SwiftTerm resolved at the pinned version

Exact attempt-7 command:

```
swift build --package-path apps/mac
```

Deciding verbatim output, with the long compiler invocation omitted:

```
error: You don’t have permission to save the file “repositories” in the folder “.build”.
error: 'mac': Invalid manifest (compiled with: [...])
sandbox-exec: sandbox_apply: Operation not permitted
```

Exit 1. No product source was compiled by this command; direct `mkdir apps/mac/.build` also returns `Operation not permitted`. A second probe put resolution, scratch and cache under the pre-approved task temporary directory and disabled only SwiftPM's nested sandbox:

```
swift build --package-path apps/mac --scratch-path "$TMPDIR/mac-spm" --cache-path "$TMPDIR/swiftpm-cache" --disable-sandbox --build-system native
```

It fetched all four remote dependencies and printed `Working copy of https://github.com/migueldeicaza/SwiftTerm.git resolved at 1.99.5`, then exited 1 before compilation:

```
error: encountered an I/O error (code: 1) while reading /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T95/mac-spm/arm64-apple-macosx/debug/Knobler.build/output-file-map.json
```

The default build engine with the same scratch/cache/disable-sandbox options also exited 1:

```
error: unexpected service error: build aborted due to an internal error: unable to write manifest to '/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T95/mac-spm/out/Intermediates.noindex/XCBuildData/5f7dde7efc99c2a330eb2ec73f06f4c4.xcbuilddata/manifest.json': ... NSPOSIXErrorDomain Code=1 "Operation not permitted" ...
error: Unexpected build state
```

A focused Foundation probe in that exact XCBuildData directory printed `Error Domain=NSCocoaErrorDomain Code=513 ... "Operation not permitted"` for `Data.write(..., options: .atomic)` and `plain write ok` for non-atomic `Data.write`. A direct shell write also succeeded. This isolates the failure to denied atomic writes in the outer sandbox, not source compilation or dependency resolution. These flags and probes are diagnostic evidence only; they do not replace or alter the ledger's exact check.

Pin verification commands:

```
git -C "$TMPDIR/mac-spm/checkouts/SwiftTerm" rev-parse HEAD
git -C "$TMPDIR/mac-spm/checkouts/SwiftTerm" describe --tags --exact-match
git -C "$TMPDIR/mac-spm/checkouts/SwiftTerm" archive v1.99.5 | shasum -a 256
```

Output:

```
ec2cb009ad72ff56ef7046c5977278ea674f4f85
v1.99.5
b7fbc4abc00f44bdf97338eb6c8be77ff6af1079c983ecea847c71f95cf620f5  -
```

`Package.swift` and `project.yml` require exactly `1.99.5`; `Package.resolved` records version `1.99.5`, revision `ec2cb009ad72ff56ef7046c5977278ea674f4f85`; the notice records the same commit and archive digest.

Result: pin and SwiftPM resolution **pass**; required SwiftPM build **fail (sandbox blocked; exact command exits 1 before compilation)**.

### The registry test shows the four modules active with no placeholder left for them

Command: the common harness above. Output:

```
✔ Test "Default registry exposes active T17 modules and planned slots with complete Hebrew titles" passed after 0.027 seconds.
✔ Test "Dynamic registration replaces planned slots in place and supports new modules" passed after 0.027 seconds.
✔ Suite "Mac Feature-Module Registry" passed after 0.027 seconds.
```

The assertions require active IDs `chat`, `diff`, `history`, `terminal`, `workspace`, `preview`, `activity`, `notify`; explicitly reject `PlannedFeatureModule` for terminal, workspace, preview, activity and notify; and leave only `academy`, `voice`, `specs` planned. Every registered module also constructed its SwiftUI view.

Result: **pass** under the direct-`swiftc` harness.

### The terminal pane tests run in the Mac test target

`apps/mac/Tests/KnoblerMacTests/TerminalPaneTests.swift` is inside the `KnoblerMacTests` target declared by `Package.swift`. The harness compiled that target directory and ran the suite against the real daemon:

```
✔ Test "a test run executes in a daemon PTY; close and reopen keeps session and scrollback" passed after 0.713 seconds.
✔ Test "Hebrew PTY output survives the daemon and a reopen byte for byte" passed after 0.145 seconds.
✔ Test "Hebrew fixture renders left-aligned in an LTR pane and copies as the exact logical bytes" passed after 0.074 seconds.
✔ Test "a line that does not end in a newline is not given one, and a blank line is kept" passed after 0.006 seconds.
✔ Test "terminal program cannot read or write the clipboard or open links" passed after 0.001 seconds.
✔ Test "write chunks split on scalar boundaries and rejoin exactly" passed after 0.004 seconds.
✔ Suite "T53 terminal pane" passed after 0.947 seconds.
```

Result: target placement and test execution **pass** under the direct-`swiftc` harness; execution via `swift test --package-path apps/mac` is **unverified (sandbox blocked)**.

### An activity command reaches `kcp-mock` through the attached sender

Command: the common harness above. Output:

```
✔ Test "the registry's activity module attaches a sender and an approval command reaches kcp-mock" passed after 0.532 seconds.
✔ Test "without a connection the command fails closed with Hebrew catalog copy" passed after 0.355 seconds.
✔ Suite "Activity commands through ManagerController (T95)" passed after 0.532 seconds.
```

The test launches `tools/kcp-mock/server.py`, connects a `ManagerController`, builds the registry activity view to attach `ControllerActivitySender`, answers approval `ap-1`, and observes the mock's committed revision, approval decision and `run-1/s2` done lane.

Result: **pass** under the direct-`swiftc` harness.

### The fast CI builds and tests `apps/mac`

`scripts/ci.sh` wires both `swift build` and `swift test` for `apps/mac`, using `target/mac-spm` and disabling only SwiftPM's nested sandbox when Seatbelt cannot nest. Attempt 7 ran:

```
sh scripts/ci.sh --fast
```

Deciding verbatim output (full log: `evidence/T95/ci-fast-attempt7.txt`):

```
ci: ok   cargo build (0s)
ci: ok   cargo test (95s)
ci: ok   web build (1s)
ci: ok   web test (4s)
error: unexpected service error: build aborted due to an internal error: unable to write manifest to '/Users/owner/Developer/KNOBLER-wt/T95/target/mac-spm/out/Intermediates.noindex/XCBuildData/ddcec87de61eee65185ed5456235dd69.xcbuilddata/manifest.json': ... NSPOSIXErrorDomain Code=1 "Operation not permitted" ...
ci: FAIL mac build
error: unexpected service error: build aborted due to an internal error: unable to write manifest to '/Users/owner/Developer/KNOBLER-wt/T95/target/mac-spm/out/Intermediates.noindex/XCBuildData/470c3ea3a21702020ed326d9b171a3ec.xcbuilddata/manifest.json': ... NSPOSIXErrorDomain Code=1 "Operation not permitted" ...
ci: FAIL mac test
100 tasks (65 done), 103 requirements, 17 agents, 0 errors
ci: ok   plan validate (0s)
libintl scan: 12 binaries
ci: ok   libintl scan (REL-06) (2s)
ci: ok   libintl scan selftest (1s)
ci: FAIL in 108s (--fast)
```

Exit 1. Every non-Mac step passed; both Mac steps failed before source compilation on the same outer-sandbox atomic-write restriction. No skip or evidence-harness fallback was added to CI.

Result: wiring **pass** by inspection and invocation; fast-CI Mac build/test and overall run **fail (sandbox blocked before compilation)**.

### Hebrew surface audit

Headless checks ran on arm64 macOS 27.2.1. App launches and screenshots are unavailable in this sandbox.

| Surface / fixture | Checklist item | Result |
|---|---|---|
| Terminal / Hebrew corpus `terminal` | LTR pane, logical Hebrew/Latin selection, clipboard UTF-8 equals `copy_utf8_hex`; copied content has no rendering aids | **pass**, `hebrewRenderAndCopy`; actual visual order/left alignment **unverified** without app rendering |
| Terminal / Hebrew corpus `terminal` | Hebrew PTY replay and chunk splitting preserve logical bytes | **pass**, `hebrewThroughDaemon` and `splitIsLossless` |
| Mac source strings | No hard-coded physical left/right layout calls or bidi control characters | **pass**, `HEB-01 Mac RTL and String Audit` |
| Workspace path error / symlink fixtures | Hebrew happened/preserved/next error; no inserted dynamic values | **pass** by `WorkspaceFailure` tests and source inspection; VoiceOver/visual presentation **unverified** |
| Terminal and workspace chrome | Caret movement with Hebrew keyboard, keyboard-only flow, VoiceOver order, largest Dynamic Type, dark contrast | **unverified (needs app launch/device)** |
| Activity KCP errors | Disconnected command fails closed | **pass** for `KCPClientError.notConnected`; rendered Hebrew error presentation **unverified** |

## 4. Fixture hashes

- `fixtures/hebrew/corpus.json`: `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3` (fixture ID `terminal`).
- `apps/mac/Tests/KnoblerMacTests/Fixtures/activity-fixture.json`: `45bb2bc2746e0d2661c49d3c5c22c08fcd8b9970cf55b47351eb6c2679d0b59d`.
- SwiftTerm `git archive v1.99.5`: `b7fbc4abc00f44bdf97338eb6c8be77ff6af1079c983ecea847c71f95cf620f5` (recorded with the MIT notice in `apps/mac/licenses/SwiftTerm.md`; freshly reproduced in attempt 7).

## 5. Files added or changed

Product integration preserved from attempts 1–3:

- `apps/mac/Features/Workspace/WorkspaceFiles.swift`: component-wise symlink confinement and Hebrew path failures.
- `apps/mac/Features/Registry/FeatureModuleRegistry.swift`: installs terminal, workspace, preview, activity and notify; no placeholders for them.
- `apps/mac/Features/Registry/ControllerAttachedActivityModule.swift`: controller-backed activity sender and notify bootstrap.
- `apps/KnoblerKit/Sources/KnoblerKit/Controller/ManagerController.swift`: shared `sendFeatureCommand`, failing closed when disconnected.
- `apps/mac/App/KnoblerApp.swift`: starts the menu-bar helper.
- `apps/mac/Package.swift`, `apps/mac/Package.resolved`, `apps/mac/project.yml`: SwiftTerm exactly 1.99.5 and Mac test-target wiring.
- `apps/mac/licenses/SwiftTerm.md`: tag, commit, archive digest and verbatim MIT notice.
- `apps/mac/Tests/KnoblerMacTests/TerminalPaneTests.swift`: terminal pane tests moved into the Mac test target.
- `apps/mac/Tests/KnoblerMacTests/WorkspaceSymlinkTests.swift`: confinement regression tests.
- `apps/mac/Tests/KnoblerMacTests/ActivitySenderTests.swift` and `Fixtures/activity-fixture.json`: attached-sender mock integration.
- `apps/mac/Tests/KnoblerMacTests/FeatureModuleRegistryTests.swift`: active/planned registry assertions.
- `scripts/ci.sh`: Mac build and test steps in fast CI.

Evidence:

- `evidence/T95/swiftc-test.sh`, `mac-tests.txt`, `mac-tests-attempt3.txt`, `mac-tests-attempt4.txt`, `mac-tests-attempt5.txt`, `mac-tests-attempt6.txt`: earlier supporting build/test evidence.
- `evidence/T95/mac-tests-attempt7.txt`: fresh 19-test log.
- `evidence/T95/ci-fast-attempt7.txt`: fresh fast-CI log.
- `evidence/T95/ci-fast-attempt4.txt`, `ci-fast-attempt5.txt`, `ci-fast-attempt6.txt`: earlier fast-CI logs.
- `evidence/T95/swift-build-attempt7.txt`: exact required build command and its sandbox failure.
- `evidence/T95/CHECKPOINT.md`, `REPORT.md`: attempt-7 handoff.

Final `python3 scripts/plan.py scope T95` output:

```
27 files changed, 0 out of scope
```

Final `git diff --check`: no output, exit 0.

## 6. Requests

### Required to unblock the deterministic checks (outside T95 paths)

1. Run the required SwiftPM build/test outside the supervisor Seatbelt profile, or update `scripts/devloop.py` so the exact commands can run. The current build-directory allowance does not permit `apps/mac/.build` or `apps/KnoblerKit/.build`.
2. If retaining sandboxed SwiftPM, permit the Foundation atomic-save operation used by SwiftPM/Swift Build. Attempt 5 reproduced the denial with scratch and cache under the pre-approved `$TMPDIR`: a plain write to the XCBuildData directory succeeds, `Data.write(..., options: .atomic)` to the same directory fails, the default engine cannot write `XCBuildData/manifest.json`, and the native engine cannot create `output-file-map.json`.
3. Seatbelt cannot nest, so the ledger's exact `Check:` needs a supervisor-supported way to run SwiftPM with its own sandbox disabled, or must execute outside the outer profile. Changing the ledger and supervisor scripts is outside T95.
4. Add `.build` to the directory skip list in `scripts/plan.py`'s Markdown-link walk. Otherwise an `apps/mac/.build` checkout can make `plan validate` walk dependency Markdown and fail after a successful build.

Lead commands from this worktree, outside the sandbox:

```
cd /Users/owner/Developer/KNOBLER-wt/T95
swift build --package-path apps/mac
swift test --package-path apps/mac
sh scripts/ci.sh --fast
xcodegen generate --spec apps/mac/project.yml
xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -destination platform=macOS -derivedDataPath "$PWD/apps/mac/.build/xcode" CODE_SIGNING_ALLOWED=NO build
```

The `xcodebuild` command is the required native app-target verification; XcodeGen and `xcodebuild` remain unverified inside this sandbox.

### Other handoff items

- T37 login-item packaging remains **not done**: no `Contents/Library/LoginItems/KnoblerNotify.app` is defined. Correct helper/main-app subscription arbitration belongs in `apps/mac/Features/Notify`, outside T95, and needs an app launch. The current bootstrap uses the existing `SMAppService.mainApp` fallback.
- `evidence/T53/TerminalPaneTests.swift` is a leftover duplicate; the lead may remove it.
- T91 folds `apps/mac/licenses/SwiftTerm.md` into the combined notices.
- T54/T56 contract gaps (file-body method, `step.review_decide`, event keys) are unchanged and need their owning contract tasks.
- MEMORY: under the supervisor Seatbelt profile, Foundation atomic writes and nested SwiftPM sandboxes fail; allow the required temp/build paths or run SwiftPM outside the profile.

## 7. Open risks and next action

- GUI launch, notification banners/Touch ID, preview browser-profile isolation, visual RTL caret/order, VoiceOver, Dynamic Type and dark mode are unverified here.
- Symlink check/use races are unverified; the requested resolved-path escapes are covered and refused.
- `Package.resolved` also pins SwiftTerm's transitive dependencies (`swift-png`, `h`, `swift-argument-parser`).
- Next action: the lead applies the environment requests or runs the exact commands above outside the sandbox, then submits the unchanged implementation for independent review. Do not merge on the direct-`swiftc` harness alone.

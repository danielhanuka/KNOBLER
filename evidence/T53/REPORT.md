# Report T53
1. Task T53 (apple-mac), branch `task-T53`, base `c8794aa67e11b33e00edcca2a464df1494dbcc0c`, Grok 4.7.
2. Environment: Apple Silicon (arm64), macOS 27.2.1 (26B131), Swift 6.4.2 (swiftlang-6.4.2.1.9). `zig` and `ghostty` are not installed. The in-tree `apps/mac` package does not depend on SwiftTerm; tests ran from the existing scratch package `/tmp/t53/mac` (SwiftTerm 1.99.5, revision ec2cb009ad72) after copying the worktree sources (`diff -q` clean).

3. Acceptance

**A. "tests run in a PTY"**
- Command: `KNOBLERD=/Users/owner/Developer/KNOBLER-wt/T53/target/debug/knoblerd swift test --package-path /tmp/t53/mac --disable-sandbox --skip-build --filter TerminalPaneTests`
- The child is `[ -t 0 ] && [ -t 1 ] && echo PTY-YES-$((20+22))`.
- Output (evidence/T53/swift-test-terminal.txt): `✔ Test "a test run executes in a daemon PTY; close and reopen keeps session and scrollback" passed after 0.276 seconds.` and `✔ Test run with 6 tests in 1 suite passed after 0.565 seconds.`
- result: pass
- `swift test` without `--skip-build` does not compile here: swiftbuild cannot write `manifest.json` (`Operation not permitted`). The bundle was relinked with `swiftc` from these sources first. See Requests.

**B. "close and reopen keeps session and scrollback"**
- Same test. Model 1 starts the PTY, reads `PTY-YES-42` and `TESTS-PASSED`, `detach()`; a new model lists the same id, replays from offset 0, and `echo AFTER-REOPEN` is echoed. `closeActive` then removes it. The Hebrew PTY test replays `כתוב: \u{1B}[32mשלום.txt\u{1B}[0m` after detach.
- result: pass

**C. "Hebrew output and copy behave per checklist"**
- Fixture `terminal`, `copy_utf8_hex` `d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a6578697420300a`. The test feeds `terminal_input` with LF turned into CRLF, `selectAll()`, `copy(_:)`, and compares the general pasteboard UTF-8 to that hex with no trimming. It also copies columns 6..<14 and expects `שלום.txt`.
- Both passed. A separate probe (evidence/T53/copy-probe.txt):
```
selection-hex d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a657869742030
pasteboard-hex d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a6578697420300a
expected-hex d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a6578697420300a
selection-eq false
pasteboard-eq true
boundary שלום.txt
boundary-hex d7a9d79cd795d79d2e747874
```
- `getSelection()` still omits the final `0a`. That method is not `open`. `copy(_:)` puts the linefeed on the pasteboard when the selection is the whole buffer. A line fed as `exit 0` copies without a newline; `exit 0\r\n\r\n` copies as `exit 0\n\n`. OSC 52 leaves `owner-secret` on the pasteboard.
- Pane `userInterfaceLayoutDirection` is left to right. The file-name cell is ANSI green and the label is not.
- Other corpus fixtures, a real window, VoiceOver, Dynamic Type, dark mode, and a Hebrew-layout keyboard: unverified (no GUI session).

| Check | Fixture | Result |
| --- | --- | --- |
| Terminal stays LTR | terminal | pass (automated direction) |
| Clipboard, whole fixture, trailing LF | terminal | pass (pasteboard hex) |
| Hebrew/Latin boundary | שלום.txt | pass |
| SGR colour on the file name | terminal | pass |
| OSC 52 does not touch the owner clipboard | — | pass |
| VoiceOver, Dynamic Type, dark mode, Hebrew keyboard | — | unverified (needs a device session) |

**D. SwiftTerm vs Ghostty**
- SwiftTerm 1.99.5 is the integrated engine and was measured as above (implicit bidi, LTR pane, logical copy, trailing linefeed on Copy).
- Ghostty/libghostty: not built. `zig` is absent and no Ghostty artifact is in the tree. result: unverified. A later libghostty build has to use `-Di18n=false`; the CI scan rejects a `libintl` symbol.

**E. REL-06 "CI nm/otool check finds no libintl symbol"**
- `sh scripts/ci.sh --fast` (evidence/T53/ci-fast.txt):
```
libintl scan: 38 binaries
ci: ok   libintl scan (REL-06) (2s)
ci: ok   libintl scan selftest (0s)
ci: PASS in 92s (--fast)
```
- The scan roots are `apps`, `packaging`, and the cargo target directory, so `target/debug` is included. `*/build/*` (cargo build-script objects) is excluded. An object at `target/debug/intl-review-probe/s.o` that references `libintl_gettext` printed `libintl symbol or load command in target/debug/intl-review-probe/s.o` and failed the scan. The object was removed. A second scan reported 38 binaries and exit 0.
- The pane's icon is the SF Symbol `terminal`. No Ghostty icon was added. The packaging trademark audit is T91 and was not run: unverified.

**F. `sh scripts/ci.sh --fast`**
- `ci: PASS in 92s (--fast)`. Cargo build, cargo test, web build, web test, both libintl steps, and plan validate all printed `ci: ok`.
- result: pass

4. Fixture hash: `fixtures/hebrew/corpus.json` sha256 `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3`.

5. Files
- `apps/mac/Features/Terminal/TerminalScreenView.swift`: `LogicalCopyTerminalView.copy` restores the cursor linefeed on the pasteboard.
- `evidence/T53/TerminalPaneTests.swift`: pasteboard compared to `copy_utf8_hex` with the final `0a` kept; boundary and line-ending cases added.
- `scripts/ci.sh`: `intl_scan_product` scans the cargo target dir as well as `apps` and `packaging`.
- `evidence/T53/CHECKPOINT.md`, `REPORT.md`, `swift-test-terminal.txt`, `ci-fast.txt`, `copy-probe.txt`.

6. Requests
- `Operation not permitted` writing `…/xcbuilddata/manifest.json` during `swift test` (swiftbuild). `swiftc` can write. The acceptance bundle was linked that way.
- `apps/mac/Package.swift`: add SwiftTerm 1.99.5 (revision ec2cb009ad72) to KnoblerMac, and the same pin in `project.yml`, or the pane shows the Hebrew "engine missing" notice. Add the MIT notice (tag, commit, digest) to `docs/THIRD_PARTY_NOTICES.md`.
- Move `evidence/T53/TerminalPaneTests.swift` to `apps/mac/Tests/KnoblerMacTests/` once that dependency exists.
- `apps/mac/Features/Registry/FeatureModuleRegistry.swift`: register `TerminalFeatureModule()` instead of the planned T53 placeholder.
- MEMORY: with Command Line Tools only, Swift Testing macros sometimes fail the first `swiftc`/`swift test` with "plugin for module TestingMacros not found"; pass `-load-plugin-library` to `libTestingMacros.dylib` or rerun once.

7. Open risks
- Ghostty was not measured. On-screen bidi, VoiceOver, Dynamic Type, dark mode, and a Hebrew keyboard were not exercised.
- `getSelection()` still omits the final linefeed. Cmd-C and `copy(_:)` do not.
- A libintl object that exists only under `target/*/build/` or `target/*/deps/` is not scanned. The linked `target/debug/knoblerd` binary is scanned.

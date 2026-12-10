# Review T53 — DeepSeek V4 Pro (deepseek/deepseek-v4-pro) — implementer: agy:default

1. Rebuilt from the task branch at `8a93710793e9033c9aafc09f00d6ae7bfcea6e69` (`task-T53`). The product sources for this task are in commit `dcaec7c` (attempt 9); `8a93710` is the supervisor's checks commit on top.

   The Mac package cannot be rebuilt with SwiftPM inside this sandbox. I reproduced two distinct failures:
   - `swift build` → `error: 'mac': Invalid manifest … sandbox-exec: sandbox_apply: Operation not permitted`
   - `swift build --disable-sandbox` → `unable to write manifest to '…/.xcbuilddata/…/manifest.json': … Operation not permitted (Code=1)`

   A plain shell `touch` of that exact `manifest.json` path succeeds, so the denial is the nested `sandbox-exec` seatbelt that SwiftPM/XCBuild applies to its own build steps, which the supervisor sandbox refuses. Manual `swiftc` compiles do work. I therefore recompiled the current sources with `swiftc` and linked a standalone probe, exactly as the implementer described.

   `diff -q` confirms the four terminal sources in `/tmp/t53/mac/Features/Terminal/` are byte-identical to `apps/mac/Features/Terminal/`, and `evidence/T53/TerminalPaneTests.swift` is identical to `/tmp/t53/mac/Tests/KnoblerMacTests/TerminalPaneTests.swift`. SwiftTerm checkout is `ec2cb009ad72ff56ef7046c5977278ea674f4f85` = tag `v1.99.5`. The prebuilt `KnoblerMac.o`/test bundle in `/tmp/t53/mac/.build` are STALE (05:14 / 06:02) relative to the 06:50 `TerminalScreenView.swift` change, so I did not trust them — I rebuilt the module from the current sources:

   ```
   swiftc -emit-module -emit-module-path KnoblerMac.swiftmodule -module-name KnoblerMac \
     -parse-as-library -enable-testing -target arm64-apple-macos14.0 \
     -I /tmp/t53/mac/.build/out/Products/Debug -emit-object \
     DaemonTerminalClient.swift TerminalSessionModel.swift TerminalScreenView.swift
   ```
   exit 0 (two benign `@preconcurrency` warnings). The fresh `TerminalScreenView.o` contains `selectionCoversEntireBuffer` and `TerminalClipboard.preservingLineEndings`, confirming it is the current code.

2. Each `Accept:` clause rerun by me (against the freshly compiled module):

**Clause: "tests run in a PTY; close and reopen keeps session and scrollback"** — pass

Probe: `KNOBLERD=target/debug/knoblerd /tmp/t53/review-build/review-probe` (probe compiled from `evidence/T53/review-probe.swift` + the three freshly compiled terminal objects + compiled `KnoblerKit.o` + `SwiftTerm.o`). The child is `[ -t 0 ] && [ -t 1 ] && echo PTY-YES-$((20+22)); echo TESTS-PASSED; sleep 30`.

```
PASS  open reports no error
PASS  active id set
PASS  PTY child ran on a tty (PTY-YES-42)
PASS  scrollback read (TESTS-PASSED)
PASS  reopen restores the same session id  [["pty-1"]]
PASS  reopen restores active id
PASS  scrollback replayed after reopen (PTY-YES-42)
PASS  scrollback replayed after reopen (TESTS-PASSED)
PASS  input reaches the live process after reopen
PASS  close removes the terminal
PASS  hebrew through daemon
PASS  hebrew survives reopen byte for byte
```

`PTY-YES-42` proves `isatty` on stdin and stdout (a pipe would fail `[ -t 0 ]`). After `detach()` (client close) a fresh model with `preferred: id` restores the same `pty-1`, replays both ends of the scrollback, and input reaches the live process (`AFTER-REOPEN`).

**Clause: "Hebrew output and copy behave per checklist"** — pass

Same probe, fixture `terminal` in `fixtures/hebrew/corpus.json` (sha256 `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3`), `copy_utf8_hex` = `d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a6578697420300a`.

```
PASS  pane is LTR
PASS  label default (not green), file name green
  selection-hex d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a657869742030
  pasteboard-hex d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a6578697420300a
  expected-hex  d79bd7aad795d7913a20d7a9d79cd795d79d2e7478740a6578697420300a
PASS  copy pasteboard bytes == fixture copy_utf8_hex (trailing LF kept)
PASS  boundary selection is שלום.txt
PASS  no-newline line copies without a newline
PASS  blank line kept
PASS  partial selection gains no linefeed
PASS  OSC 52 leaves owner clipboard
```

The platform clipboard (via the `LogicalCopyTerminalView.copy(_:)` override) now equals `copy_utf8_hex` including the trailing `0a`. This is the fix for the previous review's defect #1; the committed test `evidence/T53/TerminalPaneTests.swift:147-149` compares `bytes == expectedHex` with no trimming. `getSelection()` still ends at `…030` (no `0a`) — documented and harmless, since Copy, not the selection getter, is the checklist surface. The committed test typechecks cleanly against the fresh module:

```
swiftc -typecheck -parse-as-library -target arm64-apple-macos14.0 \
  -F …/MacOSX.platform/Developer/Library/Frameworks \
  -I /tmp/t53/review-build -I /tmp/t53/mac/.build/out/Products/Debug \
  -load-plugin-library …/host/plugins/testing/libTestingMacros.dylib \
  evidence/T53/TerminalPaneTests.swift   → exit 0
```

**REL-06: "CI nm/otool check finds no libintl symbol"** — pass

Sourced `intl_scan` / `intl_scan_product` / `intl_selftest` from `scripts/ci.sh` and ran them:

```
$ intl_selftest     → rc=0
$ intl_scan_product → "libintl scan: 40 binaries"  rc=0
```

The roots are now `apps packaging ${CARGO_TARGET_DIR} target crates/target` (this task's fix for the previous review's defect #2: `target/debug`, where `--fast` writes the binary, is now scanned, and the scan runs after the build steps).

3. Scope: `python3 scripts/plan.py scope T53` → `13 files changed, 0 out of scope`

4. Adversarial probe (what I tried to break):

   - **Copy trailing linefeed** (the previous FAIL): a `swiftc` probe feeding `terminal_input` with `\n`→`\r\n`, `selectAll()` then `copy(_:)` returns `…6578697420300a` on the pasteboard, equal to the fixture. It does not regress on a partial selection (no synthetic LF) or a no-newline line (no LF). Not broken.
   - **libintl under `target/debug`** (the previous FAIL): `cc` a `.o` referencing `libintl_gettext` at `target/debug/intl-review-probe-2/s.o`, then `intl_scan_product` → rc=1, `libintl symbol or load command in target/debug/intl-review-probe-2/s.o`, scan count 41. Caught. A poisoned object under `target/debug/build/` is correctly skipped (rc=0; cargo build-script objects are not linked). Removed the fixtures; final scan `40 binaries` rc=0.
   - **`apps/build` (libghostty archive landing zone)**: `mkdir apps/build` is denied by the sandbox (`Operation not permitted`) — expected for a read-only reviewer. The identical case is covered by `intl_selftest`, which seeds `$d/apps/build/libghostty-probe.o` and asserts `intl_scan "$d/apps"` fails; it passed (rc=0).
   - **Full CI**: `sh scripts/ci.sh --fast` → `ci: PASS in 361s (--fast)` on the first run (cargo build/test, web build/test 20 pass, plan validate, libintl scan 40 binaries, selftest all `ci: ok`), matching `evidence/T53/CHECKS.txt`. A second run hit a pre-existing, unrelated timing test — `crates/knobler-policy/tests/redact_acceptance.rs` `one_megabyte_scan_meets_p37_performance_target` (median 109.68 ms > 100 ms under concurrent load). It passes in isolation (`cargo test -p knobler-policy --test redact_acceptance one_megabyte_scan_meets_p37_performance_target` → 1 passed, 0.25s) and is not part of T53's paths or Accept clause.

5. Defects: none against T53's own Accept clauses.

   Open at requirement level (does not change the verdict): Ghostty was not measured (`zig`/`ghostty` not installed) — the corpus comparison is SwiftTerm-only and recorded honestly; a future libghostty build must pass `-Di18n=false`, which the intl scan enforces. VoiceOver, Dynamic Type, dark mode and a Hebrew-layout keyboard need a device/GUI session. The trademark/icon asset audit is T91 (`packaging/**`); this task's pane uses the SF Symbol `terminal`. Lead requests already in REPORT.md (outside this task's paths): add SwiftTerm 1.99.5 to `apps/mac/Package.swift`, register `TerminalFeatureModule()` in `apps/mac/Features/Registry/FeatureModuleRegistry.swift`, and move the acceptance test into `apps/mac/Tests/KnoblerMacTests/` — the in-tree `apps/mac` package does not depend on SwiftTerm, so `canImport(SwiftTerm)` is false there and the engine/tests only compile in the scratch package.

VERDICT: PASS

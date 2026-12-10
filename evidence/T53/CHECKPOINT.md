# Checkpoint T53 — 2026-12-06 — DeepSeek V4 Pro (reviewer, deepseek/deepseek-v4-pro)
## Done
- Rebuilt the KnoblerMac module from the current `apps/mac/Features/Terminal/*.swift` sources with `swiftc` (SwiftPM build is blocked: `sandbox-exec: sandbox_apply: Operation not permitted` and `manifest.json` write EPERM). Fresh `TerminalScreenView.o` contains `selectionCoversEntireBuffer` + `preservingLineEndings`.
- Independent probe `evidence/T53/review-probe.swift` compiled + run: PTY (`PTY-YES-42`), close/reopen session+scrollback, Hebrew byte-for-byte, copy == `copy_utf8_hex` (trailing LF kept), boundary `שלום.txt`, LTR, SGR, OSC 52 — all PASS.
- Committed `TerminalPaneTests.swift` typechecks cleanly against the fresh module.
- REL-06: `intl_selftest` rc=0; `intl_scan_product` 40 binaries rc=0; adversarial poison under `target/debug` caught (rc=1), under `target/debug/build` correctly skipped.
- `sh scripts/ci.sh --fast` → `ci: PASS in 361s` (first run). Second run only hit an unrelated flaky perf test (knobler-policy P-37), passes in isolation.
- Scope: `13 files changed, 0 out of scope`.
- Wrote `evidence/T53/REVIEW.md` → `VERDICT: PASS`.
## Next
- Supervisor: merge after PASS.
## Decisions
- The two prior FAIL defects are fixed: (1) select-all copy now restores the trailing LF via `LogicalCopyTerminalView.copy` + `TerminalClipboard.preservingLineEndings`, test no longer trims; (2) `intl_scan_product` now scans `target`/`target/debug` and runs after the build.
## Open questions / blockers
- none for this task's Accept clauses.
## How to verify what is done
- `KNOBLERD=target/debug/knoblerd /tmp/t53/review-build/review-probe` -> `PROBE-RESULT: ALL PASS`
- `source <(sed -n '/^intl_scan()/,/^}/p' scripts/ci.sh); source <(sed -n '/^intl_scan_product()/,/^}/p' scripts/ci.sh); intl_scan_product` -> `libintl scan: 40 binaries` rc=0
- `sh scripts/ci.sh --fast` -> `ci: PASS`

# Checkpoint T115 — done pending lead's outside-sandbox run — Claude Code sonnet-5-5
## Done
- All work items implemented; REPORT.md written.
## Next
- Lead: run the real-daemon run half and the installed-app flow (see REPORT.md).
## Decisions
- Choice stored via `local.adapter.select`; conversation.create on first send.
## Open questions / blockers
- none
## How to verify what is done
- `TMPDIR=/tmp/x/ KNOBLER_TEST_TMP=/tmp/x KNOBLERD_BIN=<knoblerd> sh evidence/T115/kit-test.sh` -> 0 failures
## Attempt 2
- CHECKS FAIL was knobler-workspace lib test (outside T115 paths); reran: 16 passed. No code change. Ready for checks again.

## Review (claude:opus-5-5) — in progress
- Done: knoblerd built (/tmp/t115r-target); `swift test` blocked (sandbox_apply / manifest.json Operation not permitted); kit-test.sh rerun -> 12 tests, 3 skipped, 0 failures.
- Next: adversarial probe of picker switch back to `sim`; Mac app compile via evidence/T95/swiftc-test.sh; write REVIEW.md.
- Review done: REVIEW.md written, VERDICT: FAIL (D1 picker switch back to sim not stored in daemon; executor mismatch). Run half still unverified (sandbox-exec).

## Attempt 3
- D1 fixed (picker reflects the daemon, sim hidden while another choice is stored); new real-daemon test passes; Mac 29 tests pass. REPORT.md updated. Run half still needs the lead outside the sandbox.

## Review attempt 3 (claude:opus-5-5)
- Done: knoblerd built (/tmp/t115r3-target); kit-test.sh -> 13 tests, 3 skipped, 0 failures; Mac swiftc tests 29 pass; scope 0 out of scope; probe evidence/T115/review3-probe.swift reproduces D1 with two clients.
- Verdict: FAIL. D1 (`sim` accepted from a stale cached offer while another client stored a choice) and D2 (LEAD_NOTE: RealDaemonProjectTests:167 count assertion fails outside the sandbox and is unaddressed). The run half is still for the lead outside the sandbox.
- Next for the implementer: re-read the daemon's offer before accepting `sim`; make the reopen test compare by `seq` or wait for quiet; add a two-client test.

## Attempt 4
- D1: `chooseSessionModel("sim")` re-reads the daemon offer first; new two-client test passes (kit-test.sh: 14 tests, 3 skipped, 0 failures).
- D2: RealDaemonProjectTests reopen check now compares unique `seq` and that earlier seqs are kept, not a count taken before events settled. Unverified here (skipped without sandbox-exec); lead reruns outside.

## Review attempt 4 (claude:opus-5-5)
- Done: kit-test.sh -> 14 tests, 3 skipped (sandbox-exec), 0 failures; Mac swiftc 29 pass; scope 0 out of scope; review3 probe now passes (D1 fixed); review4-probe shows minor D4 (stale picker on first send).
- Verdict: BLOCKED. The run half (approve/start/progress/done/relaunch) and the D2 reopen test need `swift test --filter RealDaemon` outside the sandbox plus the installed-app flow (commands in REVIEW.md).

## Attempt 5
- Lead defect fixed: the confinement probe (both RealDaemon test files) now uses `sandbox-exec -p '(version 1)(allow default)' /usr/bin/true`, since `-n no-network` exits 137 on macOS 27.2.1 even outside a sandbox. With KNOBLERD_BIN set and the probe passing, `testApproveStartProgressDoneAndRelaunchRestoresTheRun` now runs. Inside this agent sandbox the probe still fails (`sandbox_apply: Operation not permitted`), so it skips here: unverified.
- D4 fixed: `sendMessage` calls `refreshModels()` before the first `createConversation`.
- kit-test.sh here: 14 tests, 3 skipped (sandbox_apply), 0 failures.

## Review attempt 6 (claude:opus-5-5)
- Done: knoblerd rebuilt (/tmp/t115r6-target); kit-test.sh -> 14 tests, 3 skipped (sandbox_apply exit 71), 0 failures; Mac swiftc 29 pass; scope 22 files, 0 out of scope; review4 probe now passes (D4 fixed); probe change matches LEAD_NOTE fix.
- Verdict: BLOCKED. The lead must run `swift test` outside the sandbox on the committed code (0 RealDaemon skips) and do the installed-app flow (commands in REVIEW.md).

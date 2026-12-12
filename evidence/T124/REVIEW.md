# Review T124 (attempt 2) — Claude Sonnet 5.5 (implementer: codex:default)

Reviewed `task-T124` at `a1735cc`, macOS arm64, Xcode 27.2. Supervisor CHECKS.txt: PASS (`ci.sh --fast`; apps/mac skipped there).

## 1. Rebuild
- `swift test --package-path apps/KnoblerKit` → `sandbox-exec: sandbox_apply: Operation not permitted` during manifest evaluation. SwiftPM is **unverified** here.
- Fallback: `swiftc -emit-library -emit-module -enable-testing` for KnoblerKit and the Mac Features (linking the main checkout's `SwiftTerm.o`), then the test bundles with `swiftc -plugin-path <testing plugins> -F/-I <Platform Developer paths>`, run with `xcrun xctest`, `KNOBLERD_BIN=target/debug/knoblerd`.

## 2. Accept clauses
- **Kit suite**: `Executed 8 tests, 1 skipped, 0 failures`; `4 tests, 2 skipped, 0 failures`; `3 tests, 0 failures`; total `Executed 31 tests, with 3 tests skipped and 0 failures`. Skips are the host-confinement real-daemon cases (sandbox-exec), same as before this task.
- **Mac suite**: `Executed 11 tests, with 0 failures` (T124ChatActivityFollowUpTests 10, T124ChatLayoutTests 1).
- **Five cases, replayed from the real lead-daemon journal fixture** `apps/KnoblerKit/Tests/Fixtures/t124-lead-events.json` (sha256 `3ed5ad92…6697`, matches REPORT):
  1. `testProposedRevisionAfterAFailedRunHasNoRunStateAndNeutralSteps`, `testRunStartedForTheNewRevisionDoesNotReuseTheOldRunState` — pass.
  2. `testApprovingAnAskOfAnExpiredApprovalSaysTheApprovalExpired`, `testAPolicyDenialBeforeExpiryKeepsTheGenericPolicyError` (clock set past recorded `expires_at`), plus Activity variants — pass.
  3. `testTranscriptBlocksCarryTheIsolatesAndNeverChangeTheBytes`, `testModelNamesAreOneIsolate…`, `testCommandsAndFlagsAreOneIsolate`, `testStepResultLineIsolatesBranchAndCommit`, `testNativeTextCarriesOneLTRRunPerIdentifier`, `testTranscriptScrollsToNewest` — pass.
  4. `testNoRunningRowAfterCompletion`, `testStopAndResume`, `testControlCompletionAndNewProposalRetireAnUnfinishedPlan` — pass.
  5. `testStoppedChatShowsEntirePendingAskAtWindowMinimum` hosts the production chat view (not a surrogate) — pass.
- **REPORT.md** names `swift test` for Kit and Mac, the `xcodebuild` Release command, and six manual screen checks — pass.

## 3. Scope
`python3 scripts/plan.py scope T124` → `24 files changed, 0 out of scope`.

## 4. Adversarial probes (the attempt-1 failures, rerun)
- `evidence/T124/bidi-probe.swift` against the branch's `HebrewBidi.swift`: all 7 PASS, including trailing-hyphen path `/tmp/my-file-`, 40-digit numeric Git id, and spaced Hebrew path `/tmp/קובץ חדש.txt` (previously 3 FAIL).
- `evidence/T124/activity-probe.swift` against the branch's `ActivityModel.swift`: `completion ["plan-1:done"]`, `new proposal ["plan-1:superseded"]` (previously `running` in both).

## 5. Defects
None found. Residual caveats, not verdict-changing: expiry classification uses the Mac clock vs the daemon timestamp (clock skew can misclassify; noted in REPORT); three real-daemon Kit tests and the live-model Mac test skip under this sandbox; fixture is an extract of the journal and does not verify the hash chain (stated in REPORT).

## Open at requirement level
- MAC-01 keyboard-only owner flow and relaunch persistence in the installed Release app; HEB-01 rendered RTL order, caret/selection, clipboard, VoiceOver, large type, dark mode on the touched screens — lead checks by hand per REPORT.md. WebKit scrolling is unverified.
- Lead to run outside the sandbox: `swift test --package-path apps/KnoblerKit`, `swift test --package-path apps/mac`, and the Release `xcodebuild`.

VERDICT: PASS

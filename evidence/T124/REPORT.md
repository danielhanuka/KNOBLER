# Report T124

T124, apple-mac, phase 8, attempt 2. Branch `task-T124`, starting revision `dd889a5`. Codex on arm64 macOS 27.2.1 (26B131), Swift 6.4.2, Xcode 27.2 toolchain.

## Acceptance

### View-model coverage for all five cases

The tests replay the selected events from the T120 lead daemon journal. The fixture spans event 4 through 138. Unrelated events were omitted and local absolute paths were replaced with fixture paths. The replay preserves event order, revisions, and the payload fields the projections consume. It exercises client projections after decoding and does not verify the journal hash chain.

- The Kit projection shows the failed run through event 128. At event 129 the new revision has no run or step progress, and the proposal still lists its planned step.
- The expiry test replays through the Ask at event 48, sets the test clock just after the recorded `expires_at`, and returns `policy_denied` from the test transport. It asserts the Hebrew expiry notice and checks that the retry sends the original goal through `conversation.send` to generate a full plan. The production Activity approval view shows the same notice and retry action as chat.
- The transcript test replays the proposal and landed result and checks byte ranges for the model, command, path, branch and commit. The Mac test confirms that event 137 adds the newest scroll target. The Bidi review probe additionally checks numeric Git object IDs and paths with a trailing hyphen or spaces and Hebrew.
- Activity replays STOP at 90, Resume at 112 and completion at 137–138. Explicit terminal and supersession inputs from the review probe also exercise the cases where a control event ends an unfinished run, or a new revision replaces it.
- The layout test hosts the production SwiftUI chat view with replay through 90. It compares the Ask frame at 620 and 900 points, checks the stopped banner and Ask fit at 620, and measures the transcript giving up height. The test uses the native transcript fallback.

Direct XCTest replay result: **pass**. The runner commands are below.

```text
Test Case '-[KnoblerKitTests.T124FollowUpTests testApprovingAnAskOfAnExpiredApprovalSaysTheApprovalExpired]' passed (0.009 seconds).
Test Case '-[KnoblerKitTests.T124FollowUpTests testProposedRevisionAfterAFailedRunHasNoRunStateAndNeutralSteps]' passed (0.002 seconds).
Test Case '-[KnoblerKitTests.T124FollowUpTests testTranscriptBlocksCarryTheIsolatesAndNeverChangeTheBytes]' passed (0.005 seconds).
Test Case '-[KnoblerMacTests.T124ChatActivityFollowUpTests testNoRunningRowAfterCompletion]' passed (0.003 seconds).
Test Case '-[KnoblerMacTests.T124ChatActivityFollowUpTests testStopAndResume]' passed (0.004 seconds).
Test Case '-[KnoblerMacTests.T124ChatActivityFollowUpTests testTranscriptScrollsToNewest]' passed (0.007 seconds).
Test Case '-[KnoblerMacTests.T124ChatLayoutTests testStoppedChatShowsEntirePendingAskAtWindowMinimum]' passed (0.283 seconds).
```

### Existing KnoblerKit and Mac suites

Both SwiftPM commands below exited 1 during manifest evaluation. Verbatim error:

```text
sandbox-exec: sandbox_apply: Operation not permitted
```

SwiftPM execution is unverified. As a fallback, built the Kit and Mac feature modules directly with `swiftc -swift-version 5 -emit-library -emit-module -enable-testing`, linked the existing SwiftTerm build from the main checkout, then built the three test bundles with `swiftc -emit-library`. Ran with `KNOBLERD_BIN=$PWD/target/debug/knoblerd`, `KNOBLER_TEST_TMP=$TMPDIR` and the built dylibs on `DYLD_LIBRARY_PATH`. Exact runner commands and results follow.

```sh
t124_build="$TMPDIR/t124-build.m6Arcw"
export DYLD_LIBRARY_PATH="$t124_build" KNOBLER_TEST_TMP="$TMPDIR" KNOBLERD_BIN="$PWD/target/debug/knoblerd"
xcrun xctest "$t124_build/KnoblerKitTests.xctest"
xcrun xctest "$t124_build/HebrewCorpusTests.xctest"
xcrun xctest "$t124_build/KnoblerMacTests.xctest"
```

```text
Executed 16 tests, with 0 failures (0 unexpected) in 0.049 (0.051) seconds
Executed 31 tests, with 3 tests skipped and 0 failures (0 unexpected) in 9.132 (9.136) seconds
✔ Test run with 9 tests in 3 suites passed after 0.696 seconds.
✔ Test run with 5 tests in 1 suite passed after 0.008 seconds.
Executed 11 tests, with 0 failures (0 unexpected) in 0.351 (0.359) seconds
✔ Test run with 33 tests in 10 suites passed after 1.991 seconds.
```

Direct-suite result: **pass**, exit 0. Three Kit tests requiring host confinement and one Mac test requiring the local model and host confinement skipped. The Hebrew corpus bundle used an empty XCTest discovery shim to run its Swift Testing tests.

The Bidi and Activity adversarial probes were rerun from source. All seven Bidi cases passed. Activity printed `completion ["plan-1:done"]` and `new proposal ["plan-1:superseded"]`.

### Lead handoff

Run from the T124 worktree in a host shell:

```sh
cargo build -p knoblerd
export KNOBLERD_BIN="$PWD/target/debug/knoblerd"
export DEVELOPER_DIR=/Applications/Xcode-27.2.0.app/Contents/Developer
swift test --package-path apps/KnoblerKit
swift test --package-path apps/mac
KNOBLER_LIVE_MODEL=qwen2.5-coder:7b swift test --package-path apps/mac --filter MacRealDaemonWorkflowTests
(cd apps/mac && xcodegen generate && xcodebuild -scheme Knobler -configuration Release -derivedDataPath "$TMPDIR/t124-dd" build)
```

Check on the installed Release app:

1. Chat plan card. After a failed run, send a new goal. The new revision shows `בהצעה`, with neutral steps and no failed status or run counter.
2. Chat and Activity approvals. After the approval expires, approve the pending Ask. The Hebrew notice says the approval expired. Activate `הצעה מחדש` and confirm the same goal produces a new revision with runnable steps.
3. Chat transcript. The model `ollama:qwen2.5-coder:7b`, command `git diff --check`, paths, and landed branch/commit read left to right within the Hebrew paragraph. The WebKit and native views follow the newest line. Verify copied text has the original bytes.
4. Activity runs. Confirm the active row stops and resumes, then shows completion after the step lands with no stray `run-1 בהרצה` row.
5. Chat at the default window size. With a pending Ask and STOP banner, verify the entire Ask card and buttons are visible and the transcript shrinks.
6. Run the MAC-01 owner flow with the Hebrew keyboard and relaunch to check persistence. Check HEB-01 visual order, caret and selection, VoiceOver, large type and light/dark contrast on the touched screens.

Installed app checks, WebKit scrolling and visual/clipboard auditing on these screens are unverified. The suite covers logical transcript bytes and RTL source checks. The expiry notice uses the Mac clock against the daemon timestamp after a policy denial, so clock skew can affect the classification.

## Fixture

`apps/KnoblerKit/Tests/Fixtures/t124-lead-events.json` SHA-256 `3ed5ad92e449496afdbcffa58f522fa2fc63a1b64c4d88d74dae80e2a9f26697`.

Source command was `target/debug/kn events --project knobler-test-project-3fc3c9441fde397 --from 0` against the existing daemon, followed by extraction of the KCP event objects and path redaction. T120 lead evidence identifies the failed step, new proposals and landed commit.

## Attempt 2 files

- `ManagerController.swift` regenerates the expired plan via the Manager conversation path.
- `SessionState.swift` resolves the Ask against its recorded project and approved plan revision.
- `HebrewBidi.swift` preserves path and Git ID ranges and keeps step metadata delimiters outside the isolate.
- `ActivityModel.swift` folds control events into the applicable plan revision and retires superseded running rows.
- `ActivityFeatureModule.swift` renders the common expiry notice and retry action.
- `ChatFeatureModule.swift` exposes production layout frames to the test and preserves the stopped banner's intrinsic height.
- `SurfaceHostBridge.swift` updates the native scroll target when transcript blocks change.
- `T124FollowUpTests.swift` verifies Kit projection, expiry and transcript behavior.
- `T124ChatActivityFollowUpTests.swift` verifies Activity lifecycle and the transcript scroll target.
- `T124ChatLayoutTests.swift` checks the production chat layout with replayed events.
- `t124-lead-events.json` supplies the daemon replay.

## Requests

Run the host verification above. No contract changes requested.

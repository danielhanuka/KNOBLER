# Report T56
1. Task T56 (MAC-06, CORE-12), branch `task-T56`, HEAD `7e712cf4be4b1236fb404e03e14313c840f9acee`, merge-base with main `918deda7742149c1f2f6e456afb0562afc8b233b`, plus the uncommitted edits in section 5. Tool/model: Grok 4.7, attempt 16. Resumed from the FAIL in `evidence/T56/REVIEW.md` (tree `704cacf3`, before attempt 15) and from `evidence/T56/CHECKS.txt` (supervisor `ci.sh --fast` after attempt 15).
2. Environment: Darwin arm64, macOS 27.2.1 (26B131), Apple Swift 6.4.2 (swiftlang-6.4.2.1.9, Command Line Tools, Swift Testing 2403), Python 3.12.16 for kcp-mock. SDK: `xcrun --show-sdk-path` → `/Applications/Xcode-27.2.0.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk`. Target triple used to compile: `arm64-apple-macosx14.0`.
3. Acceptance
   - Clause 1: "one step moves consistently across the four views from a single event stream"
     - This attempt did not rerun `swift test`. Attempt 15 recorded that `swift test --disable-sandbox --package-path evidence/T56/AcceptPackage --scratch-path /tmp/t56-accept-build` aborts with `unable to write manifest to '.../XCBuildData/.../manifest.json': ... NSPOSIXErrorDomain Code=1 "Operation not permitted"`.
     - Compiled with `swiftc -swift-version 5 -target arm64-apple-macosx14.0` into `/tmp/t56-build` (`libKnoblerKit.dylib`, `libKnoblerMac.dylib`, `ActivityAcceptTests` linked to `Testing.framework` with `-plugin-path /Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing` and `/tmp/t56-build/Runner.swift` calling `Testing.__swiftPMEntryPoint`). Run:
       `DYLD_LIBRARY_PATH=/tmp/t56-build:/Library/Developer/CommandLineTools/Library/Developer/usr/lib DYLD_FRAMEWORK_PATH=/Library/Developer/CommandLineTools/Library/Developer/Frameworks /tmp/t56-build/ActivityAcceptTests`
     - Output (deciding lines, final run):
       `✔ Test "a step moves through all views consistently, event by event" passed after 0.001 seconds.`
       `✔ Test "replay, duplicates and out-of-order delivery converge on the same state" passed after 0.002 seconds.`
       `✔ Test "a step event during a pending approval keeps one lane, and a later answer does not drop a completion" passed after 0.187 seconds.`
       `✔ Test "a step.completed while the approval is still pending must not split the views" passed after 0.001 seconds.`
       `✔ Test "step.failed while an approval is still pending keeps one lane" passed after 0.001 seconds.`
       `✔ Test "a step.reworked while the approval is still pending must not split the views" passed after 0.001 seconds.`
       `✔ Test "answering after step.completed leaves every view on one lane" passed after 0.001 seconds.`
       `✔ Test "a completed step and a still-pending sibling stay on their own lanes" passed after 0.001 seconds.`
       `✔ Test "step.failed and step.reworked during a pending approval stay on one lane" passed after 0.187 seconds.`
       `✔ Test "a fork keeps one row, and a later step event on that row is the only lane" passed after 0.002 seconds.`
       `✔ Test run with 21 tests in 3 suites passed after 0.423 seconds.`
     - What it proves: queued → running → needsApproval → done is one lane in the activity list, DAG, Kanban, timeline and approvals center. A later `step.completed`, `step.failed` or `step.reworked` while an approval is still unanswered moves that same lane, and `pendingApprovals` drops the step. Answering afterwards does not put a completed step back on `running`. `step.failed` stays `failed`. `step.reworked` stays `running`. A `run.forked` event does not append a second row for the same `run/step`; a later `step.started` on that row is the only lane.
     - Result: pass
   - Clause 2: "rewind and fork from the timeline emit the KCP commands and the new run appears beside the original"
     - Same run. Deciding lines:
       `✔ Test "one event stream over kcp-mock drives the views; rewind and fork emit KCP commands; the fork appears beside the original" passed after 0.422 seconds.`
       `✔ Test "rewind and fork commands carry the step, and the forked run appears beside an intact original" passed after 0.188 seconds.`
       `✔ Test "after rewind, a later step.started moves that step out of rewound in every view" passed after 0.187 seconds.`
       `✔ Test "rewinding onto a rewound step restores that step in every view and keeps later steps" passed after 0.001 seconds.`
       `✔ Test "rewind.reproduced does not consult the tree hash stored on the step" passed after 0.001 seconds.`
     - The kcp-mock test asserts `["approval.answer@5", "run.rewind@8", "run.fork@9"]`, step `s1`, fork changes `{provider: claude, model: sonnet}`, then `runs == [run-1, run-2]`, `run-2.parentRunID == run-1`, run-1 steps unchanged, `run-2/s1` inherited, `run-2/s2` running on `sonnet`. The runner did not print those values because the expects held. The second test asserts `["run.rewind", "run.fork"]`, step `s2`, `expectedRev` 3, payload `run=run-1`, changes `{instruction: נסה אחרת}`, then `[run-1, run-2]` with the original step list unchanged.
     - A later `step.started` after `run.rewound` moves that step to `running` in every view and keeps the rewind target `done`. A later `run.rewound` whose cut is a step that was already `rewound` restores that step (`running` if its approval was answered while rewound, `needsApproval` if the approval is still unanswered) and leaves steps after the new cut `rewound`. The three step keys stay in the list. `run.rewound` still compares the two hash fields on the event (`reproduced`); it does not restore a git tree. That half of CORE-12 is T47.
     - Timeline rewind and fork buttons call `store.perform` → `store.rewind` / `store.fork`. Rewind stays enabled when the lane is `rewound`. The mock test constructs each tab with `NSHostingView`. A pointer click on the button is unverified.
     - Result: pass against kcp-mock and the command recorder. Button click: unverified.
   - Hebrew errors on this surface (review defect 3): `✔ Test "a failed rewind shows Hebrew error text" passed after 0.188 seconds.` `✔ Test "commands fail closed without a sender or with an empty fork" passed after 0.188 seconds.` `notConnected` is stored as `HebrewCatalog` kind `providerUnavailable` (`LocalizedKCPError`); `lastError` is `copy.combinedText`. `noSender`, `emptyFork` and `unknownStep` record catalog text before they throw. The activity view shows `HebrewErrorBanner` (happened, preserved, next).
   - Hebrew checklist (Activity surface):

     | Item | Result |
     |---|---|
     | Bidi controls in `apps/mac/Features/Activity` | pass (Python scan of the three Swift files, no U+202A–U+202E or U+2066–U+2069; no hard-coded `.left` alignment; metadata test passed) |
     | Fixture rendering, caret, copy bytes | unverified (needs device) |
     | Keyboard, VoiceOver, Dynamic Type, dark mode | unverified (needs device) |
     | Hebrew text for KCP and command errors on this surface | pass for the strings the tests read (`lastError` / `HebrewErrorBanner`). Visual order unverified (needs device) |

4. Fixture: `evidence/T56/activity-fixture.json` sha256 `45bb2bc2746e0d2661c49d3c5c22c08fcd8b9970cf55b47351eb6c2679d0b59d` (unchanged).
5. Files
   - `apps/mac/Features/Activity/ActivityModel.swift`: `pendingApprovals` follows the step lane; a later `step.*` event replaces `rewound` and clears an inherited snapshot; `approval.answered` does not overwrite a lane that already left `needsApproval`. `run.forked` keeps one row per `run/step`. A later rewind restores the lane saved when the step was first marked `rewound`.
   - `apps/mac/Features/Activity/ActivityStore.swift`: failures become `LocalizedKCPError` via `HebrewCatalog`. `lastError` is the Hebrew combined text. Unchanged this attempt.
   - `apps/mac/Features/Activity/ActivityFeatureModule.swift`: `HebrewErrorBanner`; rewind, fork and approval buttons go through `store.perform`. Rewind is enabled on a rewound step.
   - `evidence/T56/AcceptPackage/Tests/ActivityAcceptTests/ActivityAcceptTests.swift`: one fork row, rewind cut moving forward (answered and still-pending), and `step.failed` / `step.reworked` during a pending approval.
   - `evidence/T56/AcceptPackage/Tests/ActivityAcceptTests/ReviewProbeTests.swift` and `ReviewProbe2Tests.swift`: unchanged this attempt; both suites passed.
   - `evidence/T56/CHECKPOINT.md`, `evidence/T56/REPORT.md`.
6. Requests
   - `Operation not permitted`: `swift test` cannot write `XCBuildData/manifest.json` under this seatbelt. MEMORY: T56 acceptance tests compile with `swiftc` into `/tmp` (command in section 3); `swift test` aborts on the SwiftPM manifest write.
   - `evidence/T56/CHECKS.txt` is `CHECKS: FAIL` from `sh scripts/ci.sh --fast` after attempt 15. The failing test is `portable_workload_runs_in_the_vm_with_egress_allowlist` (`-p knobler-sandbox --test vm`): `pproxy` dial of `192.168.5.15:22` exceeded its deadline, then `did not receive an event with the running status`. That test is outside `apps/mac/Features/Activity/**` and `evidence/T56/**`. This attempt did not rerun `scripts/ci.sh`.
   - Register `ActivityFeatureModule` in `FeatureModuleRegistry.defaultRegistry()` (outside write paths). The registry test then needs `activity` in the active IDs.
   - `ManagerController` keeps its `KCPClient` private. Something outside these paths must call `store.attach(sender:)` or the buttons fail closed with catalog kind `providerUnavailable`.
   - Event payload keys (`run`, `step`, `deps`, `provider`, `model`, `tokens`, `quota_share`, `rework`, `duration_ms`, `tree_hash`, `approval_id`, `parent_run`, `from_step`, `expected_tree_hash`) and kinds (`step.started|queued|failed|reworked`, `approval.requested|answered`, `run.forked|rewound`) are not in `docs/CONTRACTS.md`.
   - Surface Kit has no DAG block kind (`SurfaceKind`); the DAG renders in SwiftUI.
7. Risks: no device session, so RTL rendering, caret, copy bytes, VoiceOver, Dynamic Type and dark mode are unverified. A pointer click on the timeline buttons is unverified; the methods those buttons call were run against kcp-mock. The git half of CORE-12 (hidden ref, restore tree hash at step N) stays with T47. `ActivityRewind.reproduced` compares the two hash fields on the rewind event. Next action: supervisor review of this worktree. Do not commit from this session.

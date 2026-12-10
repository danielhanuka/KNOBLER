# Review T56 (reviewer: claude-api-sonnet; implementer: a different model)

Toolchain: full Xcode 27.2. Tree reviewed: `main...HEAD` of `task-T56`, 14 files, `python3 scripts/plan.py scope T56` reports 0 out of scope.

## Commands and results

- `swift build --package-path apps/mac` -> `Build complete!` (exit 0).
- `swift test --package-path apps/mac` -> `Test run with 6 tests in 3 suites passed after 0.367 seconds.`
- `swift test --package-path evidence/T56/AcceptPackage` -> `Test run with 21 tests in 3 suites passed after 0.464 seconds.` This includes the implementer suite and the earlier reviewer probes (ReviewProbeTests, ReviewProbe2Tests), all of which failed in the previous review.

## Accept clause 1: one step moves consistently across the four views from one event stream

PASS. Read `ActivityModel.swift`: all views read one `ActivityStep.lane`. The approvals center reads `pendingApprovals`, which now filters on `lane == .needsApproval`. The kcp-mock test drives a step through queued, running, needsApproval, done and checks activity, DAG, Kanban, timeline and approvals agree at each event.

## Accept clause 2: rewind and fork emit KCP commands; the new run appears beside the original

PASS. The kcp-mock test checks `run.rewind` and `run.fork` (step, changes, payload) and that runs are `[run-1, run-2]` with `parentRunID == run-1` and the original steps unchanged. A second probe with a recording sender (no mock) passes too. Pointer clicks are unverified (no UI session); the buttons call `store.rewind` and `store.fork` (module lines 322, 366).

## Earlier defects, each re-probed

1. Approval state diverging from the lane: FIXED. `pendingApprovals` ignores approvals whose step left `needsApproval`. `approval.answered` no longer overwrites a later lane (`ActivityModel.swift` approval.answered case). Probes `step.completed/failed/reworked while approval pending`, `answering after step.completed`, `deny` pass.
2. Rewound step ignoring later lane changes: FIXED. `upsertStep` now sets the lane and clears the pre-rewind state. Probe `after rewind, a later step.started moves that step out of rewound in every view` passes, and a rewind onto a rewound step restores its lane.
3. Non-Hebrew and silent errors: FIXED. `ActivityStore.localized` maps every error to `LocalizedKCPError` (Hebrew catalog). `noSender`, `emptyFork` and `unknownStep` call `record` before throwing. Buttons use `store.perform`, and both views show `HebrewErrorBanner`. Probe `a failed rewind shows Hebrew error text` asserts Hebrew letters in `lastError` and passes.

## Adversarial cases run

Events while an approval is pending, answer after completion, deny, rewind then restart, rewind onto a rewound step, fork with only a Hebrew instruction, sender that throws `notConnected`, duplicate and out-of-order replay. All pass.

## Open at requirement level

- CORE-12 git half (hidden refs, tree hash restored at step N) belongs to T47. `ActivityRewind.reproduced` only compares the two hash fields of the rewind event.
- T95 owns the registry entry and command-sender wiring: `ActivityFeatureModule` is not in the default registry and nothing calls `store.attach`.
- Hebrew rendering, VoiceOver, Dynamic Type and dark mode: unverified (no device session).

VERDICT: PASS

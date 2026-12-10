# Checkpoint T56 — 2026-12-06 — Grok 4.7 (implementer, attempt 16)
## Done
- Clause 1: one lane per step. `pendingApprovals` includes a step only while its lane is `needsApproval`. `step.completed` is `done`, `step.failed` is `failed`, `step.reworked` is `running`, in the activity list, DAG, Kanban, timeline and approvals center together. `approval.answered` does not put a completed step back on `running`. `run.forked` keeps one row per `run/step`.
- Clause 2: rewind and fork emit `run.rewind` and `run.fork` against kcp-mock; the new run is listed beside an unchanged original. A later `step.started` moves a rewound step to `running` in every view. A later `run.rewound` whose cut is a step that was already `rewound` restores that step's saved lane and leaves later steps `rewound`. Nothing is removed from the step list. The timeline rewind button stays enabled on a rewound step.
- Command failures store `LocalizedKCPError` from `HebrewCatalog`. The view uses `HebrewErrorBanner`. `noSender`, `emptyFork` and `unknownStep` record Hebrew text before they throw.
- Acceptance runner: 21 tests, 3 suites, passed (`/tmp/t56-build/ActivityAcceptTests`). `swift test` itself was not rerun (see Requests in REPORT.md).
## Next
- Supervisor review. Do not commit from this session.
## Decisions
- A later step event wins over an unanswered approval. `step.reworked` is `running` in every view, and the approvals center drops it.
- A rewind cut is the step's `startedSeq`. Steps after the cut become `rewound` and keep the lane they had. A later rewind to one of those steps restores that lane. An approval answered while the step is rewound updates the saved lane to `running` or `failed`.
- `notConnected` and `noSender` map to catalog kind `providerUnavailable`. `emptyFork`, `unknownStep` and `noProject` map to `invalid`. Transport and cancel map to `outcomeUnknown`. RPC errors keep the response kind.
- Git tree restore stays with T47. Registry wiring and `store.attach` stay outside these paths. `ActivityRewind.reproduced` compares the two hash fields on the rewind event.
## Open questions / blockers
- none
## How to verify what is done
- `swift test` writes `XCBuildData/manifest.json` and dies with `Operation not permitted` under this seatbelt (recorded in attempt 15; not rerun here).
- Rebuild with `swiftc -swift-version 5 -target arm64-apple-macosx14.0` as in `evidence/T56/REPORT.md` section 3, then run `/tmp/t56-build/ActivityAcceptTests`. Expected: `Test run with 21 tests in 3 suites passed`.

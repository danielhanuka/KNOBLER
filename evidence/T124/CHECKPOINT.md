# Checkpoint T124 — 2026-12-10 — Claude Code, Sonnet 5.5
## Done
- Item 1 (proposed revision shows no run state): `RunRecord.isSuperseded`, `plan.proposed` supersedes the plan's earlier runs, `planRun` is nil for a `proposed` plan; `run.started` for a new revision starts fresh. `apps/KnoblerKit/Sources/KnoblerKit/State/SessionState.swift`.
- Item 2 (expired approval): `KnoblerSessionState.expiredApprovalNotice(forAsk:now:)` reads `plan.approved.expires_at`; `ManagerController.answerAsk` sets `state.expiredApproval` on `policy_denied` after expiry; `proposeAgainAfterExpiry()`; `ExpiredApprovalCard` in chat; Activity's Approve shows the same Hebrew copy (`HebrewCatalog.UI.approvalExpired`).
- Item 3 (LTR runs): `HebrewBidi.detectIsolationRanges` now isolates each whole LTR run; chat transcript scrolls to newest (`WKSurfaceHostView.renderScript`, native fallback `ScrollViewReader`).
- Item 4 (Activity): `ActivityProjection.foldControlRuns` folds a step-less `run-N` into the plan run; `run.completed` accepted.
- Item 5 (layout): `AskCardStack`/`ChatLayoutPolicy`: cards `fixedSize` vertical with higher layout priority, transcript `minHeight: 0`.
- Tests: `T124FollowUpTests.swift` (Kit, 14), `T124ChatActivityFollowUpTests.swift` (Mac, 11).
## Next
- Lead: run the commands in REPORT.md outside the sandbox and check the screens by hand.
## Decisions
- Expiry is decided on the client from `plan.approved.expires_at` plus the daemon's `policy_denied` (the daemon has no distinct error kind; KCP is frozen).
- The expired notice is its own state field, because `apply` clears `lastError` on every event.
## Open questions / blockers
- None. Item 3 of the lead's list (`provider_unavailable` for an unusable model answer) is runtime, not in this task.
## How to verify what is done
- `cd apps/KnoblerKit && swift test` and `cd apps/mac && swift test` (outside the sandbox) -> all pass.

## Independent review (Codex)
- Replay coverage: FAIL. The new tests construct journals inline, with no real-daemon fixture or sim provider for the five cases. Scope check passed (`13 files changed, 0 out of scope`).
- Mac suite: `swift test --package-path apps/mac` failed before compilation with `sandbox-exec: sandbox_apply: Operation not permitted`. Next run a focused adversarial projection probe and collect Kit verification.
- Report handoff: PASS. `nl -ba evidence/T124/REPORT.md` shows both `swift test` commands, the Release `xcodebuild` command and five manual checks at lines 20–32.
- Adversarial LTR probe: FAIL for a trailing hyphen and a Hebrew path with spaces. The reported model and command pass. The standalone probe is in `evidence/T124/bidi-probe.swift`.
- Next: record the independent XCTest rebuild and results and write REVIEW.md.
- Direct rebuild and test runs completed. Kit reported 14 follow-ups passing and three confinement-related skips overall. Mac reported 11 follow-ups and 33 Swift Testing cases with no failures and one live-model skip. Both SwiftPM invocations remain unverified because nested sandboxing was denied.
- The independent Activity probe leaves `plan-1:running` after completion and after a new proposal.
- Review complete. `evidence/T124/REVIEW.md` records `VERDICT: FAIL`. No reviewer edits outside this evidence directory.

## Attempt 2, Codex
- Cases 1 and 2 use the captured lead daemon journal for the failed-to-proposed revision and expired Ask. The approval response is injected with the real RPC error kind and the test clock crosses the recorded expiry.
- Case 3 uses the same replay for transcript ranges and the landed branch/commit. The independent edge probe now passes numeric hashes, trailing hyphens and spaced Hebrew paths.
- Case 4 replays the recorded STOP, resume and completion, with additional explicit terminal and supersession cases from the independent probe.
- Case 5 hosts the production chat view with the recorded STOP and pending Ask. Measuring the live views replaces the surrogate as the primary layout check.
- Next: rebuild both modules and run all suites directly. SwiftPM manifest evaluation was denied by nested Seatbelt on this attempt.
- Replay acceptance passed in the direct test run. The real transcript exposed a trailing metadata separator in isolate ranges, now covered by the fixture and corrected.
- Regression-suite acceptance passed under direct XCTest with zero failures. Both requested SwiftPM invocations remain unverified due to the manifest sandbox rejection. Three host-confinement Kit tests and one live-model Mac test skipped.
- Lead handoff is in REPORT.md, including all host commands and the manual UI and accessibility checks. Scope and whitespace checks passed.

## Independent review, attempt 2 (Claude Sonnet 5.5)
- Rebuilt Kit and Mac directly with swiftc (SwiftPM still denied by nested sandbox); all five cases pass; both attempt-1 probes now pass. REVIEW.md written: VERDICT PASS.

# Report T120
1. Task T120 (apple-mac, phase 8), branch `task-T120`, base 2574fda (attempt 1, codex), attempt 2 by Claude Sonnet 5.5.
2. Environment: macOS Darwin 27.2, Xcode 27.2 toolchain. SwiftPM could not run in this session.

## Status: all clauses `unverified` (nothing compiled or run)
Attempt 2 only inspected the attempt-1 code. In this sandbox `swift build` and `swift test` stop with
`sandbox-exec: sandbox_apply: Operation not permitted` (manifest compile). With `--disable-sandbox` the build stops with
`unable to write manifest to .../.build/out/.../manifest.json ... Operation not permitted`. With `--build-system native` it stops with
`encountered an I/O error (code: 1) while reading .../output-file-map.json`.
I did not work around these.

## Acceptance (code present, result unverified)
1. Pending Ask card in chat and Activity: `ChatFeatureModule.swift:131` (pendingAsks cards), `SessionState.pendingAsks`. Test: `MacOwnerScenarioTests` "Local model requests an Ask…". unverified.
2. STOP/Resume: `ManagerController.swift:464` sends `run.resume`; `SessionState.swift:785` folds `run.stopped`/`run.resumed`; Approve/Start/Ask Approve disabled with `HebrewCatalog.UI.resumeBeforeApproval`. Tests: `testStopAndResumeReplayAcrossClients`, "Activity replays STOP and Resume". unverified.
3. Step result into `latestDiff` plus chat line with LTR isolates: SessionState and ChatFeatureModule. unverified.
4. Labels from latest run/step events: SessionState, ActivityModel.swift:230. unverified.
5. Bidi: `NativeBidiText.swift`, `HebrewBidi.detectIsolationRanges` now isolates Latin words; test `planStepBidi` in MacHebrewRTLAuditTests. `hebrew-check` not run. unverified.
6. Workspace: `WorkspaceModel.openWorkspace` lists the root; `WorkspaceFeatureView` restores from the project root; `Scripts/bundle-surface.mjs` plus `project.yml` bundle the kit. Test `WorkspaceProjectRootTests`. unverified.

## Commands for the lead (outside the sandbox)
- `cd apps/KnoblerKit && swift build && swift test`
- `cd apps/mac && swift build && swift test`
- `cd apps/mac && xcodegen generate && xcodebuild -scheme KnoblerMac -configuration Release build` (scheme name unverified; check `project.yml`)
- Then repeat the scenario on the installed build through the UI only and record it in `evidence/T120/LEAD_NOTE.md`.

## Files changed
See `git show 2574fda --stat` (23 files under apps/mac, apps/KnoblerKit, evidence/T120). Attempt 2 changed only CHECKPOINT.md and REPORT.md.

## Requests
- Builds and tests cannot run in this session's sandbox (`Operation not permitted`). The lead must run them.

## Open risks
- Compile errors or test failures from attempt 1 are possible and unseen.

## Attempt 3 — fix for the lead's KnoblerKit failures (9 failures, "3 is not equal to 2")
Cause: not a projection defect. The third chat line is the manager result line added by `step.completed` (`SessionState.swift`, "הצעד … הושלם בענף … עם הקומיט …", item 3). `plan.approve` runs the step, so after approval a project's chat is: (1) owner goal, (2) manager plan, (3) manager step-result line. `RealDaemonProjectTests.swift` still expected two, and called its assertions straight after `approvePlan()` before the line arrived (hence only reopen/fresh assertions failed).
Change (test only, `apps/KnoblerKit/Tests/KnoblerKitTests/RealDaemonProjectTests.swift`):
- `assertOwnerFlow` now names all three lines: owner goal with role `.owner`, plan line containing "להוסיף בדיקות", last line role `.manager` containing "הושלם בענף"; chat surface blocks count 3.
- `waitForReplay` waits for 3 messages; it is now awaited after `approvePlan()` and after each reopen of the approved project.
- `assertShows` expects 3 for the approved project (rev 2) and 2 for the unapproved one (rev 1).
Verification: `xcrun swiftc -parse` on the file → ok. `swift test` is **unverified** here (SwiftPM and sandbox-exec are blocked in this sandbox; these tests skip inside it).
Lead must run outside the sandbox: `cd apps/KnoblerKit && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test` → expect 0 failures. Then release `xcodebuild` and the UI-only scenario into `LEAD_NOTE.md`.

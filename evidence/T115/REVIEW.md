# Review T115 — Claude Code, claude-opus-5-5 (implementer: claude:sonnet) — attempt 6

## 1. Rebuilt from the task branch at 859f779
- `CARGO_TARGET_DIR=/tmp/t115r6-target cargo build --offline -p knoblerd` -> `Finished dev profile ... in 13.86s` (fresh build, includes the main merge 5229cf9).
- SwiftPM cannot run in this agent sandbox, so I used the swiftc runners `evidence/T115/kit-test.sh` (KnoblerKit, XCTest) and `evidence/T95/swiftc-test.sh` (Mac app).
- Confinement probe in this sandbox: `/usr/bin/sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` -> `sandbox-exec: sandbox_apply: Operation not permitted`, exit 71. So the tests that need `plan.approve` skip here.
- Attempt-5 diff (`git show ed74b82 -- apps`): both confinement probes now use `-p '(version 1)(allow default)'` instead of `-n no-network`. This is exactly the change LEAD_NOTE.md asked for, and the lead saw it pass in 1.9 s. `ManagerController.sendMessage` now calls `await refreshModels()` before the first `createConversation` (D4).
- CHECKS.txt: `CHECKS: PASS` (`ci.sh --fast` exit 0; apps/mac SKIP for the SwiftPM sandbox reason).

## 2. Accept clauses rerun by me
**A. Swift integration tests with `KNOBLERD_BIN` drive a real `knoblerd` through open folder, new conversation, send, plan shown, approve, start, progress, done, and relaunch restored.**
`TMPDIR=/tmp/t115r6/ KNOBLER_TEST_TMP=/tmp/t115r6 KNOBLERD_BIN=/tmp/t115r6-target/debug/knoblerd sh evidence/T115/kit-test.sh` -> exit 0
```
RealDaemonOwnerScenarioTests testApproveStartProgressDoneAndRelaunchRestoresTheRun  skipped - unverified here: sandbox-exec cannot be applied inside this sandbox
RealDaemonOwnerScenarioTests testFreshClientOpensFolderStartsConversationAndShowsPlanRows  passed (0.802 s)
RealDaemonOwnerScenarioTests testPersistedSelectionUnknownToDaemonIsDroppedWithoutAnError  passed
RealDaemonOwnerScenarioTests testPickerNeverShowsSimWhileDaemonStoresAnotherChoice  passed
RealDaemonOwnerScenarioTests testPickerStoresChoiceInDaemonAndRejectsIneligibleAdapter  passed
RealDaemonOwnerScenarioTests testRelaunchRestoresProjectConversationAndPlanWithoutStaleError  passed (1.404 s)
RealDaemonOwnerScenarioTests testStaleClientCannotSelectSimAfterAnotherClientStoredChoice  passed
RealDaemonProjectTests testCreateThenReopenSameClientThenFreshClient  skipped (sandbox-exec)
RealDaemonProjectTests testNonGitFolderIsRejectedWithHebrewError  passed
RealDaemonProjectTests testOpenThroughSymlinkShowsCanonicalRootAndSameProject  passed
RealDaemonProjectTests testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat  skipped (sandbox-exec)
ScriptedProjectFlowTests (3)  passed
Executed 14 tests, with 3 tests skipped and 0 failures
```
- Open folder, new conversation, send, plan shown, and relaunch with project, conversation and plan restored (no stale error): **pass** against the real daemon.
- Approve, start, progress, done, and relaunch restoring the run: **unverified by me**. `testApproveStartProgressDoneAndRelaunchRestoresTheRun` (RealDaemonOwnerScenarioTests.swift:267-293) asserts the right things: plan approved, run reaches `.done`, every plan step is done with a commit, no error, and after relaunch the same project, the first message and a `.done` run with no error. Its only skip is the confinement probe. The lead's plain-shell run on a6625e5, with this same probe edit made by hand, passed it (LEAD_NOTE.md). Nobody has run the committed version outside the sandbox yet.

**B. The picker lists the daemon's eligible adapters.** `testFreshClientOpensFolderStartsConversationAndShowsPlanRows` and `testPickerStoresChoiceInDaemonAndRejectsIneligibleAdapter`: passed (above). **pass**

**Mac app regression.** `TMPDIR=/tmp/t115r6/ CARGO_TARGET_DIR=/tmp/t115r6-target sh evidence/T95/swiftc-test.sh /Users/owner/Developer/KNOBLER/target/mac-spm/checkouts/SwiftTerm` -> exit 0
```
built: SwiftTerm KnoblerKit KnoblerMac Knobler
✔ Test run with 29 tests in 8 suites passed after 0.923 seconds.
```

**C. Where the sandbox blocks SwiftPM, the lead reruns `swift test` outside it and repeats the flow in the installed app.** The lead ran `swift test` on a6625e5. That run had 3 skips, plus a passing run with the hand-made probe edit. Neither a `swift test` of the committed attempt-5 code nor the installed-app flow is recorded (LEAD_NOTE.md: "the screen was locked, so the hands-on flow is pending"). **unverified, and cannot be checked inside this sandbox**

## 3. Scope
`python3 scripts/plan.py scope T115` -> `22 files changed, 0 out of scope`

## 4. Adversarial probes
- **D4 from attempt 4 (`evidence/T115/review4-probe.swift`).** Client A connects while nothing is stored. Client B stores ollama. A then opens a folder and sends without touching the picker. I ran it by copying it to `/tmp/t115r6-probe` and running kit-test.sh with that directory in place of HebrewCorpusTests:
  `PROBE4 A picker: ollama:qwen2.5-coder:1.5b A conv model: ollama:qwen2.5-coder:1.5b plan executor: ollama:qwen2.5-coder:1.5b daemon stores: ollama:qwen2.5-coder:1.5b A error: nil`
  Before the fix the picker and the conversation model said `sim`. **Fixed.**
- **Silent skip.** I checked every `XCTSkip` in both real-daemon files. The run test and the two approve tests skip only on the confinement probe; the others skip only when `KNOBLERD_BIN` is missing or the host has no eligible adapter. With the binary set and the probe at exit 0, nothing else can skip the run half.

## 5. Defects
- D1 and D4 (earlier attempts): fixed and verified by probes.
- D2 (count-based reopen check): addressed in code by comparing `seq`. The lead's run on a6625e5 shows `RealDaemonProjectTests` passing outside the sandbox, but only because it was skipped there before the probe fix. The approve-dependent assertions are still unverified on the committed code.
- D3 (minor, carried over, does not block): `PlanRows.swift` takes a step row's direction from its title while the text starts with an LTR step id. No fixture covers this.
- No new defects found.

## Lead must run outside the sandbox (this is why the verdict is BLOCKED)
1. `cargo build -p knoblerd && cd apps/KnoblerKit && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test` -> 0 failures and **0 skipped** among `RealDaemon*`, in particular `testApproveStartProgressDoneAndRelaunchRestoresTheRun`, `testCreateThenReopenSameClientThenFreshClient` and `testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat`.
2. `cd apps/mac && swift test` -> all pass.
3. Installed app (`scripts/ci.sh --installed`, then launch, with the screen unlocked):
   - Choose a folder. The project sheet lists the daemon's projects and has no ID field.
   - Open the model picker. It lists the daemon's adapters.
   - Type a goal in the composer and send it. There must be no policy error.
   - Read the plan rows: goal, executor, write boundary, network, budget, steps.
   - Approve, start, and watch the steps reach done. STOP must be visible while the run is running.
   - Quit and reopen. The project, conversation and run must be restored with no stale error.

If 1-3 pass, T115 is PASS. A failure in 1 or 2 is FAIL.

## Open at requirement level
MAC-01: keyboard-only owner scenario in the installed app. HEB-01: visual check that the new views mirror correctly (only the source audit ran). CORE-01: log out and back in with one service instance.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 12:18: lead: swift test 14/14 (0 skipped) and mac 29/29 outside the sandbox; installed-app pass deferred to rc4, unverified (screen locked)
VERDICT: PASS

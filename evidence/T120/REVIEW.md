# Review T120 (attempt 5): Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

Scope of this review: attempt 3 changed only `apps/KnoblerKit/Tests/KnoblerKitTests/RealDaemonProjectTests.swift`, to fix the lead's 9 KnoblerKit failures (`("3") is not equal to ("2")`). Product code under `apps/mac` and `apps/KnoblerKit/Sources` is unchanged since the attempt-4 review (`git diff bd7b195 HEAD -- apps/mac apps/KnoblerKit/Sources` is empty). The merge from main brought daemon changes (`crates/knoblerd/src/{lib,rpc,main,lan}.rs`, phone channel). `target/debug/knoblerd` was rebuilt at 17:09:35, after merge commit 36832c3 (17:09:25).

## 1. Rebuilt from the task branch at 14eddb2

SwiftPM is still blocked here (`sandbox-exec: sandbox_apply: Operation not permitted`, rc=71), so I built directly with `xcrun swiftc` into `$TMPDIR/r5` (Xcode 27.2):
- `swiftc -emit-library -emit-module -enable-testing -module-name KnoblerKit … $(find Sources -name '*.swift')` → exit 0.
- `KnoblerKitTests` built as an `.xctest` bundle (`-plugin-path …/host/plugins/testing`, `-framework XCTest -framework Testing`) → exit 0, no errors.

## 2. Accept clauses

Run: `cd apps/KnoblerKit && KNOBLERD_BIN=<wt>/target/debug/knoblerd KNOBLER_TEST_TMP=$TMPDIR/r5/kt/ xcrun xctest $TMPDIR/r5/KT.xctest` → rc=0
```
Executed 15 tests, with 3 tests skipped and 0 failures (0 unexpected) in 8.550 (8.552) seconds
✔ Test run with 9 tests in 3 suites passed after 0.747 seconds.
'-[KnoblerKitTests.RealDaemonOwnerScenarioTests testStopAndResumeReplayAcrossClients]' passed (1.072 seconds).
'-[KnoblerKitTests.RealDaemonOwnerScenarioTests testApproveStartProgressDoneAndRelaunchRestoresTheRun]' skipped
'-[KnoblerKitTests.RealDaemonProjectTests testCreateThenReopenSameClientThenFreshClient]' skipped
'-[KnoblerKitTests.RealDaemonProjectTests testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat]' skipped
```
The three skips are `requireConfinement()`. This sandbox cannot apply `sandbox-exec`, so `plan.approve` cannot run its step. These are exactly the tests that failed for the lead. Their fix is therefore **unverified** by me against a real step.

| Item | Result here |
|---|---|
| (1) Ask card answered, step runs | unverified here (live model + confinement). The lead's note records that Mac `MacRealDaemonWorkflowTests` "Local model requests an Ask, resumes after STOP, then renders a landed result" **passed** outside the sandbox. |
| (2) STOP → Resume → approve | Resume: **pass** (`testStopAndResumeReplayAcrossClients`, against the rebuilt post-merge daemon). Approve after resume: the lead's Mac live test passed. KnoblerKit's version is skipped here. |
| (3) Diff + chat line | State fold: **pass** in my probe (§4). Real-daemon assertions: skipped here. |
| (4) Labels | Unchanged since attempt 4 (pass for stopped→running). Done label: skipped here. |
| (5) Bidi / Hebrew fixture | Code unchanged since attempt 4, where the HEB-01 audit and `planStepBidi` passed. `HebrewCorpusTests` was not rebuilt this round. |
| (6) Workspace | Code unchanged since attempt 4 (`WorkspaceProjectRootTests` passed). The release bundle is unverified. |
| Lead UI-only run on the installed build in `LEAD_NOTE.md` | **missing**. `LEAD_NOTE.md` records only the test run that found the 9 failures. It says "Release `xcodebuild`, install and the UI-only scenario: after the tests are green." |

Review of the test change: it is correct by design. The third line is the T120 item 3 manager result line (`SessionState.swift:757`, `step.completed`). The assertions now name all three lines: owner goal with role `.owner`, the plan text, and the manager line containing `הושלם בענף`. They count 3 only for the approved (rev 2) project. The lead's failure lines also fit an asynchronous arrival. Old line 160 (directly after `approvePlan()`) and old line 223 did **not** fail, while the later reopen/fresh checks saw 3. The added `waitForReplay` calls (wait for rev 2 and 3 messages, at most 2 s) cover that race. On timeout, `waitForReplay` returns silently and the following assertions fail loudly, which is acceptable.

## 3. Scope

`python3 scripts/plan.py scope T120` → `28 files changed, 0 out of scope`. CHECKS.txt: `CHECKS: PASS`.

## 4. Adversarial probe (scratch program in `$TMPDIR/r5/adv`, not in the repo)

I fed `KnoblerSessionState.apply` with synthetic events: project, `plan.proposed` with step title `הוסף גם שורה ב־README`, `conversation.answered` → 2 messages. Then:
```
PASS approval-lane step.completed (no commit) adds no chat line
PASS step.completed without branch adds no chat line
PASS real step.completed adds exactly one line
last: הצעד הוסף גם שורה ב־README הושלם בענף knobler/integration עם הקומיט aaaa…(40).
PASS line names the step title
PASS replayed seq does not duplicate the line
isolates: [36..42 (README), 63..82 (knobler/integration), 101..141 (commit)]
ALL PASS
```
So the third line cannot come from an Ask lane or from a duplicate replay. Branch, commit and the Latin step word are LTR-isolated.

## 5. Defects

None found in this attempt's change. The nits from attempt 4 stand (non-blocking): the Resume label and the result-line template are literals, not `HebrewCatalog` entries.

## 6. Lead must run (outside the agent sandbox)

```bash
cd <worktree> && cargo build -p knoblerd
cd apps/KnoblerKit && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test
#   expect: 0 failures; testCreateThenReopenSameClientThenFreshClient, testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat
#   and testApproveStartProgressDoneAndRelaunchRestoresTheRun PASS (not skipped)
cd ../mac && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd KNOBLER_LIVE_MODEL=qwen2.5-coder:7b swift test --filter MacRealDaemonWorkflowTests
#   rerun because the daemon changed with the main merge
cd ../mac && xcodegen generate && xcodebuild -scheme Knobler -configuration Release build   # Contents/Resources/surface/index.html must exist
```
Then install that build and do the UI-only scenario with no CLI call: a project with files is listed in Workspace and the editor opens; send the mixed Hebrew/README goal; STOP; Resume; Approve; answer the Ask card in chat; the Diff module shows the diff; the chat names the step, `knobler/integration` and the commit; the plan card and Activity show done. Record it in `evidence/T120/LEAD_NOTE.md`.

Open at requirement level: MAC-01 keyboard-only run and relaunch on the installed app; HEB-01 full-screen mirroring audit; CORE-01 log-out/in. These are outside this task's Accept.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 17:31: owner confirmed
VERDICT: PASS

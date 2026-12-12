# T120 — lead runs outside the sandbox, 10 Dec 2026

## Attempt 3 branch (`3fbddea`), 17:35–17:50

Commands from `REVIEW.md`, plain shell, this worktree.

- `cargo build -p knoblerd` → ok.
- `cd apps/KnoblerKit && KNOBLERD_BIN=… swift test` → `Executed 15 tests, with 0 failures`; `testApproveStartProgressDoneAndRelaunchRestoresTheRun` passed (2.631 s), not skipped; both `RealDaemonProjectTests` cases that failed on attempt 2 pass.
- `cd apps/mac && KNOBLERD_BIN=… KNOBLER_LIVE_MODEL=qwen2.5-coder:7b swift test --filter MacRealDaemonWorkflowTests` → `✔ Test "Local model requests an Ask, resumes after STOP, then renders a landed result" passed after 10.628 seconds.`, `✔ Test run with 2 tests in 1 suite passed`.
  - The same test **failed once** when the whole Mac suite ran together (`swift test` with no filter): `failed after 182.570 seconds`, `Caught error: .rpcError(…)` at `MacOwnerScenarioTests.swift:252`. Not reproduced with the filter. Likely the local model under parallel load; unverified.
- `cargo build --release -p knoblerd -p kn`; `xcodegen generate`; `xcodebuild -scheme Knobler -configuration Release build` → `** BUILD SUCCEEDED **`; `Contents/Resources/surface/index.html` exists; ad-hoc signed.

## Installed and driven through the UI only (computer use), 17:28–17:31

Installed: daemon and `kn` from this branch in `~/.local/opt/knobler-t120-candidate/bin`, `kn service install --lan <LAN_ADDRESS>:4733`; the Release app in `/Applications/Knobler.app` (the rc4 app kept in `~/.local/opt/knobler-phase2-rc4/`); stale copies unregistered with `lsregister -u`; `ps` showed `/Applications/Knobler.app`. Project `knobler-test-project`, adapter ollama `qwen2.5-coder:7b`. No `kn` command was used to drive the scenario (only `kn events` and `git log` to read results).

| Step | Result | Record |
|---|---|---|
| Workspace lists the project files | pass | `lead-ui/01-workspace-files.jpg` |
| Editor opens `README.md` | pass | `lead-ui/02-editor-readme.jpg` |
| Send a mixed Hebrew/README goal | pass | plan revision 3 proposed (journal `plan.proposed`) |
| STOP | pass | stopped banner with the Hebrew reason, Approve disabled: `lead-ui/03-stopped-banner-resume.jpg` |
| Resume | pass | banner cleared, `run.resumed` seq 112 and again before plan 5 |
| Approve the plan | pass | state label `לאחר אישור` |
| Ask card in chat, Approve | pass | `lead-ui/04-ask-card-in-chat.jpg`; `approval.answered` |
| Step result | pass on the second goal | `step.completed` seq 137, branch `knobler/integration`, commit `7d3abbf2289a6b5033478f82f5c988dcaf5a70d8`, diff in the event |
| Plan card shows done | pass | `1/1`, `הושלם`, green step: `lead-ui/05-plan-card-done.jpg` |
| Chat names the step, branch and commit | pass | `lead-ui/06-chat-result-line.jpg` |
| Diff module shows the diff and the branch | pass | `lead-ui/07-diff-module.jpg` |
| Activity shows done | pass | `lead-ui/08-activity-done.jpg` |

The first goal ("…שורה אחת בעברית שמסבירה שהפרויקט מיועד לבדיקות של KNOBLER") failed in the daemon after 25 s: `step.failed` `provider_unavailable`; the sandbox audit shows `cmd=/bin/sh -c false`, the daemon's placeholder when the model's answer is unusable (`rpc.rs` `failed_worker_plan`). The second, more literal goal landed. That is the 7b model, not this task.

## Defects seen in the UI (not blocking this Accept; for follow-up)

1. A newly proposed plan revision still shows the previous run's state on its card: `נכשל`, `0/1` and a red step (`lead-ui/09-new-proposal-shows-old-failed-state.jpg`), until it runs.
2. Approving the old Ask of a plan whose approval had expired gives the generic "מדיניות הפרויקט חסמה את הפעולה"; the card should say the approval expired.
3. A model answer the daemon cannot use is reported as `provider_unavailable`; the owner sees a failed step with no reason. (runtime)
4. Chat transcript: LTR runs are mirrored inside the Hebrew line (`7b:qwen2.5-coder:ollama`, `check-- diff git`), and the transcript does not scroll to the newest line.
5. Activity keeps a row `run-1 בהרצה` beside the finished runs.
6. With the window at its default size the Ask card is clipped to a few pixels under the stopped banner until Resume.

# Review T102

Reviewer: Claude Sonnet 5.5 (implementer: opencode-go/kimi-k3.1-pro).

## Commands and observed output

SwiftPM is blocked in this sandbox (`swift build` -> `sandbox-exec: sandbox_apply: Operation not permitted`), so I rebuilt as the implementer did, from a fresh temp dir `$T=.knobler-dev/tmp/T102/rev`:

```
CARGO_TARGET_DIR=$T/cargo cargo build -p knoblerd        -> Finished dev profile
swiftc -module-name T102Acceptance -o $T/acc <all KnoblerKit sources> evidence/T102/Acceptance/.../AcceptanceMain.swift   -> ok
git init repo (Hebrew README, 1 commit); fresh daemon: knoblerd --root $T/d --port 0
$T/acc real $T/d/daemon.sock $T/repo $T/plain $T/state.json
```
Output (exit 0):
```
PASS real project.create root=.../rev/repo
PASS Hebrew logical bytes and Surface Kit isolation ranges
PASS Hebrew answer and proposal revision: rev=1 digest=8e1f1cd1...9366
PASS approval: state=approved expected_rev=1 digest=8e1f1cd1...9366
PASS relaunch: messages=2 plan_rev=2
PASS real same-folder reopen after relaunch: no duplicate project, conversation preserved
PASS real non-Git folder: התיקייה שנבחרה אינה מאגר Git.
T102 REAL DAEMON ACCEPTANCE PASS
```
Repeated on two more fresh daemons (one with a non-Git subdirectory of the repo as the "plain" folder): same PASS. CHECKS.txt: PASS (apps/mac SKIPped for the same sandbox reason).

## Accept clause
- Create project on a Git repo through `ManagerController` over the real daemon socket: PASS.
- Hebrew goal -> answer + plan revision (rev=1) shown: PASS.
- Approve with plan digest, no `stale_revision`/`policy_denied`: PASS (`state=approved`).
- Non-Git folder gives Hebrew error: PASS.
- Per-entity revision tracking (`expectedRevision(forEntity:)`) and digest in `plan.approve` confirmed in source and by the run (defects 3 and 4 of T99 review).

## Adversarial case and defect
Reusing a daemon that already holds the project, with a **fresh client state file** (lost local state / new client) and `createOrOpenProject` on the same folder: the call returns without error, but `state.activeProject` is nil and `projects.count == 0` (reproduced with a harness copy subscribing to `demo`; err=nil). The picker closes and nothing is opened. The idempotent daemon replay emits no `project.created` event to a client with empty state, and the controller does not fall back to deriving the project from its own request. Not covered by the Accept clause (which is a first-create flow plus same-state relaunch, both pass), so non-blocking, but it breaks the "or opens" half of the Work for a client without persisted state. Suggested fix: after a successful `project.create`, insert the `ProjectRecord` (id, root, name) locally if no event delivered it.

## Other notes
- The acceptance is a harness under `evidence/T102/Acceptance`, not a SwiftPM test target (Tests/ is outside the task's write paths); the Accept clause says the lead reruns SwiftPM tests outside the sandbox.
- Unverified here: Xcode build of `apps/mac` UI (`ProjectFolderPanel`, `MainShellView`), real NSOpenPanel interaction, model picker display; these belong to the T23 interactive card.

## Open at requirement level (MAC-01)
Keyboard-only run of the owner scenario in the installed app, relaunch persistence in the real app, STOP in UI.

VERDICT: PASS

# Report T108

## 1. Task, branch, base, tool and model

- Task T108, `apple-mac`, phase 2, attempt 4. Branch `task-T108`, base `ea41152` (lead's outside-sandbox run). Not committed.
- Claude Code, Claude Sonnet 5.5. Attempt 3's changes (section 3) are committed; attempt 4's are in section 3a.

## 2. Environment

macOS 27.2.1, Apple M3 Pro, Xcode 27.2, real `knoblerd` debug build (sim provider) built from this worktree with
`CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T108/cargo`. SwiftPM is blocked here.

## 3. What was wrong and what changed

The daemon scopes entity ids per project, so every project has a `plan-1` and a `conversation:plan-1`. The client folded all
projects into one projection. Reopening a project after another one showed no plan revision and the other project's chat,
and the first message in a second project failed with `stale_revision`.

- `createOrOpenProject` now always rebuilds from the daemon: `project.get`, drop project-owned state (the known-project
  list stays), replay from seq 0. Late events of a previously subscribed project are ignored.
- The `project.get` event no longer advances the replay position, so an interrupted replay is not skipped on relaunch.
- The replay wait now watches the applied-event count with a 200 ms quiet window, bounded at 5 s.
- New test `testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat` (same client A, B, A, B; fresh client A, B, A).
- Scripted test: its `project.updated` event used the folder path as `project_id`, not the open project's id. Corrected.

## 3a. Attempt 4: the lead's failure

The lead's `swift test` failed 5 assertions: daemon root `/private/var/...`, test expected `/var/...`. Foundation's
`resolvingSymlinksInPath()` drops the `/private` prefix; the daemon's `fs::canonicalize` keeps it. The product is right;
the test now compares with `realpath`. Added `testOpenThroughSymlinkShowsCanonicalRootAndSameProject` (create through a
symlink, reopen by the real path, fresh client through the symlink: one project, canonical root, plan revision 1).

Reproduced here before the fix with `KNOBLER_TEST_TMP` under `/tmp` (also a `/private` symlink):

```text
RealDaemonProjectTests.swift:127: ... XCTAssertEqual failed: ("Optional("/private/tmp/t108.uVSsvq/t108-real-00F2E47D/repo")") is not equal to ("Optional("/tmp/t108.uVSsvq/t108-real-00F2E47D/repo")")
Executed 3 tests, with 5 failures (0 unexpected) in 5.508 (5.509) seconds
```

(same lines as the lead's: 127, 135, 141, 150, 161). After the fix, same `/tmp` base:

```text
Executed 7 tests, with 0 failures (0 unexpected) in 6.842 (6.843) seconds
```

`run-direct-xctest.sh` now honors a preset `KNOBLER_TEST_TMP`.

## 4. Acceptance

> Tests against a real `knoblerd` (sim provider) cover create, reopen from the same client and reopen from a fresh client,
> each ending with the project active and its plan revision shown

**pass** (direct XCTest build of the SwiftPM sources). `TEST_RUNS=5 bash evidence/T108/run-direct-xctest.sh > evidence/T108/XCTEST.txt 2>&1`
exited 0; each of the 5 runs ends like:

```text
Executed 7 tests, with 0 failures (0 unexpected) in 7.245 (7.249) seconds
```

> where the sandbox blocks SwiftPM the lead reruns `swift test` for both packages outside it

**unverified** for attempt 4. Both `swift test --package-path apps/KnoblerKit` and `apps/mac` gave
`sandbox-exec: sandbox_apply: Operation not permitted`. The lead's run of `45b631a` (LEAD_NOTE.md) had only the five
assertions above failing; `HebrewCorpusTests` 5/5 and `apps/mac` 29/29 passed.

> T102 harness moved into SwiftPM test targets

Done in attempts 1 and 2 (`ScriptedProjectFlowTests`, `RealDaemonProjectTests`).

MAC-01 keyboard-only installed-app run and CORE-01 close-all / log out-in run: unverified.
Hebrew: no catalog or rendering code changed. Visual and VoiceOver checks unverified.

## 5. Fixtures and files

`fixtures/hebrew/corpus.json` d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3,
`messages.json` dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c (unchanged).

- Attempt 3: `Controller/ManagerController.swift`, `State/SessionState.swift`, `RealDaemonProjectTests.swift`,
  `ScriptedProjectFlowTests.swift`.
- Attempt 4: `RealDaemonProjectTests.swift`; `evidence/T108/` (`run-direct-xctest.sh`, `XCTEST.txt`, `CHECKPOINT.md`, this report).

`python3 scripts/plan.py scope T108`: `11 files changed, 0 out of scope`. `git diff --check`: exit 0.

## 6. Requests

1. Lead, outside the sandbox:

   ```sh
   cd /Users/owner/Developer/KNOBLER-wt/T108
   cargo build -p knoblerd
   KNOBLERD_BIN="$PWD/target/debug/knoblerd" swift test --package-path apps/KnoblerKit
   swift test --package-path apps/mac
   (cd apps/mac && xcodegen generate)
   xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -configuration Debug \
     -destination 'platform=macOS' -derivedDataPath target/T108-derived CODE_SIGNING_ALLOWED=NO build
   ```

2. Contract proposal: `events.subscribe` has no replay-completion marker (for example a head `seq` in the response).
   Without it the client can only wait for quiet. On a log with long runs of other projects' events the plan can appear
   shortly after `createOrOpenProject` returns.
3. Separate defect seen by reading code, not run: the shell's "open by project id" (`ManagerController.openProject`) sends
   `project.open`, which `crates/knoblerd/src/rpc.rs` does not handle. Only the legacy mock supports it. It needs a task.

## 7. Open risks and next action

- SwiftPM suites on this revision and `xcodebuild` are unverified until the lead runs Request 1.
- Switching projects now discards the other project's local projection, including its history view and last error; it is
  replayed from the daemon when reopened.

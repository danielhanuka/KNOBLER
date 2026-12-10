# Report T115
1. Task T115, branch `task-T115`, base 07974c7, Claude Code / claude-sonnet-5-5.
2. Environment: macOS Darwin 27.2.0 arm64, Swift 6.4.2, Xcode 27.2. Agent sandbox: SwiftPM cannot run (`sandbox-exec: sandbox_apply: Operation not permitted`, even with `--disable-sandbox` the build cannot write), so everything was built with `swiftc` scripts: `evidence/T115/kit-test.sh` (KnoblerKit + XCTest, mine) and `evidence/T95/swiftc-test.sh` (Mac app + Swift Testing). `knoblerd` built with `CARGO_TARGET_DIR=/tmp/t115-target cargo build --offline -p knoblerd`. The daemon cannot apply host confinement here, so `plan.approve` cannot run its step: the run half is **unverified** here.
3. Acceptance
   - **Swift integration tests with `KNOBLERD_BIN` drive a real `knoblerd` through open folder, new conversation, send, plan shown, approve, start, progress, done, relaunch restored.**
     `TMPDIR=/tmp/t115-tmp/ KNOBLER_TEST_TMP=/tmp/t115-tmp KNOBLERD_BIN=/tmp/t115-target/debug/knoblerd sh evidence/T115/kit-test.sh` -> `Executed 12 tests, with 3 tests skipped and 0 failures` (`evidence/T115/kit-tests.txt`).
     Passed here against the real daemon (`RealDaemonOwnerScenarioTests`): fresh client lists no project and shows no error; open folder; first message creates the conversation via `conversation.create` and sends with no policy error; plan rows (goal, executor, write boundary, network, budget, steps) filled from the daemon; relaunch restores project, conversation and plan; a stale persisted error is not restored; a persisted selection unknown to the daemon is dropped without an error; a brand-new client opens a project from the daemon's list (`openListedProject`); a choice the daemon refuses does not stick, an accepted one is stored (`local.adapter.select`) and offered back to another client.
     **Unverified here (skipped, not passed):** `testApproveStartProgressDoneAndRelaunchRestoresTheRun` (approve, start, step progress to `done`, relaunch restores the run), and the two older `RealDaemonProjectTests` that approve (`testCreateThenReopenSameClientThenFreshClient`, `testReopenAcrossTwoProjectsShows...`). They failed identically at the base commit in this sandbox (approve needs `sandbox-exec`); they now skip with that reason. The lead runs them outside the sandbox.
   - **The picker lists the daemon's eligible adapters.** `testFreshClientOpensFolderStartsConversationAndShowsPlanRows`: the offered list equals the daemon's `conversation.models` and contains every adapter id from `local.adapter.options` (here `sim`, `ollama:qwen2.5-coder:1.5b`). **pass**
   - **Mac app builds and its tests run.** `sh evidence/T95/swiftc-test.sh <SwiftTerm checkout>` -> built; 27 of 29 pass incl. the HEB-01 audit (no hard-coded left/right, no bidi control characters) and the kcp-mock keyboard-only owner scenario. The 2 failures (`T53 terminal pane`) look for `target/debug/knoblerd` under the repo root, which this worktree has not built; unrelated to T115 (`evidence/T115/mac-tests.txt`).
   - **Where the sandbox blocks SwiftPM the lead reruns `swift test` outside it and repeats the flow in the installed app.** Commands for the lead, outside the sandbox:
     `cargo build -p knoblerd && cd apps/KnoblerKit && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test` ; `cd apps/mac && swift test` ; `cd apps/mac && xcodegen generate && xcodebuild -project Knobler.xcodeproj -scheme Knobler -configuration Debug build` (scheme name per `project.yml`: **unverified**). Then in the installed app: choose a folder, pick a model, type a goal in the composer, read the plan rows, approve, start, watch steps tick to done, quit and reopen. **unverified**
4. Fixtures: none.
5. Files
   - apps/KnoblerKit/Sources/KnoblerKit/KCP/KCPClient.swift: `listProjects`, `listModels`, `ModelOffer`
   - apps/KnoblerKit/Sources/KnoblerKit/Controller/ManagerController.swift: list projects/models on connect, relaunch rebuild from the daemon, `openListedProject`, `chooseSessionModel`, auto `conversation.create` on first send, stale error dropped on load/connect, run entity id
   - apps/KnoblerKit/Sources/KnoblerKit/Controller/LocalModelDiscovery.swift: installed Ollama model names (loopback, read-only), so the picker offers `ollama:<model>`
   - apps/KnoblerKit/Sources/KnoblerKit/State/SessionState.swift: plan goal/executor/network/budget/steps; run step progress (`step.started/completed/failed`), run `done`/`failed`; steps run during approval are adopted by `run.started`
   - apps/KnoblerKit/Sources/KnoblerKit/Hebrew/PlanRows.swift, HebrewCatalog.swift: labeled rows with per-value direction; new Hebrew strings
   - apps/mac/Features/Chat/ChatFeatureModule.swift: plan rows view, run state and step progress, model picker stores the choice, Start disabled for a running/done run (STOP kept)
   - apps/mac/Features/Shell/MainShellView.swift: project sheet lists the daemon's projects, folder button, ID text field removed
   - apps/KnoblerKit/Tests/KnoblerKitTests/RealDaemonOwnerScenarioTests.swift (new), RealDaemonProjectTests.swift (skip without confinement), ScriptedProjectFlowTests.swift (mock answers `conversation.create`)
   - evidence/T115/kit-test.sh: swiftc XCTest runner for sandboxes
6. Requests
   - The daemon's plan payload has no network or budget field; the app reads them from the Hebrew `presentation` lines (`רשת:`, `תקציב:`). A structured `network`/`budget_cents` in `plan.proposed` would be sturdier (T114 area).
   - `conversation.models` offers bare `ollama`, which `conversation.create`/`local.adapter.select` refuse without a model. The app lists installed models from Ollama's loopback `/api/tags`; the daemon should list them instead.
   - Still open from T114: `unsupported` in `ErrorKind`; the Swift client maps it to `invalid`.
   - MEMORY: SwiftPM cannot run in the agent sandbox; use `evidence/T115/kit-test.sh` (KnoblerKit) and `evidence/T95/swiftc-test.sh` (Mac) with `TMPDIR=/tmp/<x>/ KNOBLER_TEST_TMP=/tmp/<x>` since the default temp dir is not writable.
7. Risks / next
   - Run progress is verified only by unit-level folding and the skipped real-daemon test; step events arrive when `plan.approve` returns (T114 runs steps synchronously), so live progress during a long step is not shown.
   - The Swift Testing based Kit tests were compiled but not run by the XCTest runner here.
   - HEB-01 on the new views is checked by the existing source audit only; no visual check.

## Attempt 2 note
CHECKS.txt reported FAIL only on `cargo test -p knobler-workspace --lib` (a pty/workspace crate; T115 changes nothing under `crates/`). Rerun in this attempt: `cargo test -p knobler-workspace --lib` -> `16 passed; 0 failed`. The earlier failure is a flaky environment-dependent test outside T115 paths (output also showed a network-interface message unrelated to the Mac app). No code change was needed. Swift/real-daemon results above are unchanged; `unverified` outside the sandbox as before.


## Attempt 3 (fix for REVIEW D1)
- Change: `ManagerController.refreshModels` and `chooseSessionModel`. The picker now shows what the daemon stores. While the daemon stores a non-sim choice, `sim` is not offered (the daemon has no way to clear a selection) and the stored choice is always listed and selected. `chooseSessionModel("sim")` is ignored when `sim` is not offered. After a successful `local.adapter.select`, `sim` is removed from the list.
- New test `RealDaemonOwnerScenarioTests.testPickerNeverShowsSimWhileDaemonStoresAnotherChoice` -> passed against the real daemon (`evidence/T115/kit-tests.txt`: 6 tests, 1 skipped (approve needs sandbox-exec), 0 failures).
- Mac app regression: `evidence/T95/swiftc-test.sh` -> `Test run with 29 tests in 8 suites passed` (`evidence/T115/mac-tests.txt`). The earlier line that said 2 Mac tests failed is out of date: all 29 pass.
- Still unverified here: approve/start/progress/done/relaunch (sandbox-exec cannot be applied), `swift test` through SwiftPM, the installed-app flow. Lead commands are unchanged (see above and REVIEW.md).
- Requests: (T114 area, not required for this task) a daemon way to clear the stored adapter selection (for example `local.adapter.select` with `sim`), so the owner can switch back to `sim`. D2 (step row direction without a fixture) is minor and left open.

## Attempt 4 addendum
- D1 fix: `ManagerController.chooseSessionModel` calls `refreshModels()` before accepting `sim`. Test `testStaleClientCannotSelectSimAfterAnotherClientStoredChoice`: pass. `TMPDIR=/tmp/t115r4/ KNOBLER_TEST_TMP=/tmp/t115r4 KNOBLERD_BIN=/tmp/t115r3-target/debug/knoblerd sh evidence/T115/kit-test.sh` -> `Executed 14 tests, with 3 tests skipped and 0 failures`.
- D2 fix: `RealDaemonProjectTests.testCreateThenReopenSameClientThenFreshClient` asserts no duplicate event `seq` and that earlier seqs persist. **unverified** here (skipped: sandbox-exec cannot be applied); lead reruns outside the sandbox.
- Lead command: `cargo build -p knoblerd && cd apps/KnoblerKit && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test --filter RealDaemon` (0 skipped expected), then `cd apps/mac && swift test`, then the installed-app flow.

## Attempt 5 addendum
- Probe fix: `RealDaemonProjectTests.requireConfinement` and `RealDaemonOwnerScenarioTests.canConfine` use `sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` (the lead showed `-n no-network` exits 137 on this macOS, so the run test never executed; with the inline profile it passed in 1.9 s).
- D4: `ManagerController.sendMessage` re-reads `conversation.models` (`refreshModels()`) before creating the first conversation.
- Command: `TMPDIR=/tmp/t115x/ KNOBLER_TEST_TMP=/tmp/t115x KNOBLERD_BIN=/tmp/t115r3-target/debug/knoblerd sh evidence/T115/kit-test.sh` -> `Executed 14 tests, with 3 tests skipped and 0 failures`.
- Remaining skips here, all `unverified`: the 3 tests needing `plan.approve` (testApproveStartProgressDoneAndRelaunchRestoresTheRun, testCreateThenReopenSameClientThenFreshClient, testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat). Reason: `sandbox-exec -p ...` fails with `sandbox_apply: Operation not permitted` inside the agent sandbox. Outside it they must run, not skip: `cd apps/KnoblerKit && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test --filter RealDaemon`.
- Installed-app flow still pending with the lead.

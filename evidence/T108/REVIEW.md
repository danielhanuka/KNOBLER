# Review T108 — OpenCode, GPT-6 Luna (implementer: claude:sonnet / Claude Sonnet 5.5)

## 1. Rebuilt from task branch

Reviewed branch `task-T108` at `d12cb88` (product changes under review are in `9c69d9b`; HEAD also contains the supervisor-check commit).

Command:

```sh
CARGO_TARGET_DIR="$PWD/evidence/T108/cargo" cargo build -p knoblerd
```

Observed final output:

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.95s
```

Then ran the current Swift sources and real daemon:

```sh
CARGO_TARGET_DIR="$PWD/evidence/T108/cargo" \
KNOBLER_TEST_TMP="$PWD/evidence/T108/test-tmp" \
bash evidence/T108/run-direct-xctest.sh
```

Observed output (complete run: four real-daemon tests and three scripted tests):

```text
Test Case '-[KnoblerKitTests.RealDaemonProjectTests testCreateThenReopenSameClientThenFreshClient]' passed (1.864 seconds).
Test Case '-[KnoblerKitTests.RealDaemonProjectTests testNonGitFolderIsRejectedWithHebrewError]' passed (0.397 seconds).
Test Case '-[KnoblerKitTests.RealDaemonProjectTests testOpenThroughSymlinkShowsCanonicalRootAndSameProject]' passed (1.475 seconds).
Test Case '-[KnoblerKitTests.RealDaemonProjectTests testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat]' passed (3.417 seconds).
Executed 4 tests, with 0 failures (0 unexpected) in 7.153 (7.153) seconds
Executed 3 tests, with 0 failures (0 unexpected) in 0.264 (0.265) seconds
Executed 7 tests, with 0 failures (0 unexpected) in 7.417 (7.419) seconds
```

## 2. Accept clause rerun

> Tests against a real `knoblerd` (sim provider) cover create, reopen from the same client and reopen from a fresh client, each ending with the project active and its plan revision shown; where the sandbox blocks SwiftPM the lead reruns `swift test` for both packages outside it.

- **Real-daemon flow: pass.** The rebuilt `knoblerd` and direct XCTest command above passed. `testCreateThenReopenSameClientThenFreshClient` asserts the project is active after create and same-client reopen, then opens the existing daemon project from an empty `InMemorySessionPersistence` client and asserts it active with approved plan revision 2 shown. It also checks the picker closes and the expected entity revision is 2. The daemon test uses the sim provider by default.
- **SwiftPM reruns: blocked/pending.** I independently tried both required commands:

```sh
KNOBLERD_BIN="$PWD/.knobler-dev/tmp/T108/cargo/debug/knoblerd" swift test --package-path apps/KnoblerKit
```

```text
sandbox-exec: sandbox_apply: Operation not permitted
Exit code: 1
```

```sh
KNOBLERD_BIN="$PWD/.knobler-dev/tmp/T108/cargo/debug/knoblerd" swift test --package-path apps/mac
```

```text
sandbox-exec: sandbox_apply: Operation not permitted
Exit code: 1
```

Both failed while compiling the SwiftPM manifest; the sandbox also denied creating `.build/debug`. The current-revision lead rerun required by the clause is not evidenced. Lead must run outside this sandbox, from the repository root:

```sh
cargo build -p knoblerd
KNOBLERD_BIN="$PWD/target/debug/knoblerd" swift test --package-path apps/KnoblerKit
swift test --package-path apps/mac
```

The test cases are now in `apps/KnoblerKit/Tests/KnoblerKitTests/RealDaemonProjectTests.swift` and `ScriptedProjectFlowTests.swift`; `Package.swift` declares `KnoblerKitTests`. The historical `evidence/T102/Acceptance` archive remains in place and is not the package test target.

## 3. Scope

Command:

```sh
python3 scripts/plan.py scope T108
```

Observed output:

```text
11 files changed, 0 out of scope
```

`git diff --check` exited 0.

## 4. Adversarial probe

The real-daemon run exercised two adversarial flows:

- `testOpenThroughSymlinkShowsCanonicalRootAndSameProject`: creates via a symlink, reopens via the real path, then uses a fresh client via the symlink; verifies canonical root, same project id, active project, and plan revision 1. Passed.
- `testReopenAcrossTwoProjectsShowsOnlyThatProjectsPlanAndChat`: alternates projects with colliding per-project entity IDs, then repeats from a fresh client; verifies each project's own chat and revision are shown. Passed.

## 5. Defects and open items

- No product-code defect found in the tested acceptance flows.
- **Acceptance verification remains blocked** on SwiftPM for both packages. This is the exact current-revision lead rerun required by the Accept clause; see commands above.
- Open at requirement level, not part of this task's acceptance: MAC-01 keyboard-only installed-app owner scenario and conversation persistence across app relaunch; CORE-01 close-all-clients / log-out-in service-instance continuity and reconnection.
- Requests: `CARGO_TARGET_DIR="$PWD/.knobler-dev/tmp/T108/cargo" cargo build -p knoblerd` was denied with `Operation not permitted`; the daemon was rebuilt under the allowed `evidence/T108/` path. Lead must run the SwiftPM commands above outside the sandbox.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 00:24: lead swift test run outside the sandbox: evidence/T108/LEAD_NOTE.md
VERDICT: PASS

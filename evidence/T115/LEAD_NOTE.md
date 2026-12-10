# Lead note — 10 Dec 2026 (plain-shell CI on main `1905855..` after T114/T117)

Full `scripts/ci.sh --installed` on main fails at one step, and it is in this task's paths:

`apps/KnoblerKit/Tests/KnoblerKitTests/RealDaemonProjectTests.swift:152` — `testCreateThenReopenSameClientThenFreshClient`: `XCTAssertEqual failed: ("7") is not equal to ("5") - idempotent reopen must not duplicate`.

Since T114 the daemon appends more events around an approved plan (`step.started`, `step.queued`/`step.completed`, and `project.opened` when `project.open` is called). The second `createOrOpenProject` rebuilds from the daemon and now sees 2 more history rows. Decide which is right and make the suite pass against the current daemon:
- If the extra rows are real daemon events that arrived after the first count, the test must compare by event `seq` set (no duplicate `seq`), not by count taken before the events settled.
- If the client re-adds rows it already has, fix the rebuild to dedupe by `seq`.

Everything else in that CI run passed, including the installed-build gate. The lead reruns `swift test` for `apps/KnoblerKit` and `apps/mac` outside the sandbox when this comes to review.

## Lead plain-shell runs for the BLOCKED review — 10 Dec 2026 (branch `a6625e5`, contains main)

`KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test`:
- `apps/KnoblerKit`: 14 executed, 0 failures, **3 skipped**; Swift Testing suites 9 + 5 passed. `RealDaemonProjectTests` passes now (the 7-vs-5 failure is gone).
- `apps/mac`: 29 tests in 8 suites passed.

**One defect.** `testApproveStartProgressDoneAndRelaunchRestoresTheRun` (approve → start → progress → done → relaunch, the centre of the Accept) is skipped in a plain shell too. Its probe `canConfine` runs `/usr/bin/sandbox-exec -n no-network /usr/bin/true`, which exits **137** on this macOS 27.2.1 outside any sandbox. `/usr/bin/sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` exits 0. So the test never runs anywhere.

With the probe changed locally to the `-p '(version 1)(allow default)'` form (then restored), the test **passed** in 1.9 s. Fix:
- Use the inline-profile probe.
- When `KNOBLERD_BIN` is set and the probe succeeds, the test must run, not skip.
- List the remaining skips with their reasons in REPORT.md.

Installed-app pass: the lead built the app from this branch and started this branch's daemon on `~/.knobler`; the screen was locked, so the hands-on flow is pending and will be recorded here.

## Lead plain-shell runs after attempt 5 — 10 Dec 2026
- `apps/KnoblerKit`: `Executed 14 tests, with 0 failures`, **0 skipped** (the approve → start → progress → done → relaunch test now runs and passes: 4 tests in 9.1 s in its suite); Swift Testing 9 + 5 passed.
- `apps/mac`: `Test run with 29 tests in 8 suites passed`.
- Release build of the app from this branch: succeeded.

**Unverified:** "repeats the flow in the installed app". The Mac's screen was locked during both tries (`app_screenshot` returns no picture). Lead decision: merge on the test evidence so `phase2-rc4` can be built; the hands-on pass happens on the installed rc4 before the T23 owner card, and is recorded in the lead log. Any defect it finds is filed as a new task before T23.

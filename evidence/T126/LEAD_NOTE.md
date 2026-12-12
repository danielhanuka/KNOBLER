# T126 — lead run outside the sandbox, 10 Dec 2026 19:50

The Swift fixture patch from `REPORT.md` (Requests) was applied to `apps/ios/Tests/KnoblerIOSTests/RealDaemonTests.swift` in this worktree for the run, then taken out again: the file is outside this task's paths, so the lead commits the same patch on main right after the merge.

`cargo build -q -p knoblerd` on this branch, then five runs in a row of
`KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios --filter RealDaemon`,
with the installed `com.knobler.knoblerd` LaunchAgent (phase2-rc5) and `ollama serve` running:

```
T19 concurrent approve [mac, phone]: ["accepted", "refused stale_revision"]
✔ Test run with 1 test in 1 suite passed after 21.837 seconds.
✔ Test run with 1 test in 1 suite passed after 21.310 seconds.
✔ Test run with 1 test in 1 suite passed after 21.484 seconds.
✔ Test run with 1 test in 1 suite passed after 21.424 seconds.
✔ Test run with 1 test in 1 suite passed after 21.441 seconds.
```

(the `T19 concurrent approve` line was the same in all five). The cause in the report is confirmed in practice: the fixture repository had no commit, so step preparation failed after the approval was journaled.

Not closed by this task (reviewer's concern, lead agrees): the daemon still answers `outcome_unknown` when step preparation fails after `plan.approved` is journaled. That is the deliberate fail-closed behaviour covered at `rpc.rs:5888`; a clearer answer for that case is a separate follow-up.

# Checkpoint T76 — 2026-12-10 — Claude Code claude-opus-5-5 (review attempt 17)
## Done
- Implementation: D1 and D2 from review attempt 16 are fixed (attempt 13).
- Review attempt 17: Accept clauses A, B and C pass under the swiftc harness against the real daemon. The adversarial probe (raw writes, grant limited to one PTY) passes. The iOS Simulator type-check passes. Verdict: PASS (see REVIEW.md).
## Next
- The supervisor merges. The lead runs `swift test --package-path apps/ios` and `xcodebuild` outside the sandbox, and looks at the pre-existing `RealDaemonTests` failure on main.
## Decisions
- `RealDaemonTests` fails the same way on main, so it does not count against T76.
## Open questions / blockers
- none
## How to verify
- `KNOBLER_REQUIRE_PTY=1 KNOBLERD_BIN=$PWD/target/debug/knoblerd sh evidence/T76/review/run-tests.sh <out>` → the T76 suite passes. Only `RealDaemonTests` fails, and it already fails on main.

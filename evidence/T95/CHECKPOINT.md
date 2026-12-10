# Checkpoint T95 — 2026-12-09 — OpenCode, Kimi K3.1 Pro (attempt 8)
## Done
- Resumed from the attempt-7 checkpoint and `CHECKS.txt`; `evidence/T95/REVIEW.md` is absent. The finished product integration is preserved and no source defect has been reported.
- Current branch `task-T95`, HEAD `0484807a1f9779f2f2421caacd429d04e79d7b34`; `python3 scripts/plan.py scope T95` reports `30 files changed, 0 out of scope`.
- Acceptance clause `swift build --package-path apps/mac`: exact command rerun in attempt 8 and still **blocked before source compilation**, exit 1 on the denied `apps/mac/.build/repositories` write and nested `sandbox-exec` (`sandbox_apply: Operation not permitted`). Verbatim log: `evidence/T95/swift-build-attempt8.txt`.
## Next
- Rerun the direct-`swiftc` supporting harness against the pinned SwiftTerm checkout to confirm the unchanged source and tests, then refresh REPORT.md with the unchanged sandbox blocker.
## Decisions
- Keep the completed implementation. Do not bypass Seatbelt, replace SwiftPM with the evidence-only harness, skip Mac CI, or edit out-of-scope supervisor files.
- No commit, merge, push, ledger edit or generated-file edit.
## Open questions / blockers
- Attempt 7 was blocked before source compilation by denied `apps/mac/.build` writes, nested SwiftPM sandbox application and Foundation atomic writes; attempt 8 must establish whether that environment restriction remains.
- GUI-only acceptance remains unverified without app launches.
## How to verify what is done
- `swift build --package-path apps/mac` -> attempt-8 result will be recorded in `evidence/T95/swift-build-attempt8.txt`.
- `sh evidence/T95/swiftc-test.sh "$TMPDIR/mac-spm/checkouts/SwiftTerm"` -> supporting harness previously passed 19 tests in 6 suites.
- `python3 scripts/plan.py scope T95` -> `30 files changed, 0 out of scope`.

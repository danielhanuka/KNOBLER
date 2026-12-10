# Checkpoint T57 — 2026-12-09 — OpenCode / GPT-6 Luna
## Done
- Task Accept (review attempt 4): PASS in rebuilt component probes. Beginner/professional preset switches sync selected module; pane/layout, workspace root, open files, active terminal, and saved scroll state survive a fresh `LayoutModel`. Live `knoblerd` + SwiftTerm reopened the terminal at its saved scroll position; WKWebView restored editor scroll. `WorkspaceFeatureViewModel.restoreSession` reopened two files and `switchToFile` selected the secondary file. Exact commands/results are in `evidence/T57/REVIEW.md`.
- Adversarial case: two-file restoration and secondary-tab switching pass; NaN/Infinity scroll values do not corrupt persisted state; two corrupt files created within one second are preserved separately during recovery.
## Next
- Reviewer work complete; supervisor may proceed to the next task/review gate.
## Decisions
- Use direct `swiftc` rebuilds and real WKWebView/SwiftTerm/knoblerd probes because SwiftPM is denied writes by nested Seatbelt.
## Open questions / blockers
- Interactive SwiftUI app quit/relaunch remains unverified in this sandbox; component-level persistence, restore, terminal and editor behavior were checked.
## How to verify what is done
- `swift test --package-path apps/mac` -> `sandbox-exec: sandbox_apply: Operation not permitted`.
- `python3 scripts/plan.py scope T57` -> `19 files changed, 0 out of scope`.

## Attempt 4
- Fix for review defect 1: `WorkspaceFeatureModule.swift` restore now reopens every file in `session.openFiles` (active last; vanished files are dropped from the session) and the detail pane shows a tab strip (when >1 file open) to switch between them.
- Verified: `swiftc -typecheck` of KnoblerKit + all `Features/**` exits 0 (no errors). `swift build/test` still blocked by the nested sandbox (`sandbox_apply: Operation not permitted`) — unverified.

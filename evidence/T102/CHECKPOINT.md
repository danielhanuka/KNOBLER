# Checkpoint T102 — 2026-12-09 — OpenCode / Kimi K3.1 Pro
## Done
- Owner acceptance against the real T99 `knoblerd`: `project.create` opened the disposable Git root; a Hebrew goal produced the Hebrew answer and plan revision 1; approval sent that plan's `expected_rev=1` plus the exact displayed digest and succeeded with no `stale_revision` or `policy_denied`.
- Real same-folder reopen after relaunch was idempotent and preserved both chat messages. A plain folder was refused with `התיקייה שנבחרה אינה מאגר Git.` and the picker stayed open.
- MAC-01 regression against `kcp-mock`: keyboard command path covered picker, conversation, composer, send, proposal, approval, run, diff, Hebrew history search and STOP; relaunch restored two messages and ten history events.
- Proposal revision and model picker are native SwiftUI; listed real projects now reopen through `project.create(root)`, while the typed identifier path remains legacy-mock compatible.
- Full KnoblerKit and Mac feature sources type-check with `swiftc`; the scripted per-entity/Hebrew harness, real-daemon harness, legacy keyboard harness, corpus tests, static Hebrew audit and `git diff --check` pass.
## Next
- Write `evidence/T102/REPORT.md` with verbatim deciding output, fixture hashes, sandbox limitations and the exact Xcode build command for the lead. Do not commit or merge.
## Decisions
- Keep the T25 global-revision mock in explicit legacy compatibility mode; T99 `project.created` history uses per-entity revisions everywhere.
- Use an ASCII-safe stable project ID derived from the canonical root because the real registry rejected a raw path as `project_id`; preserve the exact canonical root in payload.
- Mark actual app launch, NSOpenPanel interaction, VoiceOver, Dynamic Type, dark-mode contrast and clipboard round-trip unverified: they require the lead outside nested Seatbelt.
## Open questions / blockers
- T101 is not merged here, so its future eligible-adapter list cannot be integration-tested; `availableSessionModels` is the exposed population point and currently contains `sim`.
- SwiftPM `swift build` / `swift test` remain unverified because nested Seatbelt denies SwiftPM/XCBuildData atomic writes, also documented by `scripts/ci.sh` lines 151–157.
## How to verify what is done
- `<task-temp>/t102-acceptance real <daemon.sock> <git-root> <plain-folder> <state-file>` -> `T102 REAL DAEMON ACCEPTANCE PASS`.
- `<task-temp>/t102-acceptance legacy <mock.sock> <state-file>` -> `T102 LEGACY KEYBOARD OWNER PASS rev=10 seq=10 messages=2 diff=1 history=10 STOP=stopped`.
- `python3 fixtures/hebrew/test_fixtures.py` -> `Ran 3 tests ... OK`.

## Reviewer pass (attempt 1)
- Rebuilt knoblerd and the harness; real-daemon acceptance passes on a fresh daemon. Edge case: re-opening an already-registered folder from empty client state leaves no active project (see REVIEW.md).

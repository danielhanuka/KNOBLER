# Checkpoint T120 — 2026-12-10 — Codex
## Done
- Worktree and assignment confirmed.
## Next
- Implement KCP projections for Ask, STOP/Resume, step results and Activity.
## Decisions
- Project and approval status follow daemon events.
## Open questions / blockers
- Installed UI acceptance requires the lead.
## How to verify what is done
- `python3 scripts/plan.py orient` identifies task-T120.

- Clauses 1–4: Ask and STOP/Resume command and event projections are wired into Chat and Activity. Landed step events expose branch, diff and a manager result line. The plan card reads its own run.

## Attempt 2 (Claude Sonnet 5.5)
- Reviewed attempt-1 commit 2574fda: all six items have code and tests (Ask card, Resume, step result, labels, NativeBidiText + HebrewBidi Latin isolates, Workspace root listing + bundled kit via bundle-surface.mjs/project.yml).
- Could NOT build or test: `swift build`/`swift test` fail in this sandbox ("sandbox-exec: sandbox_apply: Operation not permitted", then XCBuild "Operation not permitted" on .build). Not worked around.
- Next: lead runs the commands in REPORT.md outside the sandbox and fixes any compile/test failure.

# Checkpoint T120 review — 2026-12-10 16:00 — Claude Code, claude-opus-5-5 (reviewer, attempt 4)
## Done
- Built KnoblerKit, SwiftTerm 1.99.5 (ec2cb009), KnoblerMac and all three test targets with direct `swiftc` into $TMPDIR (SwiftPM is blocked by nested Seatbelt).
- KnoblerKit tests: 15 XCTest (3 skipped for host confinement) + 9 Swift Testing pass; HebrewCorpusTests 5/5 pass.
- Mac tests: 33/34 pass, 1 skipped (live model + host confinement).
- Adversarial STOP/Resume against a real knoblerd (two clients, stale revision, double stop): 3/3 pass.
## Next
- The lead runs the commands under "Lead must run" in REVIEW.md outside the sandbox, then writes LEAD_NOTE.md.
## Decisions
- Verdict BLOCKED: everything checkable here passes. The step-run tests need nested sandbox-exec and KNOBLER_LIVE_MODEL, and LEAD_NOTE needs the installed UI.
## Open questions / blockers
- See REVIEW.md §6.
## How to verify what is done
- See REVIEW.md §2 commands.

## Attempt 3 (Claude Sonnet 5.5)
- Fixed lead's 9 KnoblerKit failures: third chat line is the intended step-result line; tests now assert three named lines and wait for replay. Parse-checked only. Next: lead reruns KnoblerKit swift test outside sandbox, then xcodebuild + UI scenario.

# Checkpoint T120 review attempt 5 — 2026-12-10 — Claude Code, claude-opus-5-5
## Done
- Rebuilt KnoblerKit and its tests with swiftc at 14eddb2. XCTest: 15 tests, 3 skipped (confinement), 0 failures. Swift Testing: 9/9 pass.
- Reviewed the attempt-3 test change: it is correct by design. Synthetic-event probe confirms the third line comes only from a real step.completed (branch+commit) and is not duplicated on replay.
## Next
- The lead runs REVIEW.md §6 outside the sandbox, then the UI-only scenario, and writes it into LEAD_NOTE.md.
## Decisions
- BLOCKED: the remaining clauses need host confinement, a local model, xcodebuild and the installed UI.
## Open questions / blockers
- See REVIEW.md §6.
## How to verify what is done
- See REVIEW.md §2.

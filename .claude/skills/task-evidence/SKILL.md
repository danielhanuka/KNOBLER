---
name: task-evidence
description: Formats for evidence/<TASK>/CHECKPOINT.md, REPORT.md and REVIEW.md in the KNOBLER repository. Use when starting, resuming, finishing, handing over or reviewing a task from IMPLEMENTATION_TODOS.md.
---

# Task evidence

Evidence is how work passes between agents of any vendor. A session can end at any moment (quota, crash, time limit), so the files below are written as you go, not at the end. All three live in `evidence/<TASK>/` inside the task's worktree. Never invent a measurement; write `unverified` beside anything you did not run.

## CHECKPOINT.md — update after every acceptance clause and before any long step

The next session, possibly another vendor's agent with no memory of yours, resumes from this file alone.

```markdown
# Checkpoint <TASK> — <date time> — <your tool and model>
## Done
- <acceptance clause or step>: <what exists now, file paths>
## Next
- <the very next action, concrete enough to start without rereading everything>
## Decisions
- <choice made and why, so it is not reopened>
## Open questions / blockers
- <question, or "none">
## How to verify what is done
- `<command>` -> <expected result>
```

## REPORT.md — the implementer's final file; its existence means "ready for checks"

```markdown
# Report <TASK>
1. Task, branch `task-<TASK>`, base revision, tool and model
2. Environment: hardware, OS, toolchain versions actually used
3. Acceptance — one block per `Accept:` clause:
   - clause text
   - exact command or device steps
   - output, verbatim (trim long output, keep the deciding lines)
   - result: pass | fail | unverified (why)
4. Fixture hashes (sha256) where fixtures were used
5. Files added or changed, one line each
6. Requests: anything needed outside the task's paths, contract changes, `Operation not permitted` events
7. Open risks and the next action
```

If the task cannot be completed (missing device, entitlement, login, provider eligibility), write `BLOCKED: <exact cause and the step the owner must take>` at the top and stop. Do not narrow the task to make it pass.

## REVIEW.md — the reviewer's file; a different agent and model than the implementer

Distrust the report. `evidence/<TASK>/CHECKS.txt` holds the supervisor's deterministic results.

```markdown
# Review <TASK> — reviewer tool and model (implementer: <model>)
1. Rebuilt from the task branch at <revision>: commands and result
2. Each `Accept:` clause rerun by me: command, verbatim output, pass | fail
3. Scope: `python3 scripts/plan.py scope <TASK>` output
4. Adversarial probe: what I tried to break and what happened
5. Defects: file, line, what is wrong, how to reproduce
VERDICT: PASS
```

The last line is exactly one of `VERDICT: PASS`, `VERDICT: FAIL`, `VERDICT: BLOCKED`. FAIL sends the task back with this file attached; BLOCKED goes to the owner.

## Rules

- Write only inside the task's `paths` and `evidence/<TASK>/`. Never commit, merge, push, tick a box or edit the ledger; the supervisor does.
- No secrets, tokens or personal data in evidence. Screenshots and logs sit beside the three files.

Shared memory: a durable gotcha worth keeping for other agents goes under Requests in `REPORT.md` as `MEMORY: <one line>`; the lead copies it to `.agents/memory/`.

<!-- GENERATED mirror of .agents/skills/task-evidence/SKILL.md by `scripts/plan.py gen`. Edit the source. -->

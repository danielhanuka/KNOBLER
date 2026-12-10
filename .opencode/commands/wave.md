---
description: Show the project state, the plan's health and what can run now
agent: lead
---

Project state:
!`python3 scripts/plan.py orient`

Supervisor state:
!`python3 scripts/devloop.py status`

Summarize in a few lines: what is running, what is stuck and why, what is ready. Do not start any session yourself; the owner runs `python3 scripts/devloop.py run`. If something is `needs_lead`, say what you would do, per `.agents/skills/lead-operations/SKILL.md`.

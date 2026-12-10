---
description: Run the deterministic checks for a task and start its independent review - /verify T14
agent: lead
---

Checks and review launch for task $1:
!`python3 scripts/devloop.py review $1`

Report the check result above verbatim. If the checks failed, name the failing command and stop; the task goes back to an implementer. If they passed, a reviewer session on a different model was started; follow it with `python3 scripts/devloop.py status`.

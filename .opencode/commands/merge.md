---
description: Merge a task that has a PASS review, tick it and show what it unblocked - /merge T14
agent: lead
---

Merge of task $1 (refused unless `evidence/$1/REVIEW.md` ends with `VERDICT: PASS`):
!`python3 scripts/devloop.py merge $1`

Now unblocked:
!`python3 scripts/plan.py ready`

Report the merge result verbatim and list the tasks that became ready. Never merge by any other command.

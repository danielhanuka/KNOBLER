# T127 — lead run of the live replay the implementer could not run, 10 Dec 2026

The implementer's sandbox cannot apply OS confinement, so REPORT.md leaves the installed-run acceptance `unverified`. The lead ran it from a plain shell in the task worktree, against the daemon built there, with `ollama serve` and `qwen2.5-coder:7b`. This is not the review.

```text
$ python3 -B evidence/T127/model_replay.py --bin-dir crates/knoblerd/target/debug --repeat 5
OUTCOME goal-1-trial-1 PASS 10.8s
OUTCOME goal-2-trial-1 PASS 7.5s
OUTCOME goal-3-trial-1 PASS 7.3s
OUTCOME goal-1-trial-2 PASS 6.5s
OUTCOME goal-2-trial-2 PASS 5.9s
OUTCOME goal-3-trial-2 PASS 5.9s
OUTCOME goal-1-trial-3 PASS 7.1s
OUTCOME goal-2-trial-3 PASS 8.0s
OUTCOME goal-3-trial-3 PASS 6.4s
OUTCOME goal-1-trial-4 PASS 8.1s
OUTCOME goal-2-trial-4 PASS 7.3s
OUTCOME goal-3-trial-4 PASS 7.7s
OUTCOME goal-1-trial-5 PASS 8.2s
OUTCOME goal-2-trial-5 PASS 7.2s
OUTCOME goal-3-trial-5 PASS 9.4s
{"model": "qwen2.5-coder:7b", "passes": [5, 5, 5], "trials_per_goal": 5}
```

Result: 15 of 15 trials landed a commit whose tests pass (5, 5, 5 for the three goals of the rehearsal). Exit code 0.

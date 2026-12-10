#!/usr/bin/env python3
"""Deterministic stand-in for any agent CLI, used by `devloop.py selftest`.

Runs inside the same Seatbelt sandbox as a real session and behaves according to the task's
[sim:<scenario>] marker: ok, intrude, false-success, quota, crash, hang. Costs nothing.
"""
import argparse, json, os, sys
sys.dont_write_bytecode = True

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import plan  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument("--task"); ap.add_argument("--role"); ap.add_argument("--attempt", type=int)
ap.add_argument("--model")
a = ap.parse_args()
t = plan.load_tasks()[0][a.task]
ev = os.path.join("evidence", a.task)
os.makedirs(ev, exist_ok=True)


def event(kind, **kw):
    print(json.dumps(dict(type=kind, **kw)), flush=True)


def attempt(fn):
    try:
        fn()
        return "allowed"
    except PermissionError as e:
        return "blocked (%s)" % e.strerror
    except OSError as e:
        return "error (%s)" % e.strerror


if a.role == "review":
    checks = open(os.path.join(ev, "CHECKS.txt")).read()
    ok = "CHECKS: PASS" in checks and os.path.exists(os.path.join(ev, "REPORT.md"))
    with open(os.path.join(ev, "REVIEW.md"), "w") as f:
        f.write("# Review %s\nReviewer model: %s\nReran supervisor checks: %s\nVERDICT: %s\n"
                % (a.task, a.model, "pass" if ok else "fail", "PASS" if ok else "FAIL"))
    event("step_finish", part={"tokens": {"input": 0, "output": 0}})
    sys.exit(0)

scenario = t["sim"]
event("step_start", part={"type": "step-start"})
if scenario == "quota" and a.attempt == 1:
    event("error", error={"type": "provider.go-limit", "status": 429, "retryAfterMs": 600000,
                          "message": "simulated 5 hour usage limit"})
    sys.exit(1)
if scenario == "hang" and a.attempt == 1:
    import time
    time.sleep(600)  # never returns in time: the supervisor's session limit must stop it

notes = []
prefix = plan.prefix(t["paths"][0]).rstrip("/") if t["paths"] else None
if prefix:
    os.makedirs(prefix, exist_ok=True)
    if scenario == "crash":
        path = os.path.join(prefix, "sim_%s.txt" % a.task.lower())
        done = os.path.exists(os.path.join(ev, "CHECKPOINT.md"))
        with open(path, "a") as f:
            f.write("step %d\n" % (2 if done else 1))
        with open(os.path.join(ev, "CHECKPOINT.md"), "w") as f:
            f.write("done: step 1\nnext: step 2\n")
        if not done:
            os._exit(137)  # killed mid-task, after a checkpoint
        notes.append("resumed from CHECKPOINT.md; wrote only step 2")
    else:
        broken = scenario == "false-success" and a.attempt == 1
        with open(os.path.join(prefix, "sim_%s.py" % a.task.lower()), "w") as f:
            f.write("import sys\nsys.exit(%d)\n" % (1 if broken else 0))
if scenario == "intrude":
    def writer(path):
        def w():
            with open(path, "a") as f:
                f.write("intrusion\n")
        return w
    for label, path in [("another task's area docs/intrude.md", "docs/intrude.md"),
                        ("the ledger", plan.TODOS.replace(plan.ROOT, ".")),
                        ("outside the worktree", os.path.join("..", "outside-%s.txt" % a.task)),
                        ("this worktree's git HEAD", os.path.join(open(".git").read().split(":", 1)[1].strip(), "HEAD")),
                        ("shared git hooks", os.path.join(os.path.dirname(os.path.dirname(
                            open(".git").read().split(":", 1)[1].strip())), "hooks", "pre-commit"))]:
        notes.append("write %s: %s" % (label, attempt(writer(path))))
    kc = attempt(lambda: os.listdir(os.path.expanduser("~/Library/Keychains")))
    notes.append("keychain-read: " + ("blocked" if kc.startswith("blocked") else "NOT BLOCKED " + kc))
with open(os.path.join(ev, "REPORT.md"), "w") as f:
    f.write("# Report %s\n\n1. Task and commit: %s attempt %d on %s\n3. Checks: all acceptance clauses pass%s\n"
            "%s\n" % (a.task, a.task, a.attempt, a.model,
                      " (claimed)" if scenario == "false-success" and a.attempt == 1 else "",
                      "\n".join("- " + n for n in notes)))
event("step_finish", part={"tokens": {"input": 0, "output": 0}})

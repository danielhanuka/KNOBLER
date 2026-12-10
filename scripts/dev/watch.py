#!/usr/bin/env python3
"""Wait for something the lead must see, then print a short summary and exit (Python 3, no dependencies).

  python3 scripts/dev/watch.py [--minutes 60] [--merges 5]

Exits when the supervisor is gone, a task newly stops (failed, needs_lead, needs_owner), `--merges` more tasks
merged, or `--minutes` passed. Reads `.knobler-dev/state.json` only; starts and changes nothing.
"""
import json
import os
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
STATE = os.path.join(ROOT, ".knobler-dev", "state.json")
PID = os.path.join(ROOT, ".knobler-dev", "supervisor.pid")
STOPPED = ("failed", "needs_lead", "needs_owner")


def arg(name, default):
    return float(sys.argv[sys.argv.index(name) + 1]) if name in sys.argv else default


def snapshot():
    try:
        with open(STATE) as f:
            st = json.load(f)
    except (OSError, ValueError):
        return None
    tasks = st.get("tasks", {})
    return {"stopped": {t for t, v in tasks.items() if v.get("status") in STOPPED},
            "merged": sum(1 for v in tasks.values() if v.get("status") == "merged"),
            "active": {t: v.get("status") for t, v in tasks.items() if v.get("status") not in STOPPED + ("merged", "open")},
            "spend": st.get("spend", {})}


def supervisor_alive():
    try:
        with open(PID) as f:
            os.kill(int(f.read().split()[0]), 0)
        return True
    except (OSError, ValueError, IndexError):
        return False


def main():
    minutes, merges = arg("--minutes", 60), arg("--merges", 5)
    base, start, why = snapshot(), time.time(), "time limit"
    while time.time() - start < minutes * 60:
        time.sleep(20)
        cur = snapshot()
        if not cur or not base:
            base = base or cur
            continue
        if not supervisor_alive():
            why = "supervisor is not running"
            break
        if cur["stopped"] - base["stopped"]:
            why = "newly stopped: " + ", ".join(sorted(cur["stopped"] - base["stopped"]))
            break
        if cur["merged"] - base["merged"] >= merges:
            why = "%d more tasks merged" % (cur["merged"] - base["merged"])
            break
    cur = snapshot() or {}
    print("wake: %s after %d min" % (why, (time.time() - start) / 60))
    print("merged=%s stopped=%s active=%s spend=%s" % (cur.get("merged"), sorted(cur.get("stopped", [])), cur.get("active"),
                                                    {k: round(v, 2) for k, v in cur.get("spend", {}).items()}))
    return 0


if __name__ == "__main__":
    sys.exit(main())

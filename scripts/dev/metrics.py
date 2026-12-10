#!/usr/bin/env python3
"""Measured state of the development run: sessions, parallelism, throughput, cost, host, quotas, cache.

  python3 scripts/dev/metrics.py

Reads `.knobler-dev/state.json`, the session logs, the ledger and `git log`. Changes nothing (Python 3, no dependencies).
"""
import glob
import json
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, os.path.join(ROOT, "scripts"))
import devloop  # noqa: E402
import plan  # noqa: E402


def result_event(path):
    last = None
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                if '"modelUsage"' in line:
                    try:
                        last = json.loads(line)
                    except ValueError:
                        pass
    except OSError:
        pass
    return last


def main():
    st, (tasks, _) = devloop.load_state(), plan.load_tasks()
    now = time.time()
    recs = []
    for tid, ts in st["tasks"].items():
        for r in ts.get("attempts", []):
            recs.append((tid, "impl", r))
        if ts.get("review"):
            recs.append((tid, "review", ts["review"]))
    live = [(t, role, r) for t, role, r in recs if (st["tasks"][t]["status"] == "running" and role == "impl" and r is st["tasks"][t]["attempts"][-1])
            or (st["tasks"][t]["status"] == "reviewing" and role == "review")]
    by = {}
    for t, role, r in live:
        by.setdefault((r.get("executor"), r.get("model"), role), []).append(t)
    print("ACTIVE SESSIONS: %d" % len(live))
    for (ex, model, role), ts in sorted(by.items()):
        print("  %-8s %-22s %-6s %d  %s" % (ex, model, role, len(ts), " ".join(sorted(ts))))
    sub = {}
    for t, role, r in live:
        try:
            text = open(r.get("log"), encoding="utf-8", errors="replace").read()
        except (OSError, TypeError):
            continue
        n = len(re.findall(r'"type":\s*"tool_use"[^{}]{0,200}"name":\s*"(?:Agent|Task|task|spawn_agent|subagent)"', text))
        if n:
            sub[t + "/" + str(r.get("executor"))] = n
    print("SUBAGENT CALLS seen in the logs of live sessions: %s" % (sub or "none"))
    edges = sorted([(r["started"], 1) for _, _, r in recs if r.get("started")] + [(r.get("ended") or now, -1) for _, _, r in recs if r.get("started")])
    cur = peak = 0
    for _, d in edges:
        cur += d
        peak = max(peak, cur)
    done = {t for t in tasks if tasks[t]["done"]}

    def blocked(t, seen=None):
        seen = seen if seen is not None else set()
        for d in tasks[t]["deps"]:
            if d == "T39":
                return True
            if d in tasks and d not in seen and d not in done:
                seen.add(d)
                if blocked(d, seen):
                    return True
        return False

    open_t = [t for t in tasks if t not in done]
    status = {t: st["tasks"].get(t, {}).get("status", "open") for t in open_t}
    ready = [t for t in open_t if all(d in done for d in tasks[t]["deps"] if d in tasks) and not tasks[t]["owner"]]
    execs = devloop.registry()["executors"]
    cap = sum(e.get("max_sessions", 3) for n, e in execs.items() if devloop.executor_usable(n))
    lim = devloop.limits()
    print("PARALLELISM: now %d, measured peak %d, limit %d (max_parallel) / %d (sum of usable vendors' max_sessions), "
          "graph width now %d (tasks whose prerequisites are merged)" % (len(live), peak, lim["max_parallel"], cap, len(ready)))
    count = lambda *s: sorted(t for t in open_t if status[t] in s)
    waiting = [t for t in open_t if t not in ready and status[t] == "open" and not blocked(t) and t != "T39"]
    xcode = [t for t in open_t if blocked(t) or t == "T39"]
    print("TASKS: merged %d/%d | running %s | reviewing %s | awaiting review or merge %s | ready, not started %s | "
          "waiting for prerequisites %d | behind T39 (Xcode, iPhone) %d | stopped %s" % (
              len(done), len(tasks), count("running"), count("reviewing"), count("to_review", "passed"),
              [t for t in ready if status[t] in ("open", "quota_wait")], len(waiting), len(xcode),
              {t: status[t] for t in count("failed", "needs_lead", "needs_owner")}))
    log = subprocess.run(["git", "log", "--format=%ct %s", "--grep=^ledger: "], cwd=ROOT, capture_output=True, text=True).stdout.split("\n")
    stamps = sorted(int(l.split()[0]) for l in log if l.strip())
    if stamps:
        hours = max((now - stamps[0]) / 3600.0, 0.01)
        last30 = sum(1 for s in stamps if now - s <= 1800)
        print("THROUGHPUT: %d tasks merged in %.2f h since the first merge = %.1f per hour; last 30 min: %d (= %.0f per hour)" % (
            len(stamps), hours, len(stamps) / hours, last30, last30 * 2))
    spend = dict(st.get("spend", {}))
    usage = {}
    for p in glob.glob(os.path.join(ROOT, ".knobler-dev", "logs", "*", "*.jsonl")):
        ev = result_event(p)
        for model, mu in ((ev or {}).get("modelUsage") or {}).items():
            u = usage.setdefault(model, [0, 0, 0, 0, 0.0])
            for i, k in enumerate(("inputTokens", "cacheCreationInputTokens", "cacheReadInputTokens", "outputTokens")):
                u[i] += mu.get(k) or 0
            u[4] += mu.get("costUSD") or 0
    print("COST (CLI-reported, supervised sessions): %s; per merged task: $%.2f. Lead session cost is shown by its own budget meter." % (
        {k: round(v, 2) for k, v in spend.items()}, sum(spend.values()) / max(len(done), 1)))
    print("CACHE per model (supervised sessions that report usage):")
    for model, (inp, cw, cr, out, usd) in sorted(usage.items()):
        tot = inp + cw + cr
        print("  %-22s prompt %.1fM tokens, read from cache %.0f%%, written %.0f%%, output %.2fM, reported $%.2f" % (
            model, tot / 1e6, 100.0 * cr / tot if tot else 0, 100.0 * cw / tot if tot else 0, out / 1e6, usd))
    load = os.getloadavg()
    mem = subprocess.run(["memory_pressure"], capture_output=True, text=True).stdout.strip().split("\n")[-1]
    print("HOST: %d cores, load %.1f / %.1f / %.1f (launch guard at %.1f), %s, free disk %.0f GB" % (
        os.cpu_count(), load[0], load[1], load[2], os.cpu_count() * lim.get("max_load_per_core", 1.5), mem, devloop.free_gb()))
    cool = {}
    for m, until in st.get("cooldown", {}).items():
        if until > now:
            ex = plan.split_model(m, devloop.registry())[0]
            cool[ex] = max(cool.get(ex, 0), until)
    print("QUOTAS: cooling down %s; metered cap $%.2f, spent $%.2f; usable vendors: %s" % (
        {k: time.strftime("%H:%M", time.localtime(v)) for k, v in cool.items()} or "none", devloop.metered_cap(),
        devloop.metered_spent("claude"), ", ".join(n for n in execs if devloop.executor_usable(n))))
    return 0


if __name__ == "__main__":
    sys.exit(main())

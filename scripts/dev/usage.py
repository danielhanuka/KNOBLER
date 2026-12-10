#!/usr/bin/env python3
"""Token, cache and cost report from Claude Code transcripts and `claude -p` logs (Python 3, no dependencies).

  python3 scripts/dev/usage.py                # latest Claude Code session of this project, main agent + subagents
  python3 scripts/dev/usage.py --all          # every session of this project
  python3 scripts/dev/usage.py --session ID   # one session
  python3 scripts/dev/usage.py --log FILE...  # `claude -p --output-format json|stream-json` logs (supervised sessions)
  options: --timeline (start/end per transcript: shows parallel subagents), --project DIR, --json

Costs are ESTIMATES at list price per MTok (prompt-caching page, read 2026-12-06): cache write x1.25 (5 min) or
x2 (1 hour), cache read x0.1. Subscription sessions are not billed per token. `--log` prints the CLI's own
total_cost_usd instead. Reads only local files; sends nothing anywhere.
"""
import glob
import json
import os
import re
import sys

PRICES = [  # (model id prefix, input $/MTok, output $/MTok)
    ("claude-fable-5-2", 8.0, 40.0), ("claude-mythos-5-2", 8.0, 40.0), ("claude-opus-5-5", 4.0, 20.0),
    ("claude-sonnet-5-5", 2.0, 10.0), ("claude-haiku-5-5", 0.10, 0.50),
]
W5M, W1H, READ = 1.25, 2.0, 0.1
KEYS = ("requests", "input", "output", "write_5m", "write_1h", "read")


def price(model):
    for prefix, i, o in PRICES:
        if model.startswith(prefix):
            return i, o
    return None


def cost(model, r):
    p = price(model)
    if not p:
        return None
    i, o = p
    return (r["input"] * i + r["write_5m"] * i * W5M + r["write_1h"] * i * W1H + r["read"] * i * READ + r["output"] * o) / 1e6


def project_dir(root):
    return os.path.join(os.path.expanduser("~/.claude/projects"), re.sub(r"[^A-Za-z0-9]", "-", os.path.abspath(root)))


def read_transcript(path):
    """Return ({message id: (model, usage)}, first timestamp, last timestamp). Streamed chunks repeat an id: keep the last."""
    seen, t0, t1 = {}, None, None
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            try:
                e = json.loads(line)
            except ValueError:
                continue
            m = e.get("message") if isinstance(e, dict) else None
            if e.get("type") != "assistant" or not isinstance(m, dict) or not isinstance(m.get("usage"), dict):
                continue
            if m.get("model", "").startswith("<"):
                continue
            ts = e.get("timestamp")
            if ts:
                t0, t1 = t0 or ts, ts
            seen[m.get("id") or e.get("uuid")] = (m.get("model", "?"), m["usage"])
    return seen, t0, t1


def add(rows, key, u):
    r = rows.setdefault(key, dict.fromkeys(KEYS, 0))
    split = u.get("cache_creation") or {}
    w1h, w5m = split.get("ephemeral_1h_input_tokens") or 0, split.get("ephemeral_5m_input_tokens") or 0
    if not (w1h or w5m):
        w5m = u.get("cache_creation_input_tokens") or 0  # no split in the log: counted as 5-minute writes
    r["requests"] += 1
    r["input"] += u.get("input_tokens") or 0
    r["output"] += u.get("output_tokens") or 0
    r["write_5m"] += w5m
    r["write_1h"] += w1h
    r["read"] += u.get("cache_read_input_tokens") or 0


def report(rows, as_json):
    out, total = [], 0.0
    for (scope, model), r in sorted(rows.items()):
        prompt = r["input"] + r["write_5m"] + r["write_1h"] + r["read"]
        c = cost(model, r)
        total += c or 0
        out.append(dict(r, scope=scope, model=model, cache_hit_pct=round(100.0 * r["read"] / prompt, 1) if prompt else 0.0,
                        est_usd=None if c is None else round(c, 4)))
    if as_json:
        print(json.dumps({"rows": out, "est_usd_total": round(total, 4)}, indent=1))
        return
    print("%-9s %-26s %4s %9s %8s %9s %9s %10s %6s %8s" % ("scope", "model", "req", "input", "output", "write_5m",
                                                             "write_1h", "cache_read", "hit%", "est_usd"))
    for o in out:
        print("%-9s %-26s %4d %9d %8d %9d %9d %10d %6.1f %8s" % (
            o["scope"], o["model"][:26], o["requests"], o["input"], o["output"], o["write_5m"], o["write_1h"], o["read"],
            o["cache_hit_pct"], "n/a" if o["est_usd"] is None else "%.4f" % o["est_usd"]))
    print("estimated total at list price: $%.4f (estimate; unknown models are n/a and excluded)" % total)


def sessions(pdir, which):
    mains = sorted(glob.glob(os.path.join(pdir, "*.jsonl")), key=os.path.getmtime)
    if which == "all":
        return mains
    if which:
        return [p for p in mains if os.path.basename(p).startswith(which)]
    return mains[-1:]


def transcripts(main):
    yield "main", main
    for root, _, names in os.walk(main[:-len(".jsonl")]):
        for n in sorted(names):
            if n.endswith(".jsonl"):
                yield "subagent", os.path.join(root, n)


def logs(paths):
    for p in paths:
        with open(p, encoding="utf-8", errors="replace") as f:
            text = f.read()
        try:
            events = json.loads(text)
            events = events if isinstance(events, list) else [events]
        except ValueError:
            events = []
            for line in text.splitlines():
                try:
                    events.append(json.loads(line))
                except ValueError:
                    pass
        res = [e for e in events if isinstance(e, dict) and e.get("type") == "result"]
        if not res:
            print("%s: no result event" % p)
            continue
        r = res[-1]
        u = r.get("usage") or {}
        split = u.get("cache_creation") or {}
        print("%s: cost_usd=%s turns=%s input=%s output=%s cache_write=%s (5m=%s 1h=%s) cache_read=%s" % (
            os.path.basename(p), r.get("total_cost_usd"), r.get("num_turns"), u.get("input_tokens"), u.get("output_tokens"),
            u.get("cache_creation_input_tokens"), split.get("ephemeral_5m_input_tokens"),
            split.get("ephemeral_1h_input_tokens"), u.get("cache_read_input_tokens")))
        for model, mu in sorted((r.get("modelUsage") or {}).items()):
            print("    %-28s in=%s out=%s cache_write=%s cache_read=%s cost_usd=%s" % (
                model, mu.get("inputTokens"), mu.get("outputTokens"), mu.get("cacheCreationInputTokens"),
                mu.get("cacheReadInputTokens"), mu.get("costUSD")))


def main(argv):
    args = argv[1:]
    if "-h" in args or "--help" in args:
        print(__doc__)
        return 0
    if "--log" in args:
        logs([a for a in args[args.index("--log") + 1:] if not a.startswith("--")])
        return 0
    root = args[args.index("--project") + 1] if "--project" in args else os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    which = "all" if "--all" in args else (args[args.index("--session") + 1] if "--session" in args else None)
    pdir = project_dir(root)
    mains = sessions(pdir, which)
    if not mains:
        print("no Claude Code transcripts under %s" % pdir)
        return 1
    rows, lines = {}, []
    for main_path in mains:
        for scope, path in transcripts(main_path):
            seen, t0, t1 = read_transcript(path)
            models = sorted({m for m, _ in seen.values()})
            for model, u in seen.values():
                add(rows, (scope, model), u)
            if seen:
                lines.append("%-9s %s -> %s  %-26s %s" % (scope, (t0 or "?")[11:19], (t1 or "?")[11:19], ",".join(models)[:26],
                                                         os.path.basename(path)[:40]))
    print("%d session(s) under %s" % (len(mains), pdir))
    if "--timeline" in args:
        print("\n".join(lines))
    report(rows, "--json" in args)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

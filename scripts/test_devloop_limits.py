#!/usr/bin/env python3
"""Unit checks for the supervisor's limit and repeat-FAIL handling (no sessions, no tokens).

Measured on 1021 session logs (2026-12-12): limit hits classified as crashes got no cooldown and
used up attempts, and repeated identical FAILs cost a fix cycle each. These checks pin the fixes."""
import datetime, json, os, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import devloop as d  # noqa: E402
from zoneinfo import ZoneInfo  # noqa: E402

fails = []
def check(name, ok):
    print(("ok   " if ok else "FAIL ") + name)
    if not ok:
        fails.append(name)

jer = datetime.datetime(2026, 12, 12, 3, 30, tzinfo=ZoneInfo("Asia/Jerusalem")).timestamp()
r = d.reset_after("You've hit your 5-hour limit · resets 5am (Asia/Jerusalem)", jer)
check("claude reset same day", r is not None and 90 * 60 <= r <= 92 * 60)
r = d.reset_after("limit · resets 3am (Asia/Jerusalem)", jer)
check("claude reset rolls to next day", r is not None and 23 * 3600 < r < 24 * 3600 + 120)
local = datetime.datetime(2026, 12, 10, 11, 0).timestamp()
r = d.reset_after("You've hit your usage limit. Try again at Dec 10th, 2026 12:26 PM.", local)
check("codex try-again time", r is not None and 86 * 60 <= r <= 88 * 60)
check("no reset text", d.reset_after("compiler error", jer) is None)

with tempfile.TemporaryDirectory() as tmp:
    log = os.path.join(tmp, "s.jsonl")
    with open(log, "w") as f:
        f.write(json.dumps({"type": "result", "is_error": True,
                            "result": "You've hit your 5-hour limit · resets 5am (Asia/Jerusalem)"}) + "\n")
    err, retry, _ = d.parse_log(log)
    check("claude limit result is quota", err == "provider.quota" and retry and retry > 0)
    with open(log, "w") as f:
        f.write(json.dumps({"type": "result", "is_error": True, "result": "Bash tool failed"}) + "\n")
    check("other claude error is not quota", d.parse_log(log)[0] is None)

check("quota and unusable attempts do not count",
      len(d.counted([{"result": r} for r in ("quota", "unusable", "crashed", "finished")])) == 2)

print("limits test %s" % ("FAILED: " + ", ".join(fails) if fails else "PASSED"))
sys.exit(1 if fails else 0)

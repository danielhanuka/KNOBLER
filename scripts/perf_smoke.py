#!/usr/bin/env python3
"""Perf smoke: times plan.py validate against a generous budget and records the number.
Real device/latency targets live in docs/PERFORMANCE_TARGETS.md and belong to later tasks."""
import pathlib, subprocess, sys, time

ROOT = pathlib.Path(__file__).resolve().parent.parent
BUDGET_S = 30.0
t = time.monotonic()
r = subprocess.run([sys.executable, str(ROOT / "scripts/plan.py"), "validate"], cwd=ROOT, capture_output=True)
dt = time.monotonic() - t
print(f"perf smoke: plan.py validate {dt:.2f}s (budget {BUDGET_S:.0f}s)")
sys.exit(0 if r.returncode == 0 and dt <= BUDGET_S else 1)

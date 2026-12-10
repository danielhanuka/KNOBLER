#!/usr/bin/env python3
"""Contract drift (A1). Schemas under contracts/ must parse as JSON. If contracts/generate.sh exists
(added by T06) it is run and `git diff --exit-code` must show that regeneration changed nothing."""
import json, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
bad = 0
for f in sorted((ROOT / "contracts").rglob("*.json")):
    try:
        json.loads(f.read_text())
    except ValueError as e:
        print(f"contract drift: {f.relative_to(ROOT)} is not valid JSON: {e}"); bad = 1
gen = ROOT / "contracts/generate.sh"
if gen.exists():
    if subprocess.run(["bash", str(gen)], cwd=ROOT).returncode:
        bad = 1
    elif subprocess.run(["git", "diff", "--exit-code", "--stat", "--", "contracts", "crates/knobler-proto", "apps/KnoblerKit", "web/surface"], cwd=ROOT).returncode:
        print("contract drift: generated types differ from the checked-in ones"); bad = 1
else:
    print("contract drift: no generator yet (T06); schema JSON validity only")
print("contract drift:", "FAIL" if bad else "ok")
sys.exit(bad)

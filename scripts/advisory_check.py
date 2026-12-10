#!/usr/bin/env python3
"""Advisory check: runs `cargo audit` and `npm audit` when present and the lockfile exists.
Tools or lockfiles that are absent are reported as SKIPPED, never as passed. Fails only on findings.
Offline by default: set KNOBLER_ADVISORY_ONLINE=1 to let npm audit reach the registry."""
import os, pathlib, shutil, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
rc = 0
lock = ROOT / "Cargo.lock"
if shutil.which("cargo-audit") and lock.exists():
    r = subprocess.run(["cargo", "audit", "--file", str(lock)], cwd=ROOT)
    rc |= r.returncode != 0
else:
    print("advisory: cargo-audit SKIPPED (not installed or no Cargo.lock)")
npm_lock = ROOT / "web/package-lock.json"
if os.environ.get("KNOBLER_ADVISORY_ONLINE") and npm_lock.exists():
    rc |= subprocess.run(["npm", "audit", "--omit=dev"], cwd=ROOT / "web").returncode != 0
else:
    print("advisory: npm audit SKIPPED (offline or no package-lock.json)")
sys.exit(rc)

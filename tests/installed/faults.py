#!/usr/bin/env python3
"""Seeded faults for the installed-build gate (T116).

Copies the tracked sources to a scratch directory, builds a clean `kn`/`knoblerd`, then for each
fault applies one source mutation that reproduces a host defect found on phase2-rc2/rc3, builds,
and runs gate.py against that build. Every fault must make the gate exit 1 naming the expected stage.

  execution       approved plans record events but nothing runs (T114 defect)   -> sim:approve
  adapter-lookup  adapter binaries in /opt/homebrew/bin are not found under
                  launchd's PATH                                                -> adapter-lookup
  lan-flag        `--lan ADDR:PORT` is accepted and then ignored                -> lan

`execution` needs host confinement; where the gate itself is BLOCKED (exit 2) it is reported
`unverified` and, unless --allow-blocked is given, the run fails.

Usage: faults.py [--fault NAME]... [--work DIR] [--keep] [--allow-blocked]
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
GATE = os.path.join(HERE, "gate.py")

FAULTS = {
    "execution": (
        "crates/knoblerd/src/main.rs",
        "daemon_runtime = daemon_runtime.with_step_state(root.join(\"exec\"));",
        "let _ = root.join(\"exec\");",
        "sim:approve",
    ),
    "adapter-lookup": (
        "crates/knoblerd/src/providers.rs",
        'pub const FALLBACK_BIN_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];',
        'pub const FALLBACK_BIN_DIRS: [&str; 2] = ["/nonexistent/bin", "/nonexistent/local"];',
        "adapter-lookup",
    ),
    "lan-flag": (
        "crates/knoblerd/src/main.rs",
        '"--lan" => options.lan.push(args.next()?.parse().ok()?),',
        '"--lan" => {\n                args.next()?;\n            }',
        "lan",
    ),
}
TREE = ["Cargo.toml", "Cargo.lock", "crates", "adapters", "contracts", "tools", "fixtures", "harness"]


def run(argv, **kw):
    return subprocess.run(argv, text=True, capture_output=True, **kw)


def build(src, target, out):
    done = run(["cargo", "build", "--offline", "--locked", "-p", "knoblerd", "-p", "kn",
                "--manifest-path", os.path.join(src, "Cargo.toml"), "--target-dir", target])
    if done.returncode != 0:
        sys.exit(f"build failed:\n{done.stderr[-2000:]}")
    os.makedirs(out, exist_ok=True)
    for name in ("kn", "knoblerd"):
        shutil.copy2(os.path.join(target, "debug", name), os.path.join(out, name))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("--fault", action="append", choices=sorted(FAULTS))
    parser.add_argument("--work", help="scratch directory (kept; reuse it to avoid rebuilding dependencies)")
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--allow-blocked", action="store_true")
    parser.add_argument("--clean-bin-dir", help="skip building the clean baseline, use this one")
    args = parser.parse_args()
    work = os.path.abspath(args.work) if args.work else tempfile.mkdtemp(prefix="kf-", dir="/tmp")
    src, target = os.path.join(work, "src"), os.path.join(work, "target")
    tracked = run(["git", "ls-files", "-z", "--", *TREE], cwd=ROOT).stdout.split("\0")
    for path in filter(None, tracked):
        if os.path.exists(os.path.join(ROOT, path)):
            os.makedirs(os.path.dirname(os.path.join(src, path)), exist_ok=True)
            shutil.copy2(os.path.join(ROOT, path), os.path.join(src, path))
    failed = []
    results = []
    try:
        clean = args.clean_bin_dir
        if not clean:
            clean = os.path.join(work, "bins", "clean")
            build(src, target, clean)
        for name in args.fault or sorted(FAULTS):
            rel, old, new, stage = FAULTS[name]
            path = os.path.join(src, rel)
            original = open(path).read()
            if original.count(old) != 1:
                sys.exit(f"{name}: expected exactly one occurrence of the seeded line in {rel}; the source moved")
            open(path, "w").write(original.replace(old, new))
            try:
                out = os.path.join(work, "bins", name)
                build(src, target, out)
            finally:
                open(path, "w").write(original)
            done = run([sys.executable, "-B", GATE, "--bin-dir", out, "--ollama", "skip"])
            tail = (done.stderr.strip().splitlines() or [""])
            line = next((l for l in tail if l.startswith("GATE ")), tail[-1])
            if done.returncode == 1 and f"stage={stage}:" in line:
                verdict = "detected"
            elif done.returncode == 2:
                verdict = "unverified (gate BLOCKED: no host confinement)"
                if not args.allow_blocked:
                    failed.append(name)
            else:
                verdict = "MISSED"
                failed.append(name)
            results.append((name, stage, done.returncode, verdict))
            print(f"fault {name:15} expect stage={stage:16} rc={done.returncode} {verdict}\n    {line}")
    finally:
        if args.keep or args.work:
            print(f"scratch kept: {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())

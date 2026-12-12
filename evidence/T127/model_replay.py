"""Replay the three T23 goals using the installed gate's CLI and private data root."""
import argparse
import importlib.util
import json
from pathlib import Path
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("installed_gate", ROOT / "tests/installed/gate.py")
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)

GOALS = (
    "שנה את הברכה ב-greeting.py מ-Hello ל-Shalom והוסף ב-test_greeting.py בדיקה לטקסט החדש",
    "בקובץ greeting.py החלף את המילה Hello במילה Shalom, ובקובץ test_greeting.py עדכן את הבדיקה כך שתצפה ל-Shalom, Dana!",
    'שנה את הברכה של הפרויקט מ-"Hello" ל-"Shalom" והוסף בדיקה לטקסט החדש',
)
FILES = {
    "greeting.py": 'def greeting(name):\n    return f"Hello, {name}!"\n',
    "test_greeting.py": (
        "import unittest\n\nfrom greeting import greeting\n\n\n"
        "class GreetingTest(unittest.TestCase):\n"
        '    def test_greeting(self):\n        self.assertEqual(greeting("Dana"), "Hello, Dana!")\n'
    ),
    "README.md": "# Greeting\n\nRun the tests with `python3 -m unittest discover`.\n",
}


def check_tree(run, repo, tip):
    run.git(repo, "show", f"{tip}:greeting.py")
    with tempfile.TemporaryDirectory(dir=run.tmp) as checkout:
        run.git(repo, "worktree", "add", "--detach", checkout, tip)
        try:
            greeting = run.run(
                ["/usr/bin/python3", "-B", "-c", "from greeting import greeting; print(greeting('Dana'))"],
                cwd=checkout,
            )
            if greeting.returncode or greeting.stdout.strip() != "Shalom, Dana!":
                run.fail(f"landed greeting failed: {greeting.stdout!r} {greeting.stderr!r}")
            tests = run.run(["/usr/bin/python3", "-B", "-m", "unittest", "discover", "-v"], cwd=checkout)
            print(f"tip {tip}\n{tests.stdout}{tests.stderr}".rstrip(), flush=True)
            if tests.returncode or "Ran 0 tests" in tests.stderr:
                run.fail(f"landed unittest failed: {tests.stdout!r} {tests.stderr!r}")
            changed = run.git(repo, "diff", "--name-only", "main", tip).splitlines()
            if not any(Path(path).name.startswith("test") and path.endswith(".py") for path in changed):
                run.fail(f"no changed Python test in {changed}")
        finally:
            run.git(repo, "worktree", "remove", "--force", checkout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin-dir", required=True, type=lambda x: str(Path(x).resolve()))
    parser.add_argument("--model", default="qwen2.5-coder:7b")
    parser.add_argument("--repeat", default=5, type=int)
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--plans-only", action="store_true")
    args = parser.parse_args()
    args.report = None
    args.no_preflight = False
    run = gate.Gate(args)
    counts = [0] * len(GOALS)
    try:
        run.install()
        run.start_daemon(run.service_arguments())
        run.check_adapters()
        if not args.plans_only:
            run.confinement()
        if args.model not in run.serving:
            run.fail(f"{args.model} missing from Ollama tags: {run.serving}")
        run.kn("adapter", "select", "--adapter", "ollama", "--model", args.model)
        print(f"selected model {args.model}", flush=True)
        if args.plans_only:
            print(run.kn("adapter", "list").stdout.strip(), flush=True)
            for index, goal in enumerate(GOALS, 1):
                label = f"goal-{index}"
                repo = run.make_project(label, FILES)
                run.kcp("project", "create", "--project", label, "--repo", repo, "--name", label)
                run.kcp("conversation", "message", "--project", label, "--text", goal)
                print(run.last_stdout.split("\n\n", 1)[1].strip(), flush=True)
            return 0
        for trial in range(1, args.repeat + 1):
            for index, goal in enumerate(GOALS, 1):
                label = f"goal-{index}-trial-{trial}"
                started = time.monotonic()
                repo = run.make_project(label, FILES)
                try:
                    run.scenario(label, label, repo, goal, args.model, lambda *parts: check_tree(run, *parts))
                except gate.Fail as error:
                    print(f"OUTCOME {label} FAIL {time.monotonic() - started:.1f}s {error.stage}: {error.message}", flush=True)
                    events = run.kn("events", "--project", label, ok=False).stdout
                    for line in events.splitlines():
                        if '"step.failed"' in line:
                            print(line, flush=True)
                    for entry in sorted((Path(run.data) / "exec").glob(f"{label}-*/evidence/*-rejected-*.txt")):
                        if entry.is_file() and entry.stat().st_size <= 65_536:
                            print(f"STEP EVIDENCE {entry.name}: {entry.read_text()}", flush=True)
                else:
                    counts[index - 1] += 1
                    print(f"OUTCOME {label} PASS {time.monotonic() - started:.1f}s", flush=True)
        run.network()
        run.end()
        print(json.dumps({"model": args.model, "passes": counts, "trials_per_goal": args.repeat}), flush=True)
        return 0 if all(count * 5 >= args.repeat * 4 for count in counts) else 1
    except gate.Fail as error:
        print(f"BLOCKED {error.stage}: {error.message}", flush=True)
        return error.code
    finally:
        run.finish(None, None, None)


if __name__ == "__main__":
    raise SystemExit(main())

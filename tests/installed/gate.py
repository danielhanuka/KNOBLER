#!/usr/bin/env python3
"""Installed-build gate (T116).

Takes the built `kn` and `knoblerd`, installs them into a temporary prefix and data root, starts
the daemon the way launchd starts the LaunchAgent (arguments from `kn service plist`, environment
`PATH=/usr/bin:/bin:/usr/sbin:/sbin`, a private HOME, no user shell, no KNOBLER_* variable) and
drives the owner scenario through `kn` only, on a temporary Git project:

  goal -> plan -> approve -> run -> commit on the integration branch -> receipt
       -> STOP -> resume -> `kn doctor` clean

first with the sim executor and then, when `ollama` is serving, with a local model.

Stages run in order; the first failure ends the gate and names the stage:
  GATE FAILED stage=<name>: <reason>        exit 1
  GATE BLOCKED stage=<name>: <reason>       exit 2  (this host cannot apply OS confinement, so no
                                                     real step can run; nothing was proven)
  GATE PASSED                               exit 0

Usage: gate.py --bin-dir DIR [--ollama auto|require|skip] [--model NAME] [--report FILE] [--keep]
"""

import argparse
import json
import os
import re
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request

LAUNCHD_PATH = "/usr/bin:/bin:/usr/sbin:/sbin"
FALLBACK_DIRS = ["/opt/homebrew/bin", "/usr/local/bin"]  # crates/knoblerd/src/providers.rs
ADAPTER_BINARIES = ["ollama", "codex"]  # adapters/*.json
SIM_GOAL = "להוסיף בדיקות ולעדכן את התיעוד"
OLLAMA_GOAL = (
    'Change the greeting returned by src/greet.js from "Hello" to "Shalom". '
    "Keep the exported function name."
)
BIDI = re.compile("[⁦-⁩]")


def trees_equal(integration_tree, main_tree):
    """Content comparison by tree id: an edited existing file counts as a change."""
    return integration_tree == main_tree


def selftest():
    import tempfile
    with tempfile.TemporaryDirectory() as d:
        def g(*w):
            return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@e", *w],
                                  cwd=d, capture_output=True, text=True, check=True).stdout.strip()
        g("init", "-q", "-b", "main")
        open(os.path.join(d, "a.js"), "w").write("Hello\n")
        g("add", "."); g("commit", "-qm", "base")
        g("checkout", "-qb", "integ")
        tree = lambda r: g("rev-parse", f"{r}^{{tree}}")
        assert trees_equal(tree("integ"), tree("main")), "identical branches must be equal"
        open(os.path.join(d, "a.js"), "w").write("Shalom\n")  # edit existing file, add none
        g("commit", "-qam", "edit")
        assert not trees_equal(tree("integ"), tree("main")), "edited existing file must count as a change"
    print("selftest ok: edit-only change detected, identical trees equal")
    return 0


class Fail(Exception):
    def __init__(self, stage, message, code=1):
        super().__init__(message)
        self.stage, self.message, self.code = stage, message, code


class Gate:
    def __init__(self, args):
        self.args = args
        self.stage = "setup"
        self.log = []  # every command, trimmed output, for the report
        self.stages = []  # (name, seconds, note)
        self.daemon = None
        self.notes = []
        self.t0 = time.time()
        # Short names: a Unix socket path is limited to about 100 bytes.
        base = tempfile.mkdtemp(prefix="kg-")
        if len(base) > 60:
            base = tempfile.mkdtemp(prefix="kg-", dir="/tmp")
        self.base = os.path.realpath(base)
        self.prefix = os.path.join(self.base, "prefix")
        self.data = os.path.join(self.base, "d")
        self.home = os.path.join(self.base, "h")
        self.tmp = os.path.join(self.base, "t")
        for path in (self.prefix, self.home, self.tmp):
            os.makedirs(path)
        self.env = {
            "HOME": self.home,
            "USER": "knobler",
            "PATH": LAUNCHD_PATH,
            "TMPDIR": self.tmp,
        }
        self.kn_bin = os.path.join(self.prefix, "bin", "kn")
        self.daemon_bin = os.path.join(self.prefix, "bin", "knoblerd")

    # ---- plumbing -------------------------------------------------------------------------

    def begin(self, name):
        if self.stage != "setup":
            self.end()
        self.stage, self._t = name, time.time()
        self._note = ""
        print(f"stage {name} ...", flush=True)

    def end(self):
        self.stages.append((self.stage, round(time.time() - self._t, 2), self._note))
        print(f"stage {self.stage} ok{(' (' + self._note + ')') if self._note else ''}", flush=True)

    def note(self, text):
        self._note = text

    def fail(self, message, code=1):
        raise Fail(self.stage, message, code)

    def run(self, argv, timeout=120, cwd=None, env=None):
        started = time.time()
        try:
            done = subprocess.run(
                argv,
                cwd=cwd,
                env=self.env if env is None else env,
                capture_output=True,
                text=True,
                timeout=timeout,
                stdin=subprocess.DEVNULL,
            )
        except subprocess.TimeoutExpired:
            self.log.append({"argv": argv, "timeout": timeout})
            self.fail(f"timed out after {timeout}s: {' '.join(argv)}")
        self.log.append(
            {
                "argv": [os.path.basename(argv[0])] + argv[1:],
                "rc": done.returncode,
                "seconds": round(time.time() - started, 2),
                "stdout": done.stdout[-1500:],
                "stderr": done.stderr[-800:],
            }
        )
        return done

    def kn(self, *words, timeout=120, ok=True):
        done = self.run([self.kn_bin, "--root", self.data, *words], timeout=timeout)
        done.stdout, done.stderr = BIDI.sub("", done.stdout), BIDI.sub("", done.stderr)
        if ok and done.returncode != 0:
            self.fail(f"`kn {' '.join(words)}` exited {done.returncode}: {done.stderr.strip() or done.stdout.strip()}")
        return done

    def kcp(self, *words, timeout=120):
        """A `kn` KCP command that must succeed; returns the result object it printed."""
        done = self.kn(*words, timeout=timeout)
        self.last_stdout = done.stdout
        first = done.stdout.strip().splitlines()[0] if done.stdout.strip() else ""
        try:
            return json.loads(first)
        except ValueError:
            self.fail(f"`kn {' '.join(words)}` did not print a JSON result: {done.stdout[:300]!r}")

    def git(self, repo, *words, check=True):
        done = self.run(
            ["git", "-c", "user.name=gate", "-c", "user.email=gate@example.com", *words],
            cwd=repo,
        )
        if check and done.returncode != 0:
            self.fail(f"git {' '.join(words)} failed in {repo}: {done.stderr.strip()}")
        return done.stdout.strip()

    @staticmethod
    def free_port():
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            return sock.getsockname()[1]

    # ---- stages ---------------------------------------------------------------------------

    def install(self):
        self.begin("install")
        bin_dir = os.path.join(self.prefix, "bin")
        os.makedirs(bin_dir)
        for name in ("kn", "knoblerd"):
            source = os.path.join(self.args.bin_dir, name)
            if not os.access(source, os.X_OK):
                self.fail(f"built binary missing or not executable: {source}")
            shutil.copy2(source, os.path.join(bin_dir, name))
        version = self.run([self.kn_bin, "help"])
        if version.returncode != 0:
            self.fail(f"the installed kn does not run: rc={version.returncode} {version.stderr.strip()}")
        self.note(f"prefix {self.prefix}")

    def lan_address(self):
        """A private address of this Mac if one is up (the real phone case), else an approved
        address no interface carries (the daemon must keep it configured, not exit)."""
        text = subprocess.run(["/sbin/ifconfig"], capture_output=True, text=True).stdout
        for match in re.finditer(r"\binet (\d+\.\d+\.\d+\.\d+)\b", text):
            ip = match.group(1)
            a, b = (int(part) for part in ip.split(".")[:2])
            if a == 10 or (a == 172 and 16 <= b <= 31) or (a == 192 and b == 168) or (a == 169 and b == 254):
                return ip, True
        return "10.255.255.254", False

    def service_arguments(self):
        """The daemon's argv exactly as the LaunchAgent plist written by `kn service plist`."""
        self.begin("plist")
        self.port = self.free_port()
        self.lan_ip, self.lan_real = self.lan_address()
        self.lan_port = self.free_port()
        self.lan = f"{self.lan_ip}:{self.lan_port}"
        done = self.kn(
            "service", "plist", "--port", str(self.port), "--lan", self.lan, timeout=60
        )
        block = re.search(r"<key>ProgramArguments</key>\s*<array>(.*?)</array>", done.stdout, re.S)
        if not block:
            self.fail(f"no ProgramArguments in the plist: {done.stdout[:300]!r}")
        argv = re.findall(r"<string>(.*?)</string>", block.group(1))
        if argv[:1] != [self.daemon_bin]:
            self.fail(f"the plist starts {argv[:1]}, not the installed daemon {self.daemon_bin}")
        if "--lan" not in argv or argv[argv.index("--lan") + 1] != self.lan:
            self.fail(f"`kn service plist --lan {self.lan}` did not put the flag in the daemon arguments: {argv}")
        self.note(" ".join(argv[1:]))
        return argv

    def start_daemon(self, argv):
        self.begin("daemon-start")
        err = open(os.path.join(self.base, "daemon.err"), "w")
        self.daemon = subprocess.Popen(
            argv, env=self.env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=err
        )
        ready = ""
        deadline = time.time() + 30
        while time.time() < deadline and not ready:
            if select.select([self.daemon.stdout], [], [], 0.2)[0]:
                ready = self.daemon.stdout.readline().decode()
            if self.daemon.poll() is not None and not ready:
                break
        if not ready:
            tail = open(os.path.join(self.base, "daemon.err")).read()[-500:]
            self.fail(f"the daemon did not report ready (exit {self.daemon.poll()}): {tail.strip()}")
        try:
            self.ready = json.loads(ready)
        except ValueError:
            self.fail(f"unreadable ready line: {ready!r}")
        self.note(f"pid {self.ready.get('pid')}")

    def check_lan(self):
        """The LAN flag reaches the daemon and the phone listener is where it should be."""
        self.begin("lan")
        doctor = self.kn("doctor", ok=False).stdout
        line = next((l for l in doctor.splitlines() if "האזנה לטלפון" in l), "")
        if self.lan not in line:
            self.fail(
                f"`--lan {self.lan}` is not reflected by the daemon (phone-listener line: {line!r}); "
                "the flag was dropped between `kn service plist` and the running daemon"
            )
        if self.lan_real:
            if self.lan not in self.ready.get("lan", []):
                self.fail(f"{self.lan} is a live local-network address but the daemon did not bind it: {self.ready}")
            try:
                socket.create_connection((self.lan_ip, self.lan_port), timeout=3).close()
            except OSError as error:
                self.fail(f"nothing accepts connections on {self.lan}: {error}")
            self.note(f"listening on {self.lan}")
        else:
            if "מוגדרת" not in line:
                self.fail(f"an approved address no interface carries must stay configured, got: {line!r}")
            self.note(f"{self.lan} configured, no interface carries it on this host")

    def check_adapters(self):
        """The daemon, under launchd's PATH, finds adapter binaries installed in the usual
        Homebrew places, and offers a serving local runtime."""
        self.begin("adapter-lookup")
        doctor = self.kn("doctor", ok=False).stdout
        checked = []
        for name in ADAPTER_BINARIES:
            installed = next(
                (f"{d}/{name}" for d in FALLBACK_DIRS if os.access(f"{d}/{name}", os.X_OK)), None
            )
            if not installed:
                continue
            line = next(
                (l for l in doctor.splitlines() if l.startswith(("✓ מתאם", "! מתאם", "✗ מתאם")) and f" {name} " in l),
                "",
            )
            if f"נתיב: {installed}" not in line:
                self.fail(
                    f"{installed} exists but the daemon, run with PATH={LAUNCHD_PATH}, did not resolve it "
                    f"(doctor line: {line or 'none'!r})"
                )
            checked.append(name)
        self.serving = self.ollama_models()
        if self.serving and "ollama" in checked:
            listed = self.kn("adapter", "list").stdout
            if "✓ ollama" not in listed:
                self.fail(f"ollama is serving but `kn adapter list` does not offer it: {listed.strip()!r}")
        self.note(f"resolved: {', '.join(checked) or 'none installed on this host (unverified)'}")
        if not checked:
            self.notes.append("adapter-lookup: no adapter binary in the Homebrew directories; lookup unverified")

    @staticmethod
    def ollama_models():
        try:
            opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
            with opener.open("http://127.0.0.1:11434/api/tags", timeout=3) as response:
                return [m["name"] for m in json.load(response).get("models", [])]
        except (OSError, ValueError, KeyError):
            return []

    def confinement(self):
        self.begin("confinement")
        if self.args.no_preflight:
            self.note("preflight skipped (diagnostic only; real steps will fail here)")
            return
        probe = subprocess.run(
            ["/usr/bin/sandbox-exec", "-p", "(version 1)(allow default)", "/usr/bin/true"],
            capture_output=True,
            text=True,
        )
        if probe.returncode != 0:
            self.fail(
                "this session cannot apply OS confinement, so the daemon refuses to run real steps "
                f"({probe.stderr.strip()}); run the gate in a plain shell outside any sandbox",
                code=2,
            )

    # ---- the owner scenario ---------------------------------------------------------------

    def make_project(self, name, files):
        repo = os.path.join(self.base, name)
        os.makedirs(repo)
        self.git(repo, "init", "-q", "-b", "main")
        for path, text in files.items():
            os.makedirs(os.path.dirname(os.path.join(repo, path)), exist_ok=True)
            with open(os.path.join(repo, path), "w") as handle:
                handle.write(text)
        self.git(repo, "add", "-A")
        self.git(repo, "commit", "-q", "-m", "seed")
        return repo

    def scenario(self, label, project, repo, goal, executor_word, extra_check=None):
        self.begin(f"{label}:project")
        self.kcp("project", "create", "--project", project, "--repo", repo, "--name", project)

        self.begin(f"{label}:goal")
        proposed = self.kcp("conversation", "message", "--project", project, "--text", goal, timeout=600)
        shown_plan = self.last_stdout
        if proposed.get("state") != "proposed" or not proposed.get("digest"):
            self.fail(f"the goal did not produce a proposed plan: {proposed}")

        self.begin(f"{label}:plan")
        shown = shown_plan  # the Hebrew plan `kn` printed after the JSON result
        if executor_word not in shown:
            self.fail(f"the plan shown to the owner does not name the executor {executor_word!r}: {shown[-400:]!r}")

        self.begin(f"{label}:approve")
        result = self.kcp(
            "plan", "approve", "--project", project, "--plan", proposed["plan_id"],
            "--rev", str(proposed["rev"]), "--digest", proposed["digest"], timeout=900,
        )
        for _ in range(8):  # the owner answers each Ask the model's step raises
            ask = result.get("approval_id")
            if not ask:
                break
            result = self.kcp(
                "approval", "answer", "--project", project, "--payload",
                json.dumps({"approval_id": ask, "decision": "approve"}), timeout=900,
            )
        if result.get("state") not in ("approved", "answered", None) and "steps_done" not in result:
            self.fail(f"unexpected approval result: {result}")
        if not result.get("steps_done"):
            self.fail(
                f"approval recorded but nothing ran (steps_done={result.get('steps_done')!r}, "
                f"steps_failed={result.get('steps_failed')!r}): {result}"
            )
        if result.get("steps_failed"):
            self.fail(f"a step failed: {result}")
        steps_done = int(result["steps_done"])

        self.begin(f"{label}:run")
        started = self.kcp("run", "start", "--project", project)
        if started.get("state") != "running":
            self.fail(f"run.start did not report running: {started}")

        self.begin(f"{label}:commit")
        integration = self.git(repo, "rev-parse", "refs/heads/knobler/integration", check=False)
        main = self.git(repo, "rev-parse", "refs/heads/main")
        if not integration or integration == main:
            self.fail("no commit on knobler/integration beyond main: the work did not land")
        if trees_equal(self.git(repo, "rev-parse", f"{integration}^{{tree}}"),
                       self.git(repo, "rev-parse", f"{main}^{{tree}}")):
            self.fail("the integration branch has the same content as main: no change landed")
        if self.git(repo, "status", "--porcelain"):
            self.fail("the project's own checkout is dirty after the run")
        if extra_check:
            extra_check(repo, integration)

        self.begin(f"{label}:receipt")
        exec_dirs = [
            d for d in os.listdir(os.path.join(self.data, "exec")) if d.startswith(f"{project}-")
        ] if os.path.isdir(os.path.join(self.data, "exec")) else []
        if not exec_dirs:
            self.fail(f"no per-project state under {self.data}/exec for {project}")
        steps_dir = os.path.join(self.data, "exec", exec_dirs[0], "steps")
        landed = [
            open(os.path.join(steps_dir, f)).read().strip()
            for f in sorted(os.listdir(steps_dir)) if f.endswith(".landed")
        ] if os.path.isdir(steps_dir) else []
        if len(landed) != steps_done or integration not in landed:
            self.fail(f"landed receipts {landed} do not match {steps_done} steps and tip {integration}")
        events = self.kn("events", "--project", project).stdout
        kinds = [json.loads(l).get("kind") for l in events.splitlines() if l.startswith("{")]
        for kind in ("plan.approved", "step.started", "step.completed"):
            if kind not in kinds:
                self.fail(f"event {kind} missing from the project's log: {sorted(set(map(str, kinds)))}")
        if "step.failed" in kinds:
            self.fail("the log holds a step.failed event")
        if integration not in events:
            self.fail("no event carries the landed commit")
        self.note(f"commit {integration[:10]}, {len(landed)} receipt(s)")

        self.begin(f"{label}:stop")
        stopped = self.kcp("run", "stop", "--project", project, "--rev", str(started["rev"]))
        if project not in (stopped.get("stopped_projects") or []):
            self.fail(f"STOP did not stop the project: {stopped}")
        refused = self.kn(
            "run", "start", "--project", project, "--payload", json.dumps({"run_id": "run-2"}), ok=False
        )
        if refused.returncode == 0 or "policy_denied" not in refused.stderr:
            self.fail(f"a new run started while the project was stopped: rc={refused.returncode} {refused.stdout!r}")

        self.begin(f"{label}:resume")
        resumed = self.kcp("run", "resume", "--project", project, "--rev", str(stopped["rev"]))
        if resumed.get("state") != "running":
            self.fail(f"resume did not report running: {resumed}")
        again = self.kcp("run", "start", "--project", project, "--payload", json.dumps({"run_id": "run-2"}))
        if again.get("state") != "running":
            self.fail(f"work could not start after resume: {again}")

        self.begin(f"{label}:doctor")
        doctor = self.kn("doctor", ok=False)
        if doctor.returncode != 0 or "כל הבדיקות עברו" not in doctor.stdout:
            self.fail(f"`kn doctor` is not clean (rc={doctor.returncode}):\n{doctor.stdout}")

    def sim(self):
        repo = self.make_project("sim-app", {"README.md": "sim app\n", "src/lib.txt": "one\n"})
        self.scenario("sim", "sim-app", repo, SIM_GOAL, "sim")

    def ollama(self):
        if self.args.ollama == "skip":
            self.notes.append("ollama: skipped by flag")
            return
        models = self.serving
        if not models:
            if self.args.ollama == "require":
                self.begin("ollama:serving")
                self.fail("--ollama require, but nothing answers on 127.0.0.1:11434")
            self.notes.append("ollama: not serving on this host; the local-model run did not happen")
            return
        model = self.args.model or os.environ.get("KNOBLER_LIVE_MODEL") or models[0]
        if model not in models:
            self.begin("ollama:model")
            self.fail(f"model {model!r} is not installed; installed: {models}")
        self.begin("ollama:select")
        self.kn("adapter", "select", "--adapter", "ollama", "--model", model)
        repo = self.make_project(
            "ollama-app",
            {
                "README.md": "greeter\n",
                "src/greet.js": 'function greeting() { return "Hello"; }\nmodule.exports = { greeting };\n',
            },
        )

        def shalom(repo_dir, tip):
            body = self.git(repo_dir, "show", f"{tip}:src/greet.js")
            if "Shalom" not in body:
                self.fail(f"the model's change is not on the integration branch: {body!r}")

        self.scenario("ollama", "ollama-app", repo, OLLAMA_GOAL, "ollama", shalom)
        self.notes.append(f"ollama: ran model {model}")

    def network(self):
        """CORE-07 sample: the daemon holds no outbound connection and listens only where
        configured (loopback plus the approved LAN address)."""
        self.begin("network")
        done = subprocess.run(
            ["/usr/sbin/lsof", "-nP", "-a", "-p", str(self.daemon.pid), "-i"],
            capture_output=True, text=True,
        )
        if done.returncode not in (0, 1) or "COMMAND" not in done.stdout:
            self.note("lsof unavailable here: unverified")
            self.notes.append("network: lsof could not list the daemon's sockets; unverified")
            return
        allowed = {f"127.0.0.1:{self.port}", f"127.0.0.1:{self.lan_port}", self.lan}
        for row in done.stdout.splitlines()[1:]:
            name = row.split()[-2] if row.endswith(")") else row.split()[-1]
            if "(LISTEN)" in row:
                if name not in allowed:
                    self.fail(f"the daemon listens on {name}; allowed: {sorted(allowed)}")
            elif "->" in name:
                remote = name.split("->")[1].rsplit(":", 1)[0]
                if remote not in ("127.0.0.1", "[::1]", "localhost"):
                    self.fail(f"outbound connection to {remote}: {row.strip()}")
        self.note("listeners and connections are loopback or the configured LAN address only")

    # ---- driver ---------------------------------------------------------------------------

    def execute(self):
        self.install()
        argv = self.service_arguments()
        self.start_daemon(argv)
        self.check_lan()
        self.check_adapters()
        self.confinement()
        self.sim()
        self.ollama()
        self.network()
        self.end()

    def finish(self, outcome, stage, message):
        if self.daemon and self.daemon.poll() is None:
            self.daemon.terminate()
            try:
                self.daemon.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.daemon.kill()
        if self.args.report:
            with open(self.args.report, "w") as handle:
                json.dump(
                    {
                        "outcome": outcome,
                        "stage": stage,
                        "message": message,
                        "stages": [{"name": n, "seconds": s, "note": t} for n, s, t in self.stages],
                        "notes": self.notes,
                        "commands": self.log,
                        "seconds": round(time.time() - self.t0, 1),
                    },
                    handle,
                    ensure_ascii=False,
                    indent=1,
                )
        if self.args.keep:
            print(f"kept: {self.base}")
        else:
            shutil.rmtree(self.base, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("--bin-dir", help="directory holding the built kn and knoblerd")
    parser.add_argument("--ollama", choices=["auto", "require", "skip"], default="auto")
    parser.add_argument("--model", help="installed Ollama model (default: KNOBLER_LIVE_MODEL or the first one)")
    parser.add_argument("--report", help="write the stage and command report here (JSON)")
    parser.add_argument("--no-preflight", action="store_true", help="diagnostic: skip the confinement check")
    parser.add_argument("--keep", action="store_true", help="keep the temporary prefix and data root")
    parser.add_argument("--selftest", action="store_true", help="check the gate's own comparison logic and exit")
    args, _ = parser.parse_known_args()
    if args.selftest:
        return selftest()
    args = parser.parse_args()
    if not args.bin_dir:
        parser.error("--bin-dir is required")
    args.bin_dir = os.path.abspath(args.bin_dir)
    gate = Gate(args)
    try:
        gate.execute()
    except Fail as failure:
        outcome = "BLOCKED" if failure.code == 2 else "FAILED"
        gate.finish(outcome, failure.stage, failure.message)
        print(f"GATE {outcome} stage={failure.stage}: {failure.message}", file=sys.stderr)
        for note in gate.notes:
            print(f"note: {note}", file=sys.stderr)
        return failure.code
    except Exception as error:
        message = f"unexpected {type(error).__name__}: {error}"
        gate.finish("FAILED", gate.stage, message)
        print(f"GATE FAILED stage={gate.stage}: {message}", file=sys.stderr)
        return 1
    except BaseException:
        gate.finish("ERROR", gate.stage, "internal error")
        raise
    gate.finish("PASSED", None, "")
    for note in gate.notes:
        print(f"note: {note}")
    print("GATE PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())

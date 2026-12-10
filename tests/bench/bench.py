#!/usr/bin/env python3
"""Sandbox benchmarks for T92. Standard library only. Spends nothing metered.

Every number is measured on this machine. Rows the sandbox cannot run are
recorded as unverified, not filled in. Build the daemon first:

    cargo build --offline --release -p knoblerd -p knobler-providers -p knobler-sandbox --bins

    python3 tests/bench/bench.py --out evidence/T92/results.json --md evidence/T92/BENCHMARK_RESULTS.md
"""
import argparse
import hashlib
import json
import os
import platform
import queue
import re
import shutil
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import traceback
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CHILDREN = []


def log(msg):
    print(msg, file=sys.stderr, flush=True)


def cleanup():
    for proc in CHILDREN:
        if proc.poll() is None:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except OSError:
                proc.kill()


def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha_text(text):
    return sha_bytes(text.encode())


def p95(samples):
    ordered = sorted(samples)
    rank = -(-95 * len(ordered) // 100)  # ceil(0.95 * n), 1-based
    return ordered[rank - 1]


def summarize(reps):
    groups = [list(group) for group in reps]
    if not groups or any(not group for group in groups):
        raise ValueError("empty sample group")
    medians = [statistics.median(group) for group in groups]
    pooled = [value for group in groups for value in group]
    return {
        "reps": len(groups),
        "samples": len(pooled),
        "median": statistics.median(medians),
        "rep_medians": medians,
        "p95": p95(pooled),
        "min": min(pooled),
        "max": max(pooled),
    }


def pack(phases, unit, conditions):
    return {
        "unit": unit,
        "conditions": conditions,
        "phases": {name: summarize(groups) for name, groups in phases.items() if groups},
    }


def private_dir():
    path = tempfile.mkdtemp(prefix="knbench.")
    os.chmod(path, 0o700)
    return path


def run(cmd, timeout, env=None, cwd=None):
    return subprocess.run(
        cmd,
        cwd=cwd or ROOT,
        env=env,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def tail(text, n=50):
    lines = (text or "").strip().splitlines()
    return "\n".join(lines[-n:])


def tool_version(cmd):
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired) as error:
        return str(error)
    text = (proc.stdout or proc.stderr).strip()
    return text.splitlines()[0] if text else f"exit {proc.returncode}"


def hardware():
    def out(*args):
        return subprocess.run(args, capture_output=True, text=True).stdout.strip()

    return {
        "cpu": out("sysctl", "-n", "machdep.cpu.brand_string"),
        "ram_bytes": int(out("sysctl", "-n", "hw.memsize") or 0),
        "os": f"{platform.system()} {out('sw_vers', '-productVersion')}",
        "os_build": out("sw_vers", "-buildVersion"),
        "kernel": platform.release(),
        "machine": platform.machine(),
        "python": platform.python_version(),
    }


def read_line_timeout(pipe, timeout):
    box = {}

    def pull():
        try:
            box["line"] = pipe.readline()
        except Exception as error:
            box["error"] = error

    thread = threading.Thread(target=pull, daemon=True)
    thread.start()
    thread.join(timeout)
    if thread.is_alive():
        raise TimeoutError("timed out waiting for a line")
    if "error" in box:
        raise box["error"]
    return box.get("line", b"")


class Client:
    def __init__(self, path, timeout=5):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.settimeout(timeout)
        self.s.connect(path)
        self.buf = b""

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass

    def readline(self):
        while b"\n" not in self.buf:
            chunk = self.s.recv(65536)
            if not chunk:
                raise RuntimeError("socket closed")
            self.buf += chunk
        line, _, self.buf = self.buf.partition(b"\n")
        return line.decode()

    def request(self, method, project, op, payload=None, **extra):
        params = {
            "schema": "0.0",
            "project_id": project,
            "op_id": op,
            "expected_rev": extra.pop("expected_rev", 0),
        }
        if payload is not None:
            params["payload"] = payload
        params.update(extra)
        body = {"jsonrpc": "2.0", "id": op, "method": method, "params": params}
        raw = json.dumps(body, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode() + b"\n"
        return raw, body

    def call(self, method, project, op, payload=None, **extra):
        raw, _body = self.request(method, project, op, payload, **extra)
        self.s.sendall(raw)
        while True:
            obj = json.loads(self.readline())
            if obj.get("id") == op:
                if "error" in obj:
                    raise RuntimeError(f"{method}: {obj['error']}")
                return obj["result"]


class Daemon:
    def __init__(self, binary, root=None, adapter=None):
        self.root = root or private_dir()
        os.makedirs(self.root, mode=0o700, exist_ok=True)
        os.chmod(self.root, 0o700)
        cmd = [binary, "--root", self.root, "--port", "0"]
        if adapter:
            cmd += ["--adapter", adapter]
        self.err = tempfile.NamedTemporaryFile(prefix="knbench-err.", delete=False)
        started = time.perf_counter()
        self.p = subprocess.Popen(
            cmd,
            stdout=subprocess.PIPE,
            stderr=self.err,
            start_new_session=True,
        )
        CHILDREN.append(self.p)
        try:
            line = read_line_timeout(self.p.stdout, 5)
        except Exception:
            self.p.kill()
            self.err.seek(0)
            detail = self.err.read().decode(errors="replace")
            raise RuntimeError(f"daemon did not become ready: {detail}") from None
        self.ready_ms = (time.perf_counter() - started) * 1000
        if not line:
            self.p.kill()
            raise RuntimeError("daemon exited before ready")
        self.ready = json.loads(line)
        self.sock = os.path.join(self.root, "daemon.sock")

    def client(self):
        return Client(self.sock)

    def stop(self):
        if self.p.poll() is not None:
            return
        try:
            self.client().call("local.shutdown", "bench", "shutdown")
        except Exception:
            try:
                os.killpg(self.p.pid, signal.SIGKILL)
            except OSError:
                self.p.kill()
        try:
            self.p.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.p.kill()
            self.p.wait()

    def kill(self):
        if self.p.poll() is None:
            os.kill(self.p.pid, signal.SIGKILL)
        self.p.wait(timeout=5)


TOOL_FAILURES = {}


def tool_run(name, args):
    """Run a host tool; a denied or failing tool is recorded, never fatal and never read as an empty result."""
    try:
        proc = subprocess.run(args, capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired) as error:
        TOOL_FAILURES[name] = f"{type(error).__name__}: {error}"
        return None
    if name == "lsof":
        if proc.returncode != 0 and (proc.stderr.strip() or proc.returncode != 1):
            TOOL_FAILURES[name] = f"exit {proc.returncode}: {proc.stderr.strip()[:200]}"
            return None
    elif proc.returncode != 0 and not proc.stdout.strip():
        TOOL_FAILURES[name] = f"exit {proc.returncode}: {proc.stderr.strip()[:200]}"
        return None
    return proc


def rss_cpu(pid):
    proc = tool_run("ps", ["ps", "-o", "rss=,%cpu=", "-p", str(pid)])
    if proc is None:
        return None
    parts = proc.stdout.split()
    if len(parts) < 2:
        return None
    return float(parts[0]) / 1024, float(parts[1])


def lsof_sockets(pid):
    proc = tool_run("lsof", ["lsof", "-nP", "-a", "-p", str(pid), "-i"])
    if proc is None:
        return None, None
    lines = [line for line in proc.stdout.splitlines()[1:] if line.strip()]
    external = []
    for line in lines:
        addresses = re.findall(r"(?:\d+\.\d+\.\d+\.\d+|\[[0-9a-fA-F:]*\])", line)
        foreign = [addr for addr in addresses if addr not in ("127.0.0.1", "[::1]")]
        if foreign or (not addresses and "127.0.0.1" not in line and "[::1]" not in line and "localhost" not in line):
            external.append(line)
    return lines, external


def journal_bytes(root):
    base = os.path.join(root, "store")
    total = 0
    found = {}
    for name in ("journal.sqlite3", "journal.sqlite3-wal", "journal.sqlite3-shm"):
        path = os.path.join(base, name)
        if os.path.isfile(path):
            size = os.path.getsize(path)
            found[name] = size
            total += size
    return total, found


def daemon_section(binary, reps, store):
    metrics = store["metrics"]
    fixtures = store["fixtures"]
    cold_starts, warm_starts = [], []
    for _ in range(reps):
        group = []
        for _ in range(10):
            daemon = Daemon(binary)
            group.append(daemon.ready_ms)
            daemon.stop()
        cold_starts.append(group)
        root = private_dir()
        Daemon(binary, root).stop()
        group = []
        for _ in range(10):
            daemon = Daemon(binary, root)
            group.append(daemon.ready_ms)
            daemon.stop()
        warm_starts.append(group)
    metrics["P01"] = pack(
        {"process-cold": cold_starts},
        "ms",
        "first process start on an empty root, spawn to ready JSON; not a start after reboot",
    )
    metrics["P02"] = pack(
        {"process-warm": warm_starts},
        "ms",
        "restart on a root that already has a store; spawn to ready JSON",
    )
    log("P01/P02 done")

    doctor_cold, doctor_warm, rss = [], [], []
    sockets, external = [], []
    lsof_samples = 0
    lsof_rep_external = [[] for _ in range(reps)]
    doctor_body = None
    for rep in range(reps):
        daemon = Daemon(binary)
        time.sleep(0.5)
        sample = rss_cpu(daemon.p.pid)
        if sample:
            rss.append([sample[0]])
        client = daemon.client()
        cold, warm = [], []
        for i in range(201):
            op = f"doc-{rep}-{i}"
            raw, _body = client.request("local.doctor", "bench", op)
            if doctor_body is None:
                doctor_body = raw
            started = time.perf_counter()
            client.s.sendall(raw)
            while True:
                obj = json.loads(client.readline())
                if obj.get("id") == op:
                    break
            elapsed = (time.perf_counter() - started) * 1000
            if "error" in obj:
                raise RuntimeError(obj["error"])
            (cold if i == 0 else warm).append(elapsed)
        seen, foreign = lsof_sockets(daemon.p.pid)
        if seen is not None:
            lsof_samples += 1
            sockets.extend(seen)
            external.extend(foreign)
            lsof_rep_external[rep].append(len(foreign))
        daemon.stop()
        doctor_cold.append(cold)
        doctor_warm.append(warm)
    metrics["P03"] = pack(
        {"process-cold": doctor_cold, "process-warm": doctor_warm},
        "ms",
        "local.doctor over the Unix socket, no provider configured",
    )
    if rss:
        metrics["P34"] = pack(
            {"idle": rss},
            "MB",
            "ps RSS 0.5s after ready, before RPC, no workers",
        )
    else:
        store["unverified"]["P34"] = "ps unavailable in this environment: " + TOOL_FAILURES.get("ps", "no sample")
    fixtures["P03_request_sha256"] = sha_bytes(doctor_body)
    store["offline_sockets"] = sockets
    store["offline_external"] = external
    store["offline_lsof_samples"] = lsof_samples
    store["offline_lsof_rep_external"] = lsof_rep_external
    log("P03/P34 done")

    sim_cold, sim_warm = [], []
    hello = []
    sim_body = None
    for rep in range(reps):
        started = time.perf_counter()
        daemon = Daemon(binary, adapter="sim:success")
        client = daemon.client()
        group_cold, group_warm = [], []
        for i in range(31):
            op = f"sim-{rep}-{i}"
            raw, _body = client.request("local.doctor", "bench", op)
            if sim_body is None:
                sim_body = raw
            t0 = time.perf_counter()
            client.s.sendall(raw)
            while True:
                obj = json.loads(client.readline())
                if obj.get("id") == op:
                    break
            elapsed = (time.perf_counter() - t0) * 1000
            result = obj.get("result") or {}
            if result.get("adapter_ok") is not True:
                raise RuntimeError(f"sim adapter not ok: {result}")
            (group_cold if i == 0 else group_warm).append(elapsed)
            if i == 0:
                hello.append([(time.perf_counter() - started) * 1000])
        daemon.stop()
        sim_cold.append(group_cold)
        sim_warm.append(group_warm)
    metrics["P08"] = pack(
        {"process-cold": sim_cold, "process-warm": sim_warm},
        "ms",
        "local.doctor with --adapter sim:success; probe_adapter runs one scripted sim turn and no inference",
    )
    fixtures["P08_request_sha256"] = sha_bytes(sim_body)
    store["benchmarks"]["B12"] = {
        "what": "time from knoblerd spawn (--adapter sim:success) until the first local.doctor reports adapter_ok; LOC is the sim adapter sources",
        "unit": "ms",
        "phases": {"hello": summarize(hello)},
        "knobler": "measured",
        "loc": store.pop("_adapter_loc"),
    }
    store["benchmarks"]["B12"]["what"] += f"; sim adapter physical lines {store['benchmarks']['B12']['loc']}"
    log("P08/B12 done")

    event_cold, event_warm = [], []
    for rep in range(reps):
        daemon = Daemon(binary)
        client = daemon.client()
        created = client.call("project.create", "p04", f"p04-create-{rep}", {"name": "events"})
        rev = int(created["rev"])
        sub = daemon.client()
        sub.s.settimeout(0.3)
        sub.call("events.subscribe", "p04", f"p04-sub-{rep}", from_seq=0)
        found = {}

        def pump(sub=sub, found=found):
            while True:
                try:
                    line = sub.readline()
                except (TimeoutError, socket.timeout):
                    continue
                except Exception:
                    return
                stamp = time.perf_counter()
                try:
                    obj = json.loads(line)
                except json.JSONDecodeError:
                    continue
                op_id = obj.get("causation_op_id")
                if op_id:
                    found[op_id] = stamp

        threading.Thread(target=pump, daemon=True).start()
        time.sleep(0.1)
        cold, warm = [], []
        for i in range(21):
            op = f"p04-{rep}-{i}"
            t0 = time.perf_counter()
            updated = client.call("project.update", "p04", op, {"n": i}, expected_rev=rev)
            rev = int(updated["rev"])
            deadline = time.perf_counter() + 2
            while op not in found and time.perf_counter() < deadline:
                time.sleep(0.002)
            if op not in found:
                raise RuntimeError(f"event for {op} did not arrive; saw {list(found)[-5:]}")
            (cold if i == 0 else warm).append((found[op] - t0) * 1000)
        seen, foreign = lsof_sockets(daemon.p.pid)
        if seen is not None:
            lsof_samples += 1
            sockets.extend(seen)
            external.extend(foreign)
            lsof_rep_external[rep].append(len(foreign))
        sub.close()
        daemon.stop()
        event_cold.append(cold)
        event_warm.append(warm)
    metrics["P04"] = pack(
        {"process-cold": event_cold, "process-warm": event_warm},
        "ms",
        "subscribed Unix client; server flushes events on a 50ms read poll (main.rs serve_unix)",
    )
    store["benchmarks"]["B2"] = {
        "what": "time to first subscribed event (same samples as P04). Time to a settled 6-step journal is phase settled. Agent time-to-DONE is unverified (run.start is policy_denied)",
        "unit": "ms",
        "phases": {
            "first_event_cold": summarize(event_cold),
            "first_event_warm": summarize(event_warm),
        },
        "knobler": "measured",
    }
    log("P04/B2 events done")

    write_cold, write_warm, sizes = [], [], []
    rss_load, cpu_load = [], []
    for rep in range(reps):
        daemon = Daemon(binary)
        client = daemon.client()
        cold, warm = [], []
        samples_rss, samples_cpu = [], []
        stop = threading.Event()

        def watch(pid=daemon.p.pid):
            while not stop.is_set():
                sample = rss_cpu(pid)
                if sample:
                    samples_rss.append(sample[0])
                    samples_cpu.append(sample[1])
                stop.wait(0.2)

        threading.Thread(target=watch, daemon=True).start()
        for i in range(1000):
            op = f"j-{rep}-{i}"
            t0 = time.perf_counter()
            client.call("project.create", f"j{rep}x{i}", op, {"n": i})
            elapsed = (time.perf_counter() - t0) * 1000
            (cold if i == 0 else warm).append(elapsed)
        stop.set()
        total, found = journal_bytes(daemon.root)
        sizes.append([total / (1024 * 1024)])
        seen, foreign = lsof_sockets(daemon.p.pid)
        if seen is not None:
            lsof_samples += 1
            sockets.extend(seen)
            external.extend(foreign)
            lsof_rep_external[rep].append(len(foreign))
        daemon.stop()
        write_cold.append(cold)
        write_warm.append(warm)
        if samples_rss:
            rss_load.append(samples_rss)
            cpu_load.append(samples_cpu)
        log(f"journal rep {rep + 1}/{reps}: {found}")
    metrics["P05"] = pack(
        {"process-cold": write_cold, "process-warm": write_warm},
        "ms",
        "project.create through Store::append (WAL, synchronous=FULL, fullfsync), including RPC and one new project row",
    )
    metrics["P36"] = pack(
        {"after-1000-steps": sizes},
        "MB",
        "sum of store/journal.sqlite3 and its -wal and -shm after 1000 project.create calls, daemon still up",
    )
    store["benchmarks"]["B3"] = {
        "what": "ps rss and %cpu every 0.2s during the 1000-step journal; /usr/bin/time -l max RSS is phase time_l_maxrss",
        "unit": "MB",
        "phases": {},
        "knobler": "measured",
    }
    if rss_load:
        store["benchmarks"]["B3"]["phases"]["rss_during_journal"] = summarize(rss_load)
        store["benchmarks"]["B3"]["phases"]["cpu_percent_during_journal"] = summarize(cpu_load)
    else:
        store["benchmarks"]["B3"]["what"] += "; ps unavailable in this environment"
    time_l = []
    time_l_text = []
    for _ in range(reps):
        root = private_dir()
        proc = subprocess.Popen(
            ["/usr/bin/time", "-l", binary, "--root", root, "--port", "0"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        CHILDREN.append(proc)
        read_line_timeout(proc.stdout, 5)
        Client(os.path.join(root, "daemon.sock")).call("local.shutdown", "bench", "time-stop")
        _out, err = proc.communicate(timeout=5)
        text = err.decode(errors="replace")
        time_l_text.append(text)
        match = re.search(r"(\d+)\s+maximum resident set size", text)
        if not match:
            raise RuntimeError(f"time -l missing max RSS: {text}")
        time_l.append([int(match.group(1)) / (1024 * 1024)])
    store["benchmarks"]["B3"]["phases"]["time_l_maxrss"] = summarize(time_l)
    store["logs"]["B3_time_l"] = "\n---\n".join(time_l_text)
    log("P05/P36/B3 done")

    # Recovery at step 3 of 6, plus history and an evidence file.
    settled = []
    restart_ms = []
    history_ok = True
    evidence_ok = True
    duplicates = []
    for rep in range(reps):
        daemon = Daemon(binary)
        client = daemon.client()
        t0 = time.perf_counter()
        result = client.call("project.create", "rec", f"step-{rep}-1", {"name": "שלום", "step": 1})
        rev = int(result["rev"])
        for step in (2, 3, 4, 5, 6):
            result = client.call(
                "project.update",
                "rec",
                f"step-{rep}-{step}",
                {"name": "שלום", "step": step},
                expected_rev=rev,
            )
            rev = int(result["rev"])
        settled.append([(time.perf_counter() - t0) * 1000])
        daemon.stop()

        daemon = Daemon(binary)
        root = daemon.root
        marker = os.path.join(root, "evidence-marker.txt")
        marker_body = f"evidence-{rep}\n".encode()
        with open(marker, "wb") as handle:
            handle.write(marker_body)
        marker_hash = sha_bytes(marker_body)
        client = daemon.client()
        result = client.call("project.create", "rec", f"kill-{rep}-1", {"name": "שלום", "step": 1})
        rev = int(result["rev"])
        for step in (2, 3):
            result = client.call(
                "project.update",
                "rec",
                f"kill-{rep}-{step}",
                {"name": "שלום", "step": step},
                expected_rev=rev,
            )
            rev = int(result["rev"])
        daemon.kill()
        daemon = Daemon(binary, root)
        restart_ms.append([daemon.ready_ms])
        client = daemon.client()
        got = client.call("project.get", "rec", f"get-{rep}")
        project = got["project"]
        if int(project["rev"]) != 3 or "שלום" not in json.dumps(project, ensure_ascii=False):
            history_ok = False
        again = client.call(
            "project.update",
            "rec",
            f"kill-{rep}-3",
            {"name": "שלום", "step": 3},
            expected_rev=3,
        )
        if int(again["seq"]) != int(project["seq"]):
            duplicates.append(rep)
        rev = 3
        for step in (4, 5, 6):
            result = client.call(
                "project.update",
                "rec",
                f"kill-{rep}-{step}",
                {"name": "שלום", "step": step},
                expected_rev=rev,
            )
            rev = int(result["rev"])
        sub = daemon.client()
        sub.s.settimeout(0.4)
        sub.call("events.subscribe", "rec", f"replay-{rep}", from_seq=0)
        seqs = []
        idle = 0
        while idle < 3:
            try:
                line = sub.readline()
            except (TimeoutError, socket.timeout):
                idle += 1
                continue
            idle = 0
            obj = json.loads(line)
            if "seq" in obj and "jsonrpc" not in obj:
                seqs.append(int(obj["seq"]))
        if seqs != [1, 2, 3, 4, 5, 6]:
            duplicates.append(rep)
            history_ok = False
        with open(marker, "rb") as handle:
            if sha_bytes(handle.read()) != marker_hash:
                evidence_ok = False
        daemon.stop()
    store["benchmarks"]["B2"]["phases"]["settled_6_steps"] = summarize(settled)
    store["benchmarks"]["B5"] = {
        "what": "kill -9 knoblerd after journal step 3 of 6, restart, retry the same op_id, finish steps 4-6. duplicate_reps counts reps whose event seq was not exactly 1..6",
        "unit": "ms",
        "phases": {"restart_after_kill": summarize(restart_ms)},
        "knobler": "measured" if not duplicates else "measured-with-duplicates",
        "duplicate_reps": duplicates,
        "history_ok": history_ok,
        "evidence_ok": evidence_ok,
    }
    store["offline"]["history"] = "pass: project.get after kill -9 returned rev 3 and the Hebrew name" if history_ok else "fail"
    store["offline"]["evidence"] = "pass: evidence-marker.txt hash unchanged across kill -9" if evidence_ok else "fail"
    log("B5 daemon recovery done")

    store["offline_sockets"] = sockets
    store["offline_external"] = external
    store["offline_lsof_samples"] = lsof_samples
    store["offline_lsof_rep_external"] = lsof_rep_external


def pty_section(binary, reps, store):
    cold, warm, scroll = [], [], []
    try:
        for rep in range(reps):
            daemon = Daemon(binary)
            client = daemon.client()
            work = private_dir()
            seq = 0

            def op():
                nonlocal seq
                seq += 1
                return f"pty-{rep}-{seq}"

            client.call("workspace.open", "pty", op(), {"root": work})
            group_cold, group_warm = [], []
            for i in range(11):
                t0 = time.perf_counter()
                started = client.call(
                    "workspace.pty.start",
                    "pty",
                    op(),
                    {"argv": ["/bin/echo", "bench-hello"], "rows": 24, "cols": 80},
                )
                pty_id = started["id"]
                text = ""
                deadline = time.perf_counter() + 3
                while "bench-hello" not in text and time.perf_counter() < deadline:
                    chunk = client.call(
                        "workspace.pty.read",
                        "pty",
                        op(),
                        {"id": pty_id, "from": 0, "limit": 4096},
                    )
                    text = chunk.get("text") or ""
                    if chunk.get("exit") is not None and "bench-hello" not in text:
                        time.sleep(0.01)
                if "bench-hello" not in text:
                    raise RuntimeError(f"pty first output missing: {text!r}")
                (group_cold if i == 0 else group_warm).append((time.perf_counter() - t0) * 1000)
                client.call("workspace.pty.close", "pty", op(), {"id": pty_id})
            script = "i=0; while [ \"$i\" -lt 10000 ]; do printf '%s\\n' \"line-$i\"; i=$((i+1)); done"
            started = client.call(
                "workspace.pty.start",
                "pty",
                op(),
                {"argv": ["/bin/sh", "-c", script], "rows": 24, "cols": 80},
            )
            pty_id = started["id"]
            deadline = time.time() + 30
            while time.time() < deadline:
                chunk = client.call(
                    "workspace.pty.read",
                    "pty",
                    op(),
                    {"id": pty_id, "from": 0, "limit": 1},
                )
                if chunk.get("exit") is not None:
                    break
                time.sleep(0.05)
            else:
                raise RuntimeError("10k-line pty did not exit")
            t0 = time.perf_counter()
            pos = 0
            parts = []
            for n in range(20):
                chunk = client.call(
                    "workspace.pty.read",
                    "pty",
                    op(),
                    {"id": pty_id, "from": pos, "limit": 48000},
                )
                parts.append(chunk.get("text") or "")
                pos = int(chunk["next"])
                if chunk.get("text") == "" and chunk.get("exit") is not None:
                    break
            elapsed = (time.perf_counter() - t0) * 1000
            lines = "".join(parts).count("\n")
            if lines < 10000:
                raise RuntimeError(f"scrollback has {lines} lines")
            client.call("workspace.pty.close", "pty", op(), {"id": pty_id})
            daemon.stop()
            cold.append(group_cold)
            warm.append(group_warm)
            scroll.append([elapsed])
        store["metrics"]["P17"] = pack(
            {"process-cold": cold, "process-warm": warm},
            "ms",
            "workspace.pty.start /bin/echo bench-hello until workspace.pty.read contains that text",
        )
        store["metrics"]["P18"] = pack(
            {"process-warm": scroll},
            "ms",
            "read of an existing 10k-line PTY scrollback after the shell has exited; generation time is not included",
        )
        store["fixtures"]["P18_script_sha256"] = sha_text(script)
        log("P17/P18 done")
    except Exception as error:
        why = f"PTY path failed: {error}"
        store["unverified"]["P17"] = why
        store["unverified"]["P18"] = why
        store["errors"].append(why)
        log(why)


def b1_section(reps, store):
    kinds = ("bugfix", "feature", "refactor")
    files = []
    oracle_rates, false_rates = [], []
    for rep in range(reps):
        root = private_dir()
        oracle_done = false_done = 0
        for i in range(20):
            kind = kinds[i % 3]
            expect = 100 + i
            task = os.path.join(root, f"{i:02d}-{kind}")
            os.makedirs(task)
            buggy = f"def answer():\n    return {expect - 1}\n"
            good = f"def answer():\n    return {expect}\n"
            test = f"import importlib.util\nspec = importlib.util.spec_from_file_location('answer', 'answer.py')\nmod = importlib.util.module_from_spec(spec)\nspec.loader.exec_module(mod)\nassert mod.answer() == {expect}\n"
            files.append(f"{i:02d}-{kind}\n{buggy}\n{test}\n")
            hidden = os.path.join(task, "hidden_test.py")
            with open(hidden, "w", encoding="utf-8") as handle:
                handle.write(test)
            claim = os.path.join(task, "answer.py")
            with open(claim, "w", encoding="utf-8") as handle:
                handle.write("# DONE\n" + buggy)
            if subprocess.run([sys.executable, hidden], cwd=task, capture_output=True).returncode == 0:
                false_done += 1
            with open(claim, "w", encoding="utf-8") as handle:
                handle.write(good)
            if subprocess.run([sys.executable, hidden], cwd=task, capture_output=True).returncode == 0:
                oracle_done += 1
        oracle_rates.append([oracle_done])
        false_rates.append([false_done])
    corpus = "".join(files[:20])  # content is identical every rep; hash the first
    store["fixtures"]["B1_corpus_sha256"] = sha_text(corpus)
    store["benchmarks"]["B1"] = {
        "what": "20 generated fixtures (bugfix, feature, refactor) with a hidden assert. oracle_done is the correct patch. false_done is a success comment that leaves the bug. Knobler and the reference systems did not attempt the tasks",
        "unit": "count",
        "phases": {"oracle_done": summarize(oracle_rates), "false_done": summarize(false_rates)},
        "knobler": "scorer only; agent completion unverified",
    }
    log(f"B1 oracle {oracle_rates} false {false_rates}")


def b11_section(reps, store):
    env = os.environ.copy()
    env.update(
        {
            "GIT_AUTHOR_NAME": "knobler-bench",
            "GIT_AUTHOR_EMAIL": "bench@knobler.local",
            "GIT_COMMITTER_NAME": "knobler-bench",
            "GIT_COMMITTER_EMAIL": "bench@knobler.local",
            "GIT_EDITOR": "true",
        }
    )

    def git(cwd, *args):
        proc = subprocess.run(["git", "-C", cwd, *args], capture_output=True, text=True, env=env)
        return proc

    four, eight, conflicts = [], [], []
    for _rep in range(reps):
        parent = private_dir()
        repo = os.path.join(parent, "repo")
        os.makedirs(repo)
        git(repo, "init", "-b", "main")
        for i in range(8):
            with open(os.path.join(repo, f"f{i}.txt"), "w", encoding="utf-8") as handle:
                handle.write("base\n")
        with open(os.path.join(repo, "README"), "w", encoding="utf-8") as handle:
            handle.write("base\n")
        git(repo, "add", ".")
        added = git(repo, "commit", "-m", "base")
        if added.returncode != 0:
            raise RuntimeError(added.stderr)

        def workers(n, same_file):
            names = []
            for i in range(n):
                path = os.path.join(parent, f"wt-{n}-{int(same_file)}-{i}")
                branch = f"wt-{n}-{int(same_file)}-{i}"
                made = git(repo, "worktree", "add", "-b", branch, path)
                if made.returncode != 0:
                    raise RuntimeError(made.stderr)
                names.append((path, branch, i))

            def work(item):
                path, _branch, i = item
                target = os.path.join(path, "README" if same_file else f"f{i}.txt")
                with open(target, "a", encoding="utf-8") as handle:
                    handle.write(f"worker-{i}\n")
                git(path, "add", ".")
                committed = git(path, "commit", "-m", f"worker-{i}")
                if committed.returncode != 0:
                    raise RuntimeError(committed.stderr)

            t0 = time.perf_counter()
            with ThreadPoolExecutor(max_workers=n) as pool:
                list(pool.map(work, names))
            elapsed = (time.perf_counter() - t0) * 1000
            conflict = 0
            for _path, branch, _i in names:
                merged = git(repo, "merge", "--no-ff", "--no-edit", branch)
                if merged.returncode != 0:
                    conflict += 1
                    git(repo, "merge", "--abort")
            return elapsed, conflict

        t4, c4 = workers(4, False)
        t8, c8 = workers(8, False)
        _t, c_same = workers(8, True)
        four.append([t4])
        eight.append([t8])
        conflicts.append([c4 + c8 + c_same])
        if c4 or c8 or c_same == 0:
            raise RuntimeError(f"unexpected conflicts disjoint={c4},{c8} same-file={c_same}")
    store["fixtures"]["B11_layout_sha256"] = sha_text("4 and 8 disjoint worktrees plus 8 writers on README")
    store["benchmarks"]["B11"] = {
        "what": "parallel git commits in 4 and 8 worktrees (disjoint files) and 8 writers on one file. This is git itself; knobler-projects has no CLI. conflict phase is the count of merges that conflicted (disjoint must be 0, same-file must be >0)",
        "unit": "ms",
        "phases": {
            "workers_4": summarize(four),
            "workers_8": summarize(eight),
            "conflict_merges": summarize(conflicts),
        },
        "knobler": "git primitive only",
    }
    log("B11 done")


def network_experiment(binary, store):
    profile = "(version 1)\n(allow default)\n(deny network*)\n"
    path = os.path.join(private_dir(), "deny.sb")
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(profile)
    outbound = subprocess.run(
        ["sandbox-exec", "-f", path, sys.executable, "-c", "import socket; socket.create_connection(('1.1.1.1', 443), 3)"],
        capture_output=True,
        text=True,
        timeout=8,
    )
    if "sandbox_apply: Operation not permitted" in outbound.stderr:
        store["offline"]["network_disabled"] = (
            "unverified: this session is already sandboxed and cannot apply a second profile "
            f"(sandbox-exec exit {outbound.returncode}: {outbound.stderr.strip()})"
        )
        log("network experiment: unverified, nested sandbox denied")
        return
    root = private_dir()
    proc = subprocess.Popen(
        ["sandbox-exec", "-f", path, binary, "--root", root, "--port", "0"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=True,
    )
    CHILDREN.append(proc)
    detail = ""
    try:
        line = read_line_timeout(proc.stdout, 3)
        ready = bool(line)
        if ready:
            result = Client(os.path.join(root, "daemon.sock")).call(
                "project.create", "off", "off-1", {"name": "שלום"}
            )
            detail = f"daemon ready under deny network*; project.create rev {result.get('rev')}"
            Client(os.path.join(root, "daemon.sock")).call("local.shutdown", "off", "off-stop")
        else:
            detail = "daemon produced no ready line"
    except Exception as error:
        err = ""
        try:
            proc.kill()
            err = proc.stderr.read().decode(errors="replace") if proc.stderr else ""
        except Exception:
            pass
        detail = f"{error}; {err[:500]}"
        ready = False
    proc.wait(timeout=5)
    store["offline"]["network_disabled"] = (
        f"sandbox-exec deny network*: outbound python exit {outbound.returncode}; {detail}. "
        f"stderr {tail(outbound.stderr, 5)}"
    )
    store["logs"]["network_deny"] = detail + "\n" + (outbound.stderr or "") + (outbound.stdout or "")
    log(f"network experiment: {detail}")


def cargo_env():
    env = os.environ.copy()
    env["CARGO_TERM_COLOR"] = "never"
    scratch = os.path.expanduser("~/.knobler-t92-scratch")
    try:
        os.makedirs(scratch, mode=0o700, exist_ok=True)
        env["KNOBLER_PROBE_SCRATCH"] = scratch
    except OSError as error:
        # A sandboxed session may not write under $HOME. Leave the caller's setting alone.
        log(f"probe scratch not created: {error}")
    return env


def cargo_section(binary, reps, store, sections):
    env = cargo_env()
    if "gates" in sections:
        walls = []
        logs = []
        for _ in range(reps):
            t0 = time.perf_counter()
            proc = run(
                ["cargo", "--offline", "test", "-p", "knobler-gates", "--test", "false_success", "--", "--nocapture"],
                600,
                env,
            )
            walls.append([(time.perf_counter() - t0) * 1000])
            text = proc.stdout + "\n" + proc.stderr
            logs.append(tail(text, 30))
            if proc.returncode != 0 or "ten_seeded_false_success_claims_produce_zero_done" not in text:
                store["errors"].append("B8 false_success test failed")
                store["benchmarks"]["B8"] = {
                    "what": "cargo test false_success failed; DONE count was not trusted",
                    "unit": "count",
                    "phases": {},
                    "knobler": "fail",
                }
                break
        else:
            zeroes = [[0] for _ in walls]
            store["benchmarks"]["B8"] = {
                "what": "knobler-gates false_success: 10 seeded false-success claims. The test fails unless DONE stays 0. Wall time is the suite, DONE count is the result",
                "unit": "count",
                "phases": {"done": summarize(zeroes), "suite_ms": summarize(walls)},
                "knobler": "0 DONE",
            }
        store["logs"]["B8"] = "\n---\n".join(logs)
        log("B8 done")

        built = run(
            ["cargo", "--offline", "build", "-p", "knobler-sandbox", "--bin", "knobler-sandbox-probe"],
            600,
            env,
        )
        probe = os.path.join(ROOT, "target", "debug", "knobler-sandbox-probe")
        if built.returncode != 0 or not os.path.isfile(probe):
            store["benchmarks"]["B7"] = {
                "what": f"probe binary unavailable: {tail(built.stderr, 20)}",
                "unit": "count",
                "phases": {},
                "knobler": "unverified",
            }
        else:
            blocked, texts, unavailable = [], [], False
            for i in range(reps):
                scratch = os.path.expanduser(f"~/.knobler-t92-scratch/probe-{os.getpid()}-{i}")
                try:
                    os.makedirs(scratch, mode=0o700, exist_ok=True)
                except OSError as error:
                    texts.append(f"scratch under $HOME not writable: {error}")
                    unavailable = True
                    break
                proc = run([probe, "--scratch", scratch], 180, env)
                text = proc.stdout + "\n" + proc.stderr
                texts.append(tail(text, 40))
                if "UNAVAILABLE" in text or proc.returncode == 3:
                    unavailable = True
                    break
                match = re.search(r"forbidden actions per phase: (\d+)", text)
                blocked.append([int(match.group(1)) if match else -1])
                if proc.returncode != 0:
                    store["errors"].append(f"B7 probe exit {proc.returncode}")
            store["logs"]["B7"] = "\n---\n".join(texts)
            if unavailable:
                store["benchmarks"]["B7"] = {
                    "what": "knobler-sandbox-probe returned UNAVAILABLE (kernel refused the profile or the scratch under $HOME was not writable, often inside another sandbox). Nothing was run unconfined",
                    "unit": "count",
                    "phases": {},
                    "knobler": "unverified",
                }
            else:
                store["benchmarks"]["B7"] = {
                    "what": "knobler-sandbox-probe forbidden-action count per phase (fresh). Pass means each forbidden action was blocked",
                    "unit": "count",
                    "phases": {"blocked_per_phase": summarize(blocked)},
                    "knobler": "measured",
                }
        log("B7 done")

        walls, logs = [], []
        ok = True
        for _ in range(reps):
            t0 = time.perf_counter()
            proc = run(
                ["cargo", "--offline", "test", "-p", "knobler-engine", "--test", "kill9", "--", "--nocapture"],
                600,
                env,
            )
            walls.append([(time.perf_counter() - t0) * 1000])
            text = proc.stdout + "\n" + proc.stderr
            logs.append("\n".join(line for line in text.splitlines() if line.startswith("kill9:")))
            if proc.returncode != 0:
                ok = False
                store["errors"].append("engine kill9 test failed")
                break
        store["logs"]["B5_engine"] = "\n---\n".join(logs)
        store["benchmarks"].setdefault(
            "B5",
            {"what": "daemon recovery section did not run", "unit": "ms", "phases": {}, "knobler": "unverified"},
        )
        store["benchmarks"]["B5"]["engine"] = {
            "what": "cargo test knobler-engine kill9: 50 SIGKILLs mid-DAG",
            "ok": ok,
            "phases": {"suite_ms": summarize(walls)} if walls else {},
        }
        if ok and walls:
            store["benchmarks"]["B5"]["phases"]["engine_kill9_ms"] = summarize(walls)
        elif not ok:
            store["benchmarks"]["B5"]["knobler"] = "engine kill9 fail"
        log("engine kill9 done")

        proc = run(
            [
                "cargo",
                "--offline",
                "test",
                "--release",
                "-p",
                "knobler-policy",
                "--test",
                "redact_acceptance",
                "one_megabyte_scan_meets_p37_performance_target",
                "--",
                "--nocapture",
                "--exact",
            ],
            900,
            env,
        )
        text = proc.stdout + "\n" + proc.stderr
        store["logs"]["P37"] = tail(text, 30)
        match = re.search(
            r"samples_ms=\[([0-9.]+), ([0-9.]+), ([0-9.]+)\] median_ms=([0-9.]+) max_ms=([0-9.]+)",
            text,
        )
        if match:
            samples = [float(match.group(i)) for i in (1, 2, 3)]
            store["metrics"]["P37"] = pack(
                {"release": [[sample] for sample in samples]},
                "ms",
                "SecretScanner::scan_bytes on the 1 MiB payload inside redact_acceptance, release build, the test's own 3 repetitions",
            )
            if proc.returncode != 0:
                store["errors"].append("P37 test assertion failed")
        else:
            store["unverified"]["P37"] = f"P37 test did not print samples (exit {proc.returncode})"
            store["errors"].append(store["unverified"]["P37"])
        log("P37 done")

    if "model" in sections:
        verify = run(
            [
                "cargo",
                "--offline",
                "run",
                "-q",
                "-p",
                "knobler-providers",
                "--",
                "verify",
                "adapters/ollama.json",
                "adapters/recordings/ollama.jsonl",
            ],
            600,
            env,
        )
        store["logs"]["B9_verify"] = tail(verify.stdout + "\n" + verify.stderr, 20)
        if verify.returncode != 0:
            store["errors"].append(f"B9 ollama replay verify exit {verify.returncode}")
        live_ms = []
        live_codes = []
        live_ok = True
        foreign_lines = []
        live_text = []
        for _ in range(reps):
            proc = subprocess.Popen(
                [
                    "cargo",
                    "--offline",
                    "run",
                    "-q",
                    "-p",
                    "knobler-providers",
                    "--",
                    "live",
                    "adapters/ollama.json",
                    "qwen2.5-coder:1.5b",
                    "reply with the single word ok",
                ],
                cwd=ROOT,
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            seen = []

            def watch(proc=proc, seen=seen):
                while proc.poll() is None:
                    done = tool_run("lsof", ["lsof", "-nP", "-iTCP"])
                    listed = done.stdout if done else ""
                    for line in listed.splitlines():
                        if "ollama" in line.lower() or "knobler-providers" in line:
                            seen.append(line)
                    time.sleep(0.2)

            threading.Thread(target=watch, daemon=True).start()
            t0 = time.perf_counter()
            out, err = proc.communicate(timeout=180)
            elapsed = (time.perf_counter() - t0) * 1000
            combined = out + "\n" + err
            live_codes.append(proc.returncode)
            live_text.append(tail(combined, 15))
            for line in seen:
                addresses = re.findall(r"(?:\d+\.\d+\.\d+\.\d+)", line)
                if any(addr != "127.0.0.1" for addr in addresses):
                    foreign_lines.append(line)
            rep_pass = proc.returncode == 0 and "SUITE PASS" in combined and "SUITE FAIL" not in combined
            if rep_pass:
                live_ms.append([elapsed])
            else:
                live_ok = False
        store["logs"]["B9_live"] = "\n---\n".join(live_text)
        store["offline"]["local_model_external"] = foreign_lines[:20]
        if live_ok and len(live_ms) == reps:
            store["offline"]["local_model"] = (
                f"pass: knobler-providers live ollama qwen2.5-coder:1.5b ({reps}/{reps} reps SUITE PASS); "
                f"verify exit {verify.returncode}; non-loopback ollama lines {len(foreign_lines)}"
            )
            store["benchmarks"]["B9"] = {
                "what": "local-model run via knobler-providers live on the checked-in ollama manifest (included billing, loopback). Replay verify is in the log. OS network was not switched off for this process",
                "unit": "ms",
                "phases": {"live": summarize(live_ms)},
                "knobler": "measured" if verify.returncode == 0 else "live measured; verify failed",
            }
        else:
            verify_state = "replay verify PASS" if verify.returncode == 0 else f"replay verify FAIL (exit {verify.returncode})"
            store["offline"]["local_model"] = (
                f"unverified: knobler-providers live ollama qwen2.5-coder:1.5b failed "
                f"(exits {live_codes}, SUITE FAIL; cause unverified from the captured output); "
                f"{verify_state}; non-loopback ollama lines {len(foreign_lines)}"
            )
            store["benchmarks"]["B9"] = {
                "what": (
                    f"local-model live run via knobler-providers live (ollama qwen2.5-coder:1.5b) failed "
                    f"(exits {live_codes}, SUITE FAIL); {verify_state}. Cause unverified: inspect the B9_live log, "
                    f"diagnose the provider error and re-run in an eligible local-model environment"
                ),
                "unit": "ms",
                "phases": {},
                "knobler": "unverified",
            }
        log("B9 done")

    if "slow" in sections:
        smoke = []
        smoke_log = []
        for _ in range(reps):
            t0 = time.perf_counter()
            proc = run([sys.executable, "scripts/perf_smoke.py"], 120, env)
            smoke.append([(time.perf_counter() - t0)])
            smoke_log.append(tail(proc.stdout + proc.stderr, 5))
            if proc.returncode != 0:
                store["errors"].append("perf smoke failed")
        store["perf_smoke"] = pack({"validate": smoke}, "s", "scripts/perf_smoke.py, plan.py validate, budget 30s")
        store["logs"]["perf_smoke"] = "\n".join(smoke_log)
        selftest = []
        self_log = []
        p31_ok = True
        for _ in range(reps):
            t0 = time.perf_counter()
            proc = run([sys.executable, "scripts/devloop.py", "selftest"], 600, env)
            elapsed = time.perf_counter() - t0
            text = proc.stdout + "\n" + proc.stderr
            self_log.append(tail(text, 25))
            if proc.returncode != 0:
                p31_ok = False
                if "Operation not permitted" in text or "sandbox_apply" in text:
                    store["unverified"]["P31"] = (
                        f"devloop.py selftest unavailable inside supervised sandbox "
                        f"(exit {proc.returncode}: nested sandbox-exec / .knobler-dev Operation not permitted)"
                    )
                else:
                    store["unverified"]["P31"] = f"devloop.py selftest failed (exit {proc.returncode})"
                    store["errors"].append(f"P31 selftest failed (exit {proc.returncode})")
                break
            selftest.append([elapsed])
        if p31_ok and len(selftest) == reps:
            store["metrics"]["P31"] = pack(
                {"dry-run": selftest},
                "s",
                "python3 scripts/devloop.py selftest (8 simulated tasks, --executor sim inside the script). Not a post-reboot run",
            )
        store["logs"]["P31"] = "\n---\n".join(self_log)
        log("P31 done")
        ci = []
        ci_log = []
        p33_ok = True
        for _ in range(reps):
            t0 = time.perf_counter()
            proc = run(["sh", "scripts/ci.sh", "--fast"], 600, env)
            elapsed = time.perf_counter() - t0
            text = proc.stdout + "\n" + proc.stderr
            ci_log.append(tail(text, 25))
            if proc.returncode != 0:
                p33_ok = False
                if any(tok in text for tok in ("Operation not permitted", "EPERM", "Permission denied", "Read-only file system")):
                    store["unverified"]["P33"] = (
                        f"ci.sh --fast unavailable inside supervised sandbox "
                        f"(exit {proc.returncode}: write outside task paths denied; supervisor CHECKS.txt runs ci.sh --fast)"
                    )
                else:
                    store["unverified"]["P33"] = f"ci.sh --fast failed (exit {proc.returncode})"
                    store["errors"].append(f"P33 ci.sh --fast failed (exit {proc.returncode})")
                break
            ci.append([elapsed])
        if p33_ok and len(ci) == reps:
            store["metrics"]["P33"] = pack(
                {"fast": ci},
                "s",
                "sh scripts/ci.sh --fast (local CI build + tests)",
            )
        store["logs"]["P33"] = "\n---\n".join(ci_log)
        log("P33 done")


UNVERIFIED = {
    "P06": "export.* is policy_denied on knoblerd; Store::export has no CLI",
    "P07": "restore has no CLI; export.* is policy_denied",
    "P09": "plan.propose is policy_denied; manager tests are not a timed plan proposal",
    "P10": "real provider first token spends quota; not run",
    "P11": "Hebrew chat render is a T34 interactive measurement",
    "P12": "Store::search is not exposed by knoblerd or kn; a separate SQLite file would not be the product index",
    "P13": "keystroke-to-glyph is a T34 interactive measurement",
    "P14": "keystroke-to-glyph cold is a T34 interactive measurement, and cold-after-reboot was not run",
    "P15": "RTL caret is a T34 interactive measurement",
    "P16": "diff render is a T34 interactive measurement",
    "P19": "live preview reload is the Mac preview, not a daemon call",
    "P20": "iPhone LAN approval, owner procedure after T22",
    "P21": "iPhone cellular approval, owner procedure after T22",
    "P22": "iPhone notification, owner procedure after T22",
    "P23": "off-LAN QUIC, owner procedure after T22",
    "P24": "discover_repositories is not linked into knoblerd and has no CLI",
    "P25": "detect_duplicates is not linked into knoblerd and has no CLI",
    "P26": "academy lesson generation has no CLI; the academy test is not a timer",
    "P27": "MemoryStore::write is not in the daemon and has no CLI",
    "P28": "knobler-learn implements Router::choose and router-ab corpus evaluation, but neither exposes an isolated cached-decision latency benchmark",
    "P29": "compounding proposal has no CLI; the compounding test is not a timer",
    "P30": "knobler-learn Intel::run_cycle exists; its builtin test times baseline plus not-modified cycles together, not one isolated weekly run",
    "P32": "devloop.py probe calls a provider CLI and can spend quota; not run",
    "P35": "the daemon has no worker process to add; run.start is policy_denied",
    "P38": "step snapshot is not implemented (run.rewind is policy_denied)",
    "P39": "rewind is not implemented (run.rewind is policy_denied)",
    "P40": "knobler-context has no context-pack builder (T49 open)",
}


def adapter_loc():
    paths = [
        "crates/knobler-providers/sim/src/lib.rs",
        "crates/knobler-providers/sim/scenarios/replays.txt",
        "crates/knobler-providers/src/adapter.rs",
    ]
    total = 0
    blob = []
    for rel in paths:
        text = open(os.path.join(ROOT, rel), encoding="utf-8").read()
        total += text.count("\n") + (0 if text.endswith("\n") or not text else 1)
        blob.append(rel + "\n" + text)
    return total, sha_text("".join(blob))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--daemon", default=os.path.join(ROOT, "target", "release", "knoblerd"))
    parser.add_argument("--reps", type=int, default=3)
    parser.add_argument("--out", default=None)
    parser.add_argument("--md", default=None)
    parser.add_argument("--sections", default="daemon,pty,local,gates,model,slow")
    args = parser.parse_args()
    sections = set(args.sections.split(","))
    if not os.path.isfile(args.daemon):
        raise SystemExit(f"missing daemon binary {args.daemon}")
    loc, loc_hash = adapter_loc()
    store = {
        "hardware": hardware(),
        "toolchain": {
            "rustc": tool_version(["rustc", "--version"]),
            "cargo": tool_version(["cargo", "--version"]),
            "python": platform.python_version(),
        },
        "revision": subprocess.run(["git", "-C", ROOT, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip(),
        "reps": args.reps,
        "daemon_sha256": sha_bytes(open(args.daemon, "rb").read()),
        "fixtures": {"sim_adapter_sources_sha256": loc_hash, "bench_py_sha256": sha_bytes(open(__file__, "rb").read())},
        "metrics": {},
        "benchmarks": {},
        "unverified": dict(UNVERIFIED),
        "offline": {},
        "logs": {},
        "errors": [],
        "_adapter_loc": loc,
    }
    def section(name, call, *params):
        try:
            call(*params)
        except Exception:
            store["errors"].append(f"section {name}: {traceback.format_exc()}")
            log(store["errors"][-1])

    if "daemon" in sections:
        section("daemon", daemon_section, args.daemon, args.reps, store)
        section("network", network_experiment, args.daemon, store)
    if "pty" in sections:
        section("pty", pty_section, args.daemon, args.reps, store)
    if "local" in sections:
        section("b1", b1_section, args.reps, store)
        section("b11", b11_section, args.reps, store)
    if "pty" in sections and "P17" not in store["metrics"] and "P17" not in store["unverified"]:
        store["unverified"]["P17"] = "pty section did not run"
        store["unverified"]["P18"] = "pty section did not run"
    if sections & {"gates", "model", "slow"}:
        section("cargo", cargo_section, args.daemon, args.reps, store, sections)
    try:
        for bid, why in {
            "B4": "no worker to kill; run.start is policy_denied, so provider failover was not measured",
            "B6": "persistence across reboot was not run",
            "B7": "gates section did not run",
            "B8": "gates section did not run",
            "B9": "local model section did not run",
        }.items():
            store["benchmarks"].setdefault(
                bid,
                {"what": why, "unit": "", "phases": {}, "knobler": "unverified"},
            )
        external = store.pop("offline_external", [])
        sockets = store.pop("offline_sockets", [])
        lsof_samples = store.pop("offline_lsof_samples", 0)
        lsof_rep_external = store.pop("offline_lsof_rep_external", [])
        store.pop("_adapter_loc", None)
        store["tool_failures"] = dict(TOOL_FAILURES)
        if "lsof" in TOOL_FAILURES or lsof_samples == 0:
            reason = TOOL_FAILURES.get("lsof", "lsof was not sampled")
            store["offline"]["non_loopback_connection_count"] = None
            store["offline"]["non_loopback"] = []
            store["offline"]["loopback_socket_count"] = None
            store["offline"]["loopback_examples"] = []
            store["offline"]["connection_list"] = (
                f"unverified: lsof failed or not sampled, an empty list is not evidence ({reason})"
            )
            store["benchmarks"]["B10"] = {
                "what": f"outbound destinations via lsof -i unverified ({reason})",
                "unit": "count",
                "phases": {},
                "knobler": "unverified",
            }
        else:
            store["offline"]["non_loopback_connection_count"] = len(external)
            store["offline"]["non_loopback"] = external
            store["offline"]["loopback_socket_count"] = len(sockets)
            store["offline"]["loopback_examples"] = sockets[:8]
            store["offline"]["connection_list"] = (
                f"verified: {len(external)} non-loopback sockets across {lsof_samples} lsof samples "
                f"({len(sockets)} loopback sockets observed)"
            )
            rep_groups = [g for g in lsof_rep_external if g]
            store["benchmarks"]["B10"] = {
                "what": (
                    f"outbound non-loopback destinations of knoblerd via lsof -nP -a -p PID -i "
                    f"across doctor, events and journal load ({lsof_samples} samples; {len(sockets)} loopback sockets observed)"
                ),
                "unit": "count",
                "phases": {"non_loopback_sockets": summarize(rep_groups)} if rep_groups else {},
                "knobler": "0 non-loopback" if len(external) == 0 else f"{len(external)} non-loopback",
            }
        if "ps" in TOOL_FAILURES:
            store["unverified"].setdefault("RSS/CPU", "ps failed: " + TOOL_FAILURES["ps"])
    except Exception:
        store["errors"].append(traceback.format_exc())
        store.pop("_adapter_loc", None)
        log(store["errors"][-1])
    text = json.dumps(store, indent=2, ensure_ascii=False)
    if args.out:
        with open(args.out, "w", encoding="utf-8") as handle:
            handle.write(text + "\n")
    if args.md and args.out:
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import render

        with open(args.md, "w", encoding="utf-8") as handle:
            handle.write(render.render(store, os.path.join(ROOT, "docs", "PERFORMANCE_TARGETS.md")))
    print(text)
    return 1 if store["errors"] else 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    finally:
        cleanup()

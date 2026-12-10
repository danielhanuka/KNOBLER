#!/usr/bin/env python3
"""Render BENCHMARK_RESULTS.md from bench.py JSON and docs/PERFORMANCE_TARGETS.md.

Usage: python3 tests/bench/render.py results.json docs/PERFORMANCE_TARGETS.md
"""
import json
import re
import sys


def targets_of(path):
    rows = []
    for line in open(path, encoding="utf-8"):
        m = re.match(r"^\| (P\d\d) \| (.+?) \| (.+?) \| (\d+\+?) \|$", line.strip())
        if m:
            rows.append({"id": m.group(1), "metric": m.group(2), "target": m.group(3), "phase": m.group(4)})
    return rows


def limit_of(text):
    m = re.search(r"([\d.]+)", text)
    return float(m.group(1)) if m else None


def fmt(n, unit):
    if n is None:
        return ""
    if unit == "count":
        return f"{n:.0f}" if float(n).is_integer() else f"{n:.3f}"
    if unit in ("MB", "s"):
        return f"{n:.3f}"
    return f"{n:.4f}" if n < 1 else f"{n:.3f}"


def judge(stats, limit):
    if not stats or limit is None:
        return "unverified"
    med_ok = stats["median"] <= limit
    spread_ok = stats["p95"] <= (2 * stats["median"] if stats["median"] else 0)
    med = "median met" if med_ok else "MISS median"
    spread = "p95 <= 2x median" if spread_ok else "MISS p95 > 2x median"
    return f"{med}; {spread}"


def render(res, targets_path):
    targets = targets_of(targets_path)
    h = res["hardware"]
    lines = []
    w = lines.append
    w("# BENCHMARK_RESULTS (T92)\n")
    w(
        f"Hardware: {h.get('cpu', '')}, {h.get('ram_bytes', 0) / 2**30:.0f} GB, "
        f"{h.get('os', '')} (build {h.get('os_build', '')}, kernel {h.get('kernel', '')}, {h.get('machine', '')})."
    )
    w(f"Revision `{res.get('revision', '')}`. Toolchain: {res.get('toolchain', {})}.")
    w(
        "Repetitions: "
        f"{res.get('reps', '')}. Median is the median of per-repetition medians. "
        "p95 is nearest-rank on the pooled samples (rank = ceil(0.95 * N)). "
        "Warm and cold here are process warm and process cold. "
        "Cold after reboot is unverified (owner procedure)."
    )
    daemon = res.get("daemon_sha256", "")
    w(f"Daemon binary sha256 `{daemon}`.\n")
    w("## Performance targets\n")
    w("| ID | Metric | Target | Phase | Median | p95 | Samples | Verdict | Conditions |")
    w("|---|---|---|---|---|---|---|---|---|")
    measured = res.get("metrics", {})
    unverified = res.get("unverified", {})
    for row in targets:
        pid = row["id"]
        item = measured.get(pid)
        if not item:
            why = unverified.get(pid, "not measured")
            w(f"| {pid} | {row['metric']} | {row['target']} | | | | | unverified | {why} |")
            continue
        lim = limit_of(row["target"])
        phases = item.get("phases") or {}
        if not phases:
            w(f"| {pid} | {row['metric']} | {row['target']} | | | | | unverified | {item.get('conditions', '')} |")
            continue
        for name, stats in phases.items():
            w(
                f"| {pid} | {row['metric']} | {row['target']} | {name} | {fmt(stats['median'], item.get('unit', 'ms'))} "
                f"| {fmt(stats['p95'], item.get('unit', 'ms'))} | {stats['samples']} | {judge(stats, lim)} | {item.get('conditions', '')} |"
            )
    w("\n## Benchmark suite B1–B12\n")
    w(
        "Defined in the research evaluation section (verified completion, latency, CPU/RAM, provider switch, "
        "recovery, persistence, permission enforcement, false DONE, offline, outbound destinations, parallel worktrees, "
        "adapter size and time to hello). Reference systems were not run."
    )
    w("")
    w("| ID | What was measured | Unit | Median | p95 | Samples | Knobler | OpenHands | Codex CLI | T3 Code |")
    w("|---|---|---|---|---|---|---|---|---|---|")
    for bid, item in sorted(res.get("benchmarks", {}).items(), key=lambda kv: int(re.sub(r"\D", "", kv[0]) or 0)):
        phases = item.get("phases") or {}
        if not phases:
            med = p95 = samples = ""
        elif len(phases) == 1:
            stats = next(iter(phases.values()))
            med = fmt(stats["median"], item.get("unit", "ms"))
            p95 = fmt(stats["p95"], item.get("unit", "ms"))
            samples = str(stats["samples"])
        else:
            bits = []
            for pname, st in phases.items():
                bits.append(
                    f"{pname} median {fmt(st['median'], item.get('unit', 'ms'))} p95 {fmt(st['p95'], item.get('unit', 'ms'))}"
                )
            med = "; ".join(bits)
            p95 = ""
            samples = str(sum(st["samples"] for st in phases.values()))
        w(
            f"| {bid} | {item.get('what', '')} | {item.get('unit', '')} | {med} | {p95} | {samples} "
            f"| {item.get('knobler', '')} | unverified | unverified | unverified |"
        )
    smoke = res.get("perf_smoke") or {}
    smoke_phases = smoke.get("phases") or {}
    if smoke_phases:
        w("\n## CI perf smoke (PERF-01)\n")
        unit = smoke.get("unit", "s")
        for name, st in smoke_phases.items():
            w(
                f"- `{name}`: median {fmt(st['median'], unit)} {unit}, p95 {fmt(st['p95'], unit)} {unit} "
                f"({st['samples']} samples; {smoke.get('conditions', '')})"
            )
    w("\n## Fixtures\n")
    for key, value in res.get("fixtures", {}).items():
        w(f"- {key}: `{value}`")
    off = res.get("offline", {})
    tool_failures = res.get("tool_failures") or {}
    lsof_err = tool_failures.get("lsof")
    conn_status = off.get("connection_list", "")
    non_loop_count = off.get("non_loopback_connection_count")
    lsof_unverified = bool(lsof_err) or non_loop_count is None or str(conn_status).startswith("unverified")
    w("\n## Offline connection list (CORE-07)\n")
    if lsof_unverified:
        detail = conn_status or lsof_err or "lsof did not run"
        w(
            f"Non-loopback sockets of knoblerd (`lsof -nP -a -p PID -i`), sampled during doctor, event delivery and journal load: "
            f"**unverified** ({detail})."
        )
    else:
        w(
            f"Non-loopback sockets of knoblerd (`lsof -nP -a -p PID -i`), sampled during doctor, event delivery and journal load: "
            f"**{non_loop_count}**."
        )
        if conn_status:
            w(f"Status: {conn_status}.")
        non_loop = off.get("non_loopback") or []
        if non_loop:
            w("\nNon-loopback sockets seen:\n")
            for row in non_loop:
                w(f"- `{row}`")
        loopback = off.get("loopback_examples") or off.get("sockets") or []
        loop_count = off.get("loopback_socket_count", len(loopback))
        if loopback:
            w(f"\nLoopback sockets seen ({loop_count} total, showing {len(loopback)}):\n")
            for row in loopback:
                w(f"- `{row}`")
        else:
            w("\nNo sockets were listed by lsof for those samples.")
    w(f"\nNetwork disabled at the OS: {off.get('network_disabled', 'unverified')}.")
    w(f"History after restart: {off.get('history', 'unverified')}.")
    w(f"Evidence file after restart: {off.get('evidence', 'unverified')}.")
    w(f"Local model: {off.get('local_model', 'unverified')}.")
    w("\n## Owner procedure (after T22)\n")
    w("1. Reboot. Run `python3 tests/bench/bench.py --out cold.json` before opening anything else, then run it again for warm. The rows above are process-cold and process-warm only.")
    w("2. iPhone P20–P23 on the T22 build, three repetitions, in-app timestamps, median and p95.")
    w("3. OpenHands, Codex CLI and T3 Code on the fixture hashes above, three repetitions, median and p95 per system. Do not invent the numbers.")
    w("4. T34 interactive measurements (keystroke-to-glyph, RTL caret, IME, clipboard, VoiceOver, cold load, memory) for P11 and P13–P16. P19 is the Mac live preview.")
    w("5. P10 and P32 use a real provider and are not run here (quota). P06, P07, P09, P12, P24–P30, P35 and P38–P40 have no exact target measurement entrypoint on this revision; the reason is in the table.")
    misses = []
    for row in targets:
        item = measured.get(row["id"])
        if not item:
            continue
        lim = limit_of(row["target"])
        for name, stats in (item.get("phases") or {}).items():
            if judge(stats, lim).startswith("MISS") or "MISS" in judge(stats, lim):
                misses.append(f"{row['id']} {name}: {judge(stats, lim)} (median {fmt(stats['median'], item.get('unit', 'ms'))}, limit {row['target']})")
    w("\n## Misses\n")
    if misses:
        w("These are defects. No ADR covers them.\n")
        for line in misses:
            w(f"- {line}")
    else:
        w("No measured target missed its median or the p95 rule. Unverified rows are not passes.")
    w("")
    return "\n".join(lines) + "\n"


def main():
    res = json.load(open(sys.argv[1], encoding="utf-8"))
    sys.stdout.write(render(res, sys.argv[2]))


if __name__ == "__main__":
    main()

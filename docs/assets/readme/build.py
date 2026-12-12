#!/usr/bin/env python3
"""Generates every KNOBLER brand and README SVG from one place (no dependencies).

GitHub renders SVG as an image, so there are no web fonts: type uses system font stacks.
Identity tokens live at the top of this file. Run: python3 docs/assets/readme/build.py
Add --png to also rasterise mark-512.png and social-preview.png (needs headless Chrome).
"""
import math
import os
import re
import subprocess
import sys
from xml.sax.saxutils import escape

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
OUT = HERE
BRAND = os.path.join(HERE, "..", "brand")

# ---- identity tokens -------------------------------------------------------
INK, SLATE, PAPER, MIST = "#0B0F14", "#121821", "#FFFFFF", "#EEF2F6"
LINE, LINE_D = "#D5DCE4", "#2A3441"
COBALT, VERIFIED, STOP = "#2D5BFF", "#12A150", "#E5484D"
MUTED, MUTED_D = "#5B6675", "#9AA6B5"
COBALT_T, VERIFIED_T, STOP_T = "#E8EEFF", "#E5F5EC", "#FCEAEB"  # flat tints of the three signal colours
LATIN = 'Inter, -apple-system, "Segoe UI", Helvetica, Arial, sans-serif'
HEBREW = '"Heebo", "Arial Hebrew", "Noto Sans Hebrew", Arial, sans-serif'
MONO = '"JetBrains Mono", "SF Mono", Menlo, monospace'

# kind -> (fill, stroke, title colour, sub colour, dash)
KINDS = {
    "neutral": (MIST, LINE, INK, MUTED, None),
    "plain": (PAPER, LINE, INK, MUTED, None),
    "blue": (COBALT_T, COBALT, INK, MUTED, None),
    "green": (VERIFIED_T, VERIFIED, INK, MUTED, None),
    "red": (STOP_T, STOP, INK, MUTED, None),
    "ink": (INK, INK, PAPER, MUTED_D, None),
    "planned": (PAPER, MUTED, INK, MUTED, "5 4"),
}
SIGNAL = {"blue": COBALT, "green": VERIFIED, "red": STOP}


def tw(s, size, k=0.56):
    return len(s) * size * k


# ---- the mark --------------------------------------------------------------
def mark_group(x, y, size, dark=False):
    """Precision dial: scale ring with a cobalt notch, a disk, and a K whose upper arm is the pointer."""
    body, glyph, tick = (PAPER, INK, MUTED_D) if dark else (INK, PAPER, MUTED)
    p = []
    for k in range(19):
        a = math.radians(-135 + 15 * k)
        major = k % 3 == 0
        if k == 11:
            r0, r1, col, sw = 50, 61, COBALT, 5
        else:
            r0, r1, col, sw = (51 if major else 55), 61, tick, 3
        p.append(f'<line x1="{64 + r0 * math.sin(a):.2f}" y1="{64 - r0 * math.cos(a):.2f}" '
                 f'x2="{64 + r1 * math.sin(a):.2f}" y2="{64 - r1 * math.cos(a):.2f}" '
                 f'stroke="{col}" stroke-width="{sw}" stroke-linecap="round"/>')
    p.append(f'<circle cx="64" cy="64" r="42" fill="{body}"/>')
    p.append(f'<path d="M47 43 V85 M47 67 L78 92" fill="none" stroke="{glyph}" stroke-width="7.5" '
             f'stroke-linecap="round" stroke-linejoin="round"/>')
    p.append(f'<path d="M47 67 L87 25" fill="none" stroke="{COBALT}" stroke-width="7.5" stroke-linecap="round"/>')
    return f'<g transform="translate({x} {y}) scale({size / 128:.5f})">' + "".join(p) + "</g>"


def write(path, text):
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def write_mark():
    svg = ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128" role="img" '
           'aria-label="KNOBLER mark"><title>KNOBLER mark</title>' + mark_group(0, 0, 128) + "</svg>\n")
    write(os.path.join(BRAND, "mark.svg"), svg)


# ---- diagram canvas --------------------------------------------------------
class Svg:
    def __init__(self, w, h, title, sub=None, dark=False, bare=False):
        self.w, self.h, self.dark = w, h, dark
        self.bg = INK if dark else PAPER
        self.fg = PAPER if dark else INK
        self.muted = MUTED_D if dark else MUTED
        self.line = LINE_D if dark else LINE
        self.parts = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
            f'role="img" aria-label="{escape(title)}" font-family=\'{LATIN}\'>',
            f"<title>{escape(title)}</title>",
            "<defs>"
            + "".join(
                f'<marker id="a-{n}" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="7" markerHeight="7" '
                f'orient="auto-start-reverse"><path d="M1 1 L9 5 L1 9" fill="none" stroke="{c}" stroke-width="1.6" '
                f'stroke-linecap="round" stroke-linejoin="round"/></marker>'
                for n, c in (("n", MUTED), ("b", COBALT), ("g", VERIFIED), ("r", STOP)))
            + "</defs>",
            f'<rect width="{w}" height="{h}" fill="{self.bg}"/>',
        ]
        if not bare:
            self.text(40, 58, title, size=26, weight=800)
            if sub:
                self.text(40, 86, sub, size=15, fill=self.muted)
            self.parts.append(mark_group(w - 40 - 34, 30, 34, dark))

    def raw(self, s):
        self.parts.append(s)

    def text(self, x, y, s, size=15, weight=400, fill=None, anchor="start", mono=False, rtl=False, spacing=None):
        fill = fill or self.fg
        extra = f' font-family=\'{MONO}\'' if mono else ""
        if rtl:
            extra = f' font-family=\'{HEBREW}\' direction="rtl" unicode-bidi="embed"'
        if spacing:
            extra += f' letter-spacing="{spacing}"'
        self.parts.append(
            f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{fill}" '
            f'text-anchor="{anchor}"{extra}>{escape(s)}</text>')

    def card(self, x, y, w, h, title, sub=None, kind="neutral", size=16, sub_size=13, mono=False):
        fill, stroke, tc, sc, dash = KINDS[kind]
        d = f' stroke-dasharray="{dash}"' if dash else ""
        self.parts.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{fill}" stroke="{stroke}" '
                          f'stroke-width="1.5"{d}/>')
        subs = sub if isinstance(sub, list) else ([sub] if sub else [])
        gap = sub_size + 5
        block = size + len(subs) * gap
        ty = y + (h - block) / 2 + size - 1
        self.text(x + w / 2, ty, title, size=size, weight=600, fill=tc, anchor="middle", mono=mono)
        for i, line in enumerate(subs):
            self.text(x + w / 2, ty + (i + 1) * gap, line, size=sub_size, fill=sc, anchor="middle")

    def group(self, x, y, w, h, label, kind="neutral"):
        stroke = SIGNAL.get(kind, self.line if kind == "neutral" else MUTED)
        self.parts.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="14" fill="none" stroke="{stroke}" '
                          f'stroke-width="1.5" stroke-dasharray="6 5"/>')
        self.text(x + 18, y + 26, label, size=13, weight=600, fill=SIGNAL.get(kind, self.muted))

    def pill(self, x, y, s, color=None, anchor="middle", size=12.5, filled=False, mono=False):
        """A small label on a line, with an opaque ground so it breaks the line cleanly."""
        w = tw(s, size, 0.6 if mono else 0.56) + 18
        x0 = x - w / 2 if anchor == "middle" else x
        c = color or MUTED
        self.parts.append(f'<rect x="{x0}" y="{y - 14}" width="{w}" height="21" rx="10.5" '
                          f'fill="{c if filled else self.bg}" stroke="{c}" stroke-width="1.2"/>')
        self.text(x0 + w / 2, y + 0.5, s, size=size, weight=600, fill=PAPER if filled else c, anchor="middle", mono=mono)
        return w

    def arrow(self, d, color=None, dashed=False, label=None, lx=None, ly=None):
        n = {"blue": "b", "green": "g", "red": "r"}.get(color, "n")
        c = SIGNAL.get(color, MUTED)
        dash = ' stroke-dasharray="6 5"' if dashed else ""
        if not d.startswith("M"):  # "x1 y1 x2 y2" shorthand
            x1, y1, x2, y2 = d.split()
            d = f"M {x1} {y1} L {x2} {y2}"
        self.parts.append(f'<path d="{d}" fill="none" stroke="{c}" stroke-width="1.75"{dash} '
                          f'stroke-linejoin="round" marker-end="url(#a-{n})"/>')
        if label:
            self.pill(lx, ly, label, c)

    def save(self, path):
        write(path, "\n".join(self.parts) + "\n</svg>\n")


def rd(name):
    return os.path.join(OUT, name)


# ---- ledger ----------------------------------------------------------------
def ledger():
    tasks = {}
    with open(os.path.join(ROOT, "IMPLEMENTATION_TODOS.md"), encoding="utf-8") as f:
        for line in f:
            m = re.match(r"- \[( |x)\] (\w+) \(([^)]*)\) (\S+) ", line)
            if m:
                tasks[m.group(2)] = (m.group(1) == "x", m.group(4))
    return tasks


# ---- README diagrams -------------------------------------------------------
def architecture():
    s = Svg(1200, 720, "Architecture", "Clients render events and send commands. The daemon owns all state.")
    s.card(40, 300, 130, 80, "Owner", ["goal in Hebrew"], "plain")
    s.group(220, 120, 210, 420, "Clients", "blue")
    for i, (t, sub) in enumerate((("Mac app", "SwiftUI, IDE, terminal"), ("iPhone", "approve, STOP, status"),
                                  ("Web client", "local browser"), ("kn CLI", "scripting, kn doctor"))):
        s.card(240, 152 + i * 92, 170, 76, t, sub, "blue")
    s.group(500, 120, 250, 500, "knoblerd, the daemon", "neutral")
    s.card(520, 156, 210, 66, "Manager", "plan, critique, budget")
    s.card(520, 244, 210, 66, "Policy", "approval bound to plan digest", sub_size=12)
    s.card(520, 332, 210, 66, "Engine", "dispatch, leases, outbox")
    s.card(520, 420, 210, 66, "Gate runner", "the only thing that sets DONE", "green", sub_size=12)
    s.card(520, 508, 210, 66, "Journal", "hash-chained SQLite", "ink")
    s.group(820, 120, 340, 280, "Confined execution", "green")
    s.card(840, 158, 300, 62, "OS sandbox", "Seatbelt per step, network off")
    s.card(840, 240, 300, 62, "Git worktree", "one per step")
    s.card(840, 322, 300, 62, "Merge queue", "recheck, then land")
    s.group(820, 430, 340, 190, "Model providers", "neutral")
    s.card(840, 462, 300, 48, "Ollama, local", "selectable today, loopback only", "blue", size=15, sub_size=12)
    s.card(840, 520, 300, 48, "Codex and Claude CLIs", "planned, not offered yet", "planned", size=15, sub_size=12)
    s.card(840, 578, 300, 30, "Sim provider and recorded replays", None, "plain", size=13)
    s.arrow("170 340 216 340")
    s.arrow("430 300 496 300", label="commands", lx=463, ly=290)
    s.arrow("496 380 430 380", label="events", lx=463, ly=370)
    s.pill(463, 330, "KCP", MUTED, mono=True)
    for y1, y2 in ((222, 244), (310, 332), (398, 420), (486, 508)):
        s.arrow(f"625 {y1} 625 {y2}")
    s.arrow("M 730 360 H 768 V 189 H 836")
    s.arrow("M 730 372 H 790 V 486 H 836")
    s.arrow("M 840 353 H 812 V 453 H 734", "green", label="candidate", lx=812, ly=420)
    s.text(40, 672, "Product runtime spends USD 0. No telemetry. Works offline.", size=14, weight=600, fill=MUTED)
    s.text(40, 696, "Phone pairing is mutual TLS with P-256 keys on the LAN.", size=14, fill=MUTED)
    s.save(rd("architecture.svg"))


def request_flow():
    s = Svg(1200, 990, "What happens to one request", "From a goal in Hebrew to a change that passed every gate.")
    steps = [
        ("blue", "Owner states a goal", "In the Mac app, the iPhone or the browser. Example:"),
        ("neutral", "The daemon proposes a plan", "Steps, write boundary, network, budget, and a digest of exactly this plan."),
        ("blue", "Owner approves", "The approval is bound to that digest. A changed plan needs a new approval."),
        ("blue", "The daemon asks before running model output", "The step will run what the model returns as a command. Allow?"),
        ("neutral", "The model receives a scoped brief", "Only the context the step needs. A local model stays on loopback."),
        ("neutral", "The change is applied in a sandbox", "Inside the step's own Git worktree. Writes outside its paths are refused."),
        ("green", "The gate runner verifies", "Tests, build, diff scope and an independent audit. No model can skip this."),
    ]
    y0 = 118
    s.raw(f'<line x1="64" y1="{y0 + 38}" x2="64" y2="{y0 + 38 + 96 * 6}" stroke="{LINE}" stroke-width="2"/>')
    for i, (kind, title, sub) in enumerate(steps):
        y = y0 + i * 96
        fill, stroke, _, sc, _ = KINDS[kind]
        s.raw(f'<rect x="110" y="{y}" width="1050" height="76" rx="10" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>')
        s.raw(f'<circle cx="64" cy="{y + 38}" r="19" fill="{INK}"/>')
        s.text(64, y + 44, str(i + 1), size=15, weight=800, fill=PAPER, anchor="middle")
        s.text(134, y + 33, title, size=17, weight=600)
        s.text(134, y + 57, sub, size=14, fill=MUTED)
        if i == 0:
            s.text(1138, y + 44, "שנה את הברכה והוסף בדיקה", size=18, weight=600, anchor="start", rtl=True)
            s.text(1138, y + 62, "example goal", size=11, fill=MUTED, anchor="end")
    y = y0 + 7 * 96
    s.arrow(f"380 {y - 22} 380 {y + 20}", "green")
    s.arrow(f"880 {y - 22} 880 {y + 20}", "red")
    s.card(130, y + 24, 500, 110, "Every gate passed", ["A receipt is stored and the merge queue", "lands the step on the integration branch."], "green", 18, 14)
    s.card(660, y + 24, 500, 110, "A gate failed", ["The evidence is kept, the owner gets a Hebrew", "error, and the integration branch is untouched."], "red", 18, 14)
    s.text(600, y + 172, "STOP works at any point. Partial work survives, and a resumed run completes each step exactly once.",
           size=14.5, fill=MUTED, anchor="middle")
    s.save(rd("request-flow.svg"))


def step_lifecycle():
    s = Svg(1200, 520, "The life of a step", "No client can set Done. A forged completion is refused.")
    xs = [40, 232, 424, 616, 808, 1000]
    names = [("Proposed", "plan shown", "neutral"), ("Approved", "this digest", "blue"), ("Queued", "waiting for an Ask", "blue"),
             ("Running", "in the sandbox", "blue"), ("Gating", "candidate commit", "neutral"), ("Done", "change landed", "green")]
    y = 180
    for x, (t, sub, kind) in zip(xs, names):
        s.card(x, y, 160, 76, t, sub, kind)
    for i, lab in enumerate(["approve", "ask", "answer", "commit", "PASS"]):
        g = lab == "PASS"
        s.arrow(f"{xs[i] + 160} {y + 38} {xs[i + 1] - 2} {y + 38}", "green" if g else None, label=lab,
                lx=xs[i] + 176, ly=y - 12)
    s.card(40, 350, 160, 70, "Rejected", "owner declines", "red")
    s.arrow(f"120 {y + 76} 120 346", "red", label="reject", lx=120, ly=300)
    s.card(616, 350, 160, 70, "Stopped", "work is kept", "neutral")
    s.arrow(f"660 {y + 76} 660 346", "red", label="STOP", lx=660, ly=304)
    s.arrow("736 350 736 260", label="resume", lx=736, ly=304)
    s.card(808, 350, 160, 70, "Failed", "nothing landed", "red")
    s.arrow(f"888 {y + 76} 888 346", "red", label="FAIL", lx=888, ly=304)
    s.text(40, 478, "Only the gate runner sets Done. Rejected, Stopped and Failed keep the worktree and the evidence.",
           size=14.5, fill=MUTED)
    s.save(rd("step-lifecycle.svg"))


def security_model():
    s = Svg(1200, 690, "Security model", "Five layers. Enforcement is code at the execution boundary, checked by an external probe.")
    layers = [
        ("neutral", "1", "Intent", ["Approval is bound to the plan digest, project,", "capabilities, budget and expiry."]),
        ("green", "2", "Execution boundary", ["An OS sandbox (Seatbelt) per step. Write roots are the step's paths.", "Network off unless granted. Credential and host guards."]),
        ("green", "3", "Verification", ["Deterministic gates. An auditor independent of the implementer.", "The merge queue rechecks on the fresh base."]),
        ("neutral", "4", "Record", ["A hash-chained journal. A receipt per dispatch with the provider ID.", "An evidence file for every gate run."]),
        ("blue", "5", "Remote control", ["The phone pairs over mutual TLS with P-256 keys on the LAN. Commands are", "signed and sequenced, replays are refused, and a revoke cuts a device off at once."]),
    ]
    y = 112
    for kind, n, title, lines in layers:
        fill, stroke, _, _, _ = KINDS[kind]
        s.raw(f'<rect x="40" y="{y}" width="1120" height="92" rx="10" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>')
        s.raw(f'<circle cx="88" cy="{y + 46}" r="22" fill="none" stroke="{stroke if kind != "neutral" else INK}" stroke-width="2"/>')
        s.text(88, y + 53, n, size=19, weight=800, anchor="middle")
        s.text(136, y + 53, title, size=19, weight=800)
        for i, line in enumerate(lines):
            s.text(430, y + 40 + i * 24, line, size=14.5)
        if n != "5":
            s.arrow(f"88 {y + 70} 88 {y + 112}")
        y += 112
    s.save(rd("security-model.svg"))


def build_method():
    s = Svg(1200, 610, "Built by agents, under the same rules",
            "One task, one worktree, one sandboxed session, and a reviewer on a different model.")
    y = 150
    s.card(40, y, 170, 90, "Ledger", ["the task list", "and its state"], "neutral")
    s.card(262, y, 170, 90, "Supervisor", ["code, not a model;", "dispatches ready tasks"], "ink", sub_size=12)
    s.card(484, y, 170, 90, "Implementer", ["agent, model A,", "writes evidence"], "blue")
    s.card(706, y, 170, 90, "Checks", ["local CI and", "diff scope"], "neutral")
    s.card(928, y, 232, 90, "Reviewer", ["a different model", "reruns everything"], "blue")
    for x1, x2 in ((210, 260), (432, 482), (654, 704), (876, 926)):
        s.arrow(f"{x1} {y + 45} {x2} {y + 45}")
    s.card(928, 400, 232, 90, "Merge", ["to main, and", "tick the ledger"], "green")
    s.arrow(f"1100 {y + 90} 1100 398", "green", label="PASS", lx=1100, ly=320)
    s.card(560, 400, 280, 90, "Lead", ["runs what a sandbox cannot:", "SwiftPM, devices, live sandbox"], "neutral", sub_size=12.5)
    s.arrow(f"M 990 {y + 90} C 990 330, 740 330, 720 398", label="BLOCKED", lx=860, ly=335)
    s.arrow(f"M 1040 {y} C 1040 98, 569 98, 569 {y - 3}", "red", label="FAIL", lx=800, ly=108)
    s.arrow("M 928 470 C 700 580, 125 580, 125 246", "green", label="ticked: done", lx=441, ly=546)
    s.arrow("M 560 450 C 400 450, 190 410, 170 246", dashed=True, label="finding becomes a task", lx=330, ly=410)
    s.save(rd("build-method.svg"))


def status():
    tasks = ledger()
    total = len(tasks)
    done = sum(1 for d, _ in tasks.values() if d)
    gates = sum(1 for t, (d, _) in tasks.items() if not d and re.fullmatch(r"G\d+", t))
    ios = sum(1 for t, (d, a) in tasks.items() if not d and a == "apple-ios")
    other = total - done - gates - ios
    s = Svg(1200, 300, "Where things stand", f"{done} of {total} tasks merged and verified")
    parts = [("Merged and verified", done, VERIFIED), ("Phase exit gates", gates, COBALT),
             ("iPhone, blocked or deferred", ios, MUTED), ("Owner card, delivery, fixes", other, STOP)]
    x, y, w, h = 40, 112, 1120, 46
    s.raw(f'<clipPath id="bar"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="8"/></clipPath>')
    cx = x
    for _, n, c in parts:
        seg = w * n / total
        s.raw(f'<rect x="{cx:.2f}" y="{y}" width="{seg + 0.6:.2f}" height="{h}" fill="{c}" clip-path="url(#bar)"/>')
        cx += seg
    s.text(x + 18, y + 30, f"{done} merged, {round(100 * done / total)}%", size=18, weight=800, fill=PAPER)
    lx = 40
    for name, n, c in parts:
        s.raw(f'<rect x="{lx}" y="198" width="16" height="16" rx="3" fill="{c}"/>')
        s.text(lx + 26, 212, name, size=15, weight=600)
        s.text(lx + 26, 236, f"{n} tasks", size=14, fill=MUTED)
        lx += 285
    s.save(rd("status.svg"))


# ---- new diagrams ----------------------------------------------------------
def orchestration():
    s = Svg(1200, 720, "Orchestration", "A manager splits the goal into steps. Specialists work in parallel, each confined. Nothing lands unchecked.")
    s.card(40, 300, 170, 100, "Manager", ["plans, routes,", "keeps the budget"], "ink")
    s.card(250, 300, 170, 100, "Plan", ["steps, write paths,", "network, digest"], "blue")
    s.arrow("210 350 246 350")
    s.pill(335, 280, "owner approves", COBALT)
    steps = [("Step 1", "interface", "write: src/ui/**"), ("Step 2", "logic", "write: src/core/**"),
             ("Step 3", "tests", "write: tests/**")]
    for i, (a, b, w) in enumerate(steps):
        y = 126 + i * 170
        s.group(470, y, 340, 150, f"Own worktree and branch: {a.lower()}", "green")
        s.card(490, y + 38, 300, 52, f"Specialist agent, {b}", None, "plain", size=15)
        s.pill(490, y + 118, w, INK, anchor="start", mono=True, size=12)
        s.pill(490 + tw(w, 12, 0.6) + 18 + 10, y + 118, "network: off", MUTED, anchor="start", mono=True, size=12)
        s.arrow(f"M 420 350 H 445 V {y + 64} H 466")
        s.arrow(f"M 810 {y + 64} H 835 V 205 H 856")
    s.text(470, 650, "Illustrative plan with three parallel steps.", size=13, fill=MUTED)
    s.card(860, 150, 300, 110, "Merge queue", ["each candidate is rechecked on the", "fresh integration branch"], "neutral")
    s.card(860, 320, 300, 110, "Independent review", ["an auditor that is not the", "implementer reruns the checks"], "blue")
    s.card(860, 490, 300, 110, "Integration branch", ["a step lands only after", "every gate passed"], "green")
    s.arrow("1010 260 1010 318")
    s.arrow("1010 430 1010 488", "green")
    s.save(rd("orchestration.svg"))


def verification():
    s = Svg(1200, 540, "Verification", "A model saying it is done is a claim. Only deterministic gates produce a result.")
    s.card(40, 215, 170, 100, "Candidate", ["a commit in the", "step's worktree"], "neutral")
    s.arrow("210 265 256 265")
    s.group(260, 130, 680, 280, "Gates run by code, not by a model", "neutral")
    gates = [("Build", ["compiles clean", "from the commit"]), ("Tests", ["the step's acceptance", "commands, rerun"]),
             ("Diff scope", ["only the step's", "paths changed"]), ("Independent audit", ["an auditor that is", "not the implementer"])]
    for i, (t, sub) in enumerate(gates):
        s.card(280 + i * 165, 170, 150, 120, t, sub, "plain", size=15, sub_size=12.5)
    s.card(280, 322, 640, 62, "Gate runner", "the only writer of DONE. A forged completion from a client is refused.", "ink", size=17, sub_size=13)
    s.card(980, 160, 180, 110, "Done", ["receipt stored,", "merge queue lands it"], "green")
    s.card(980, 300, 180, 110, "Failed", ["evidence kept,", "branch untouched"], "red")
    s.arrow("M 940 215 H 976", "green")
    s.arrow("M 940 355 H 976", "red")
    s.text(40, 470, "Deterministic first: build, tests and scope are mechanical, so no reviewer tokens are spent on a candidate that fails them.",
           size=14.5, fill=MUTED)
    s.text(40, 496, "Every gate run leaves an evidence file. Anything not run is recorded as unverified, never as passed.", size=14.5, fill=MUTED)
    s.save(rd("verification.svg"))


def memory():
    s = Svg(1200, 800, "Journal, checkpoints and memory", "Everything the daemon does is recorded once, in order, and can be replayed, rewound or forked.")
    s.group(40, 112, 1120, 260, "Journal: append-only, hash-chained events in SQLite", "neutral")
    for i in range(5):
        x = 70 + i * 215
        boundary = i in (2, 4)
        s.card(x, 160, 170, 74, f"seq {41 + i}", f"prev_hash of seq {40 + i}", "ink" if i == 4 else "plain", size=16, sub_size=12.5, mono=True)
        if i:
            s.arrow(f"{x} 197 {x - 43} 197")
        if boundary:
            s.pill(x + 85, 262, "step boundary", COBALT, size=12)
            s.card(x, 278, 170, 40, "checkpoint", None, "blue", size=14)
    s.arrow("M 285 342 H 1130", "blue", label="replay: subscribe from_seq = 42, state rebuilt", lx=700, ly=342)
    s.text(70, 358, "State change and event commit in one transaction.", size=12.5, fill=MUTED)
    s.group(40, 392, 1120, 190, "Checkpoints: hidden Git refs, one per step boundary, tied to the journal sequence", "blue")
    s.card(70, 438, 330, 112, "Rewind", ["run.rewind(step) returns the run", "to the snapshot of that step"], "plain", mono=False)
    s.card(435, 438, 330, 112, "Fork", ["run.fork(step, changes) starts a new run", "in a new worktree: another instruction,", "provider or model"], "plain")
    s.card(800, 438, 330, 112, "Nothing is deleted", ["the original run, its worktree", "snapshot and its evidence stay"], "green")
    s.group(40, 602, 1120, 150, "Memory: scoped, with provenance", "neutral")
    s.card(70, 646, 330, 84, "Scoped and sourced", ["each entry keeps its source, date,", "permissions and correction history"], "plain")
    s.card(435, 646, 330, 84, "Quarantine", ["writes derived from untrusted", "sources wait until validated"], "plain")
    s.card(800, 646, 330, 84, "Hebrew-aware search", ["full-text search over normalized", "Hebrew, with the original text kept"], "plain")
    s.text(40, 780, "Memory is part of the verified export and restore (T46). Names of commands are from docs/CONTRACTS.md.", size=13, fill=MUTED)
    s.save(rd("memory.svg"))


def recovery():
    t129 = ledger().get("T129", (False, ""))[0]
    s = Svg(1200, 640, "Recovery", "Stopping loses nothing. A backup is only trusted after a verified restore.")
    s.group(40, 112, 1120, 150, "Interrupted run", "neutral")
    lane = [("Running", "a step is in flight", "blue"), ("STOP", "owner or crash", "red"),
            ("Partial work kept", ["worktree, journal and", "evidence are preserved"], "neutral"),
            ("Resume", "from the last confirmed state", "blue"), ("Done once", ["each step completes", "exactly once"], "green")]
    for i, (t, sub, kind) in enumerate(lane):
        x = 60 + i * 224
        s.card(x, 150, 184, 88, t, sub, kind, sub_size=12.5)
        if i:
            s.arrow(f"{x - 40} 194 {x - 2} 194", "red" if i == 1 else None)
    s.group(40, 292, 1120, 270, "Backup and verified restore", "neutral")
    cmds = [("kn export create", ["the daemon writes", "a versioned export"], "plain", True),
            ("Export", ["manifest and checksum,", "lists what to re-pair,", "no credentials"], "neutral", False),
            ("kn export restore", ["into an empty private", "root; a non-empty root or", "a corrupt export is refused"], "plain", True),
            ("Verify", ["record counts, hashes,", "readable Hebrew history"], "neutral", False),
            ("Side daemon", ["started on the restored", "root and checked; the", "old root is untouched"], "blue", False),
            ("Switch", ["only after validation;", "then re-pair devices"], "green", False)]
    for i, (t, sub, kind, mono) in enumerate(cmds):
        x = 60 + i * 186
        s.card(x, 338, 150, 130, t, sub, kind, size=13.5 if mono else 16, sub_size=12, mono=mono)
        if i:
            s.arrow(f"{x - 36} 403 {x - 2} 403")
    note = ("The store-level export and restore are merged and tested (T12, T46). The kn export commands that reach them "
            + ("are task T129, in progress." if not t129 else "are merged (T129)."))
    s.text(60, 508, note, size=13.5, fill=MUTED)
    s.text(60, 532, "Recovery steps count as verified only when the owning task records a replay. See docs/RECOVERY.md.", size=13.5, fill=MUTED)
    s.text(40, 600, "Keep the existing root until the restored copy passes validation.", size=14.5, weight=600, fill=INK)
    s.save(rd("recovery.svg"))


# ---- brand: wordmark, banner, social ---------------------------------------
def wordmark(dark):
    w, h = 560, 160
    bg, fg = (INK, PAPER) if dark else (PAPER, INK)
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" '
             f'aria-label="KNOBLER" font-family=\'{LATIN}\'><title>KNOBLER</title>',
             f'<rect width="{w}" height="{h}" fill="{bg}"/>', mark_group(40, 32, 96, dark),
             f'<text x="164" y="104" font-size="62" font-weight="800" fill="{fg}" letter-spacing="3">KNOBLER</text></svg>\n']
    write(os.path.join(BRAND, "wordmark-dark.svg" if dark else "wordmark.svg"), "".join(parts))


def stage_glyph(kind, cx, cy, dark):
    ring = LINE_D if dark else LINE
    face = SLATE if dark else MIST
    fg = PAPER if dark else INK
    g = [f'<circle cx="{cx}" cy="{cy}" r="28" fill="{face}" stroke="{ring}" stroke-width="1.75"/>']
    if kind == "plan":
        for dy, ww in ((-9, 20), (0, 14), (9, 18)):
            g.append(f'<line x1="{cx - 10}" y1="{cy + dy}" x2="{cx - 10 + ww}" y2="{cy + dy}" stroke="{COBALT}" stroke-width="3" stroke-linecap="round"/>')
    elif kind == "sandbox":
        g.append(f'<rect x="{cx - 13}" y="{cy - 13}" width="26" height="26" rx="4" fill="none" stroke="{fg}" stroke-width="2" stroke-dasharray="4 3"/>')
        g.append(f'<circle cx="{cx}" cy="{cy}" r="4" fill="{COBALT}"/>')
    elif kind == "gates":
        g.append(f'<path d="M{cx - 15} {cy - 13} V{cy + 13} M{cx + 15} {cy - 13} V{cy + 13}" stroke="{fg}" stroke-width="2.2" stroke-linecap="round"/>')
        g.append(f'<path d="M{cx - 7} {cy + 1} L{cx - 2} {cy + 7} L{cx + 8} {cy - 6}" fill="none" stroke="{VERIFIED}" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>')
    else:
        g.append(f'<path d="M{cx - 14} {cy - 10} L{cx - 3} {cy} L{cx - 14} {cy + 10} M{cx - 3} {cy} H{cx + 6}" fill="none" stroke="{fg}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>')
        g.append(f'<circle cx="{cx + 11}" cy="{cy}" r="5.5" fill="{VERIFIED}"/>')
    return "".join(g)


STAGES = [("plan", "Plan", "digest-bound approval", "approved plan"),
          ("sandbox", "Sandbox", "Seatbelt, network off", "network off"),
          ("gates", "Gates", "build, tests, scope, audit", "all gates pass"),
          ("land", "Land", "merge queue rechecks", "queue rechecks")]
TAGLINE = "The sovereign engineering environment for AI agents"
HE_TAG = "סביבת הנדסה ריבונית לסוכני קוד"


def pipeline(p, x0, y, pitch, dark, long_sub=True, size=22):
    fg = PAPER if dark else INK
    mu = MUTED_D if dark else MUTED
    for i, (kind, name, sub, short) in enumerate(STAGES):
        x = x0 + i * pitch
        cx = x + 28
        p.append(stage_glyph(kind, cx, y, dark))
        p.append(f'<text x="{x + 70}" y="{y - 2}" font-size="{size}" font-weight="600" fill="{fg}">{name}</text>')
        p.append(f'<text x="{x + 70}" y="{y + 24}" font-size="15" fill="{mu}">{escape(sub if long_sub else short)}</text>')
        if i < 3:
            ax = x + pitch - 34
            p.append(f'<path d="M {ax - 40} {y} H {ax}" stroke="{COBALT}" stroke-width="1.75" fill="none" marker-end="url(#a-b)"/>')


def banner(dark):
    w, h = 1600, 520
    bg = INK if dark else PAPER
    fg = PAPER if dark else INK
    mu = MUTED_D if dark else MUTED
    ln = LINE_D if dark else LINE
    p = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" '
         f'aria-label="KNOBLER, {TAGLINE}" font-family=\'{LATIN}\'><title>KNOBLER</title>',
         '<defs><radialGradient id="glow" cx="50%" cy="50%" r="50%">'
         f'<stop offset="0" stop-color="{COBALT}" stop-opacity="{0.30 if dark else 0.12}"/>'
         f'<stop offset="1" stop-color="{COBALT}" stop-opacity="0"/></radialGradient>'
         f'<marker id="a-b" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="7" markerHeight="7" orient="auto">'
         f'<path d="M1 1 L9 5 L1 9" fill="none" stroke="{COBALT}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></marker></defs>',
         f'<rect width="{w}" height="{h}" fill="{bg}"/>',
         '<circle cx="185" cy="165" r="230" fill="url(#glow)"/>',
         mark_group(100, 70, 170, dark),
         f'<text x="318" y="152" font-size="100" font-weight="800" fill="{fg}" letter-spacing="5">KNOBLER</text>',
         f'<text x="322" y="204" font-size="30" fill="{fg}">{TAGLINE}</text>',
         f'<text x="322" y="248" font-size="27" font-weight="600" fill="{mu}" font-family=\'{HEBREW}\' direction="rtl" '
         f'unicode-bidi="embed" text-anchor="end" >{HE_TAG}</text>',
         f'<line x1="100" y1="312" x2="1500" y2="312" stroke="{ln}" stroke-width="1.5"/>',
         f'<text x="100" y="352" font-size="14" font-weight="600" fill="{mu}" letter-spacing="1">How a change travels</text>']
    pipeline(p, 100, 424, 370, dark)
    p.append("</svg>\n")
    write(os.path.join(BRAND, "banner-dark.svg" if dark else "banner.svg"), "\n".join(p))


def social():
    w, h = 1280, 640
    p = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" '
         f'aria-label="KNOBLER" font-family=\'{LATIN}\'><title>KNOBLER</title>',
         f'<defs><marker id="a-b" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="7" markerHeight="7" orient="auto">'
         f'<path d="M1 1 L9 5 L1 9" fill="none" stroke="{COBALT}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></marker></defs>',
         f'<rect width="{w}" height="{h}" fill="{INK}"/>',
         mark_group(100, 100, 220, True),
         f'<text x="372" y="214" font-size="104" font-weight="800" fill="{PAPER}" letter-spacing="5">KNOBLER</text>',
         f'<text x="376" y="268" font-size="30" fill="{PAPER}">{TAGLINE}</text>',
         f'<text x="376" y="312" font-size="27" font-weight="600" fill="{MUTED_D}" font-family=\'{HEBREW}\' direction="rtl" '
         f'unicode-bidi="embed" text-anchor="end">{HE_TAG}</text>',
         f'<line x1="100" y1="400" x2="1180" y2="400" stroke="{LINE_D}" stroke-width="1.5"/>']
    pipeline(p, 100, 484, 290, True, long_sub=False, size=21)
    p.append(f'<text x="100" y="590" font-size="15" fill="{MUTED_D}">Local-first. Hebrew-first. USD 0 product runtime. No telemetry. Works offline.</text>')
    p.append("</svg>\n")
    write(os.path.join(BRAND, "social-preview.svg"), "\n".join(p))


def chrome_png(svg, png, w, h, scale=1, transparent=False):
    chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    cmd = [chrome, "--headless", "--disable-gpu", "--hide-scrollbars", f"--screenshot={png}",
           f"--window-size={w},{h}", f"--force-device-scale-factor={scale}"]
    if transparent:
        cmd.append("--default-background-color=00000000")
    subprocess.run(cmd + ["file://" + svg], check=True, capture_output=True)


if __name__ == "__main__":
    os.makedirs(BRAND, exist_ok=True)
    write_mark()
    wordmark(False)
    wordmark(True)
    banner(False)
    banner(True)
    social()
    for draw in (architecture, request_flow, step_lifecycle, security_model, build_method, status,
                 orchestration, verification, memory, recovery):
        draw()
    if "--png" in sys.argv:
        subprocess.run(["rsvg-convert", "-w", "512", "-h", "512", os.path.join(BRAND, "mark.svg"),
                        "-o", os.path.join(BRAND, "mark-512.png")], check=True)
        chrome_png(os.path.abspath(os.path.join(BRAND, "social-preview.svg")),
                   os.path.join(BRAND, "social-preview.png"), 1280, 640)
        os.remove(os.path.join(BRAND, "social-preview.svg"))
    print("wrote brand and readme SVGs")

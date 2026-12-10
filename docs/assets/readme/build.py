#!/usr/bin/env python3
"""Draws the README diagrams as SVG files (no dependencies).

GitHub's mobile app shows Mermaid blocks as source text, so the README uses images.
Run: python3 docs/assets/readme/build.py
"""
import os
from xml.sax.saxutils import escape

OUT = os.path.dirname(os.path.abspath(__file__))
FONT = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"

INK = "#0f1b33"
MUTED = "#5b6b88"
LINE = "#8794ab"
PALETTE = {
    "blue": ("#eaf2ff", "#2f6fde"),
    "violet": ("#f1ecff", "#7a5bd6"),
    "green": ("#e6f6ec", "#1f9d55"),
    "amber": ("#fff4d6", "#c98a00"),
    "red": ("#ffe9e7", "#d1453b"),
    "slate": ("#f1f4f9", "#7c8aa5"),
    "teal": ("#e2f6f5", "#12908a"),
}


class Svg:
    def __init__(self, w, h, title):
        self.w, self.h = w, h
        self.parts = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
            f'role="img" aria-label="{escape(title)}" font-family="{FONT}">',
            f"<title>{escape(title)}</title>",
            "<defs>"
            f'<marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" '
            f'orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="{LINE}"/></marker>'
            '<marker id="arrow-red" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" '
            'orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="#d1453b"/></marker>'
            '<marker id="arrow-green" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" '
            'orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="#1f9d55"/></marker>'
            '<filter id="shadow" x="-10%" y="-10%" width="120%" height="140%">'
            '<feDropShadow dx="0" dy="2" stdDeviation="3" flood-color="#0f1b33" flood-opacity="0.10"/></filter>'
            "</defs>",
            f'<rect x="1" y="1" width="{w - 2}" height="{h - 2}" rx="18" fill="#ffffff" stroke="#d8dee9"/>',
        ]

    def text(self, x, y, s, size=15, weight=400, fill=INK, anchor="middle", font=None, direction=None):
        extra = f' font-family="{font}"' if font else ""
        if direction:
            extra += f' direction="{direction}" unicode-bidi="plaintext"'
        self.parts.append(
            f'<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}" fill="{fill}" '
            f'text-anchor="{anchor}"{extra}>{escape(s)}</text>'
        )

    def heading(self, s, sub=None):
        self.text(40, 52, s, size=24, weight=700, anchor="start")
        if sub:
            self.text(40, 78, sub, size=15, fill=MUTED, anchor="start")

    def box(self, x, y, w, h, title, sub=None, color="blue", size=16, sub_size=13):
        fill, stroke = PALETTE[color]
        self.parts.append(
            f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="{fill}" stroke="{stroke}" '
            f'stroke-width="1.5" filter="url(#shadow)"/>'
        )
        subs = sub if isinstance(sub, list) else ([sub] if sub else [])
        block = size + len(subs) * (sub_size + 5)
        ty = y + (h - block) / 2 + size - 2
        self.text(x + w / 2, ty, title, size=size, weight=650)
        for i, line in enumerate(subs):
            self.text(x + w / 2, ty + (i + 1) * (sub_size + 5), line, size=sub_size, fill=MUTED)

    def group(self, x, y, w, h, label, color="slate"):
        _, stroke = PALETTE[color]
        self.parts.append(
            f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="16" fill="#fafbfd" stroke="{stroke}" '
            f'stroke-width="1.2" stroke-dasharray="6 5"/>'
        )
        self.text(x + 16, y + 24, label.upper(), size=12, weight=700, fill=stroke, anchor="start")

    def arrow(self, x1, y1, x2, y2, label=None, color=None, dashed=False, lx=None, ly=None, both=False):
        stroke = {"red": "#d1453b", "green": "#1f9d55"}.get(color, LINE)
        marker = {"red": "arrow-red", "green": "arrow-green"}.get(color, "arrow")
        dash = ' stroke-dasharray="6 5"' if dashed else ""
        start = f' marker-start="url(#{marker})"' if both else ""
        self.parts.append(
            f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{stroke}" stroke-width="2"{dash} '
            f'marker-end="url(#{marker})"{start}/>'
        )
        if label:
            self.label(lx if lx is not None else (x1 + x2) / 2, ly if ly is not None else (y1 + y2) / 2 - 8, label, stroke)

    def path(self, d, label=None, lx=0, ly=0, color=None, dashed=False):
        stroke = {"red": "#d1453b", "green": "#1f9d55"}.get(color, LINE)
        marker = {"red": "arrow-red", "green": "arrow-green"}.get(color, "arrow")
        dash = ' stroke-dasharray="6 5"' if dashed else ""
        self.parts.append(
            f'<path d="{d}" fill="none" stroke="{stroke}" stroke-width="2"{dash} marker-end="url(#{marker})"/>'
        )
        if label:
            self.label(lx, ly, label, stroke)

    def label(self, x, y, s, color=MUTED):
        w = len(s) * 7.1 + 16
        self.parts.append(f'<rect x="{x - w / 2}" y="{y - 14}" width="{w}" height="20" rx="10" fill="#ffffff"/>')
        self.text(x, y, s, size=12.5, weight=600, fill=color if color != LINE else MUTED)

    def circle(self, x, y, r, s, color="blue"):
        _, stroke = PALETTE[color]
        self.parts.append(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{stroke}"/>')
        self.text(x, y + 5.5, s, size=15, weight=700, fill="#ffffff")

    def save(self, name):
        self.parts.append("</svg>")
        with open(os.path.join(OUT, name), "w", encoding="utf-8") as f:
            f.write("\n".join(self.parts) + "\n")


def architecture():
    s = Svg(1200, 640, "KNOBLER architecture")
    s.heading("Architecture", "Clients render events and send commands. The daemon owns all state.")

    s.box(40, 300, 130, 80, "Owner", "goal in Hebrew", "amber")

    s.group(220, 120, 210, 440, "Clients", "blue")
    s.box(240, 160, 170, 96, "Mac app", ["SwiftUI, IDE,", "terminal"], "blue")
    s.box(240, 292, 170, 96, "iPhone", ["approve, STOP,", "status"], "blue")
    s.box(240, 424, 170, 96, "Web client", ["local browser"], "blue")

    s.group(500, 120, 250, 490, "knoblerd, the daemon", "violet")
    s.box(520, 156, 210, 66, "Manager", "plan, critique, budget", "violet")
    s.box(520, 244, 210, 66, "Policy", "approval bound to plan digest", "violet", sub_size=12)
    s.box(520, 332, 210, 66, "Engine", "dispatch, leases, outbox", "violet")
    s.box(520, 420, 210, 66, "Gate runner", "the only thing that sets DONE", "green", sub_size=12)
    s.box(520, 520, 210, 66, "Journal", "hash-chained SQLite", "slate")

    s.group(820, 120, 340, 280, "Confined execution", "teal")
    s.box(840, 158, 300, 62, "OS sandbox", "write roots set, network off", "teal")
    s.box(840, 240, 300, 62, "Git worktree", "one per step", "teal")
    s.box(840, 322, 300, 62, "Merge queue", "recheck, then land", "teal")

    s.group(820, 430, 340, 180, "Provider adapters", "amber")
    s.box(840, 466, 300, 56, "Ollama", "local model, loopback only", "amber")
    s.box(840, 536, 300, 56, "Official agent CLIs", "under the owner's login", "amber")

    s.arrow(170, 340, 216, 340)
    s.arrow(430, 300, 496, 300, "commands", ly=288)
    s.arrow(496, 380, 430, 380, "events", ly=368)
    for y1, y2 in ((222, 244), (310, 332), (486, 520)):
        s.arrow(625, y1, 625, y2)
    s.arrow(730, 365, 836, 200)
    s.arrow(990, 220, 990, 240)
    s.arrow(990, 302, 990, 322)
    s.path("M 840 271 C 790 271, 790 453, 734 453", "candidate", 786, 420)
    s.path("M 730 380 C 780 400, 780 494, 836 494")
    s.save("architecture.svg")


def request_flow():
    s = Svg(1200, 990, "What happens to one request")
    s.heading("What happens to one request", "From a goal in Hebrew to a change that passed every gate.")
    steps = [
        ("blue", "Owner states a goal", 'In the Mac app, the iPhone or the browser:  "שנה את הברכה והוסף בדיקה"'),
        ("violet", "The daemon proposes a plan", "Steps, write boundary, network, budget, and a digest of exactly this plan."),
        ("amber", "Owner approves", "The approval is bound to that digest. A changed plan needs a new approval."),
        ("amber", "The daemon asks before running model output", "The step will run what the model returns as a command. Allow?"),
        ("violet", "The model receives a scoped brief", "Only the context the step needs. A local model stays on loopback."),
        ("teal", "The change is applied in a sandbox", "Inside the step's own Git worktree. Writes outside its paths are refused."),
        ("green", "The gate runner verifies", "Tests, build, diff scope and an independent audit. No model can skip this."),
    ]
    y = 118
    for i, (color, title, sub) in enumerate(steps, 1):
        fill, stroke = PALETTE[color]
        s.parts.append(
            f'<rect x="110" y="{y}" width="1050" height="76" rx="14" fill="{fill}" stroke="{stroke}" '
            f'stroke-width="1.5" filter="url(#shadow)"/>'
        )
        s.circle(64, y + 38, 20, str(i), color)
        s.text(134, y + 32, title, size=17, weight=650, anchor="start")
        s.text(134, y + 56, sub, size=14, fill=MUTED, anchor="start")
        if i < len(steps):
            s.arrow(64, y + 60, 64, y + 76)
        y += 96

    s.arrow(380, y - 20, 380, y + 20, color="green")
    s.arrow(880, y - 20, 880, y + 20, color="red")
    s.box(130, y + 24, 500, 110, "Every gate passed", ["A receipt is stored and the merge queue", "lands the step on the integration branch."], "green", size=18, sub_size=14)
    s.box(660, y + 24, 500, 110, "A gate failed", ["The evidence is kept, the owner gets a Hebrew", "error, and the integration branch is untouched."], "red", size=18, sub_size=14)
    s.text(600, y + 172, "STOP works at any point. Partial work survives, and a resumed run completes each step exactly once.",
           size=14.5, fill=MUTED)
    s.save("request-flow.svg")


def step_lifecycle():
    s = Svg(1200, 470, "The life of a step")
    s.heading("The life of a step", "No client can set Done. A forged completion is refused.")
    xs = [40, 232, 424, 616, 808, 1000]
    names = [("Proposed", "plan shown", "slate"), ("Approved", "this digest", "amber"), ("Queued", "waiting for an Ask", "amber"),
             ("Running", "in the sandbox", "blue"), ("Gating", "candidate commit", "violet"), ("Done", "change landed", "green")]
    y = 180
    for x, (title, sub, color) in zip(xs, names):
        s.box(x, y, 160, 76, title, sub, color)
    labels = ["approve", "ask", "answer", "commit", "PASS"]
    for i, lab in enumerate(labels):
        s.arrow(xs[i] + 160, y + 38, xs[i + 1] - 4, y + 38, lab, ly=y - 10, color="green" if lab == "PASS" else None)

    s.box(40, 340, 160, 70, "Rejected", "owner declines", "red")
    s.arrow(120, y + 76, 120, 336, "reject", lx=160, ly=300)

    s.box(616, 340, 160, 70, "Stopped", "work is kept", "slate")
    s.arrow(660, y + 76, 660, 336, "STOP", lx=624, ly=304)
    s.arrow(736, 336, 736, y + 80, "resume", lx=786, ly=304)

    s.box(808, 340, 160, 70, "Failed", "nothing landed", "red")
    s.arrow(888, y + 76, 888, 336, "FAIL", lx=928, ly=304, color="red")
    s.save("step-lifecycle.svg")


def security_model():
    s = Svg(1200, 690, "Security model")
    s.heading("Security model", "Five layers. Enforcement is code at the execution boundary, checked by an external probe.")
    layers = [
        ("amber", "1", "Intent", ["Approval is bound to the plan digest, project,", "capabilities, budget and expiry."]),
        ("teal", "2", "Execution boundary", ["An OS sandbox per step. Write roots are the step's paths.", "Network off unless granted. Credential and host guards."]),
        ("green", "3", "Verification", ["Deterministic gates. An auditor independent of the implementer.", "The merge queue rechecks on the fresh base."]),
        ("violet", "4", "Record", ["A hash-chained journal. A receipt per dispatch with the provider ID.", "An evidence file for every gate run."]),
        ("blue", "5", "Remote control", ["The phone pairs over mutual TLS with P-256 keys. Commands are signed", "and sequenced, replays are refused, and a revoke cuts a device off at once."]),
    ]
    y = 112
    for color, n, title, lines in layers:
        fill, stroke = PALETTE[color]
        s.parts.append(
            f'<rect x="40" y="{y}" width="1120" height="92" rx="14" fill="{fill}" stroke="{stroke}" '
            f'stroke-width="1.5" filter="url(#shadow)"/>'
        )
        s.circle(88, y + 46, 22, n, color)
        s.text(130, y + 53, title, size=19, weight=700, anchor="start")
        for i, line in enumerate(lines):
            s.text(400, y + 40 + i * 24, line, size=14.5, fill=INK, anchor="start")
        if n != "5":
            s.arrow(88, y + 70, 88, y + 106)
        y += 112
    s.save("security-model.svg")


def build_method():
    s = Svg(1200, 610, "Built by agents, under the same rules")
    s.heading("Built by agents, under the same rules", "One task, one worktree, one sandboxed session, and a reviewer on a different model.")
    y = 150
    s.box(40, y, 170, 90, "Ledger", ["the task list", "and its state"], "slate")
    s.box(262, y, 170, 90, "Supervisor", ["dispatches", "ready tasks"], "violet")
    s.box(484, y, 170, 90, "Implementer", ["agent, model A,", "writes evidence"], "blue")
    s.box(706, y, 170, 90, "Checks", ["local CI and", "diff scope"], "teal")
    s.box(928, y, 232, 90, "Reviewer", ["a different model", "reruns everything"], "amber")
    for x1, x2 in ((210, 258), (432, 480), (654, 702), (876, 924)):
        s.arrow(x1, y + 45, x2, y + 45)

    s.box(928, 400, 232, 90, "Merge", ["to main, and", "tick the ledger"], "green")
    s.arrow(1100, y + 90, 1100, 396, "PASS", lx=1134, ly=326, color="green")

    s.box(560, 400, 280, 90, "Lead", ["runs what a sandbox cannot:", "SwiftPM, devices, live sandbox"], "violet", sub_size=12.5)
    s.path(f"M 980 {y + 90} C 980 330, 760 320, 740 396", "BLOCKED", 880, 318)
    s.arrow(840, 445, 924, 445)

    s.path(f"M 1010 {y} C 1010 96, 569 96, 569 {y - 4}", "FAIL", 790, 106, color="red")
    s.path("M 928 475 C 700 600, 125 600, 125 244", "done", 441, 545, color="green")
    s.path(f"M 560 445 C 400 445, 180 400, 160 {y + 94}", "finding becomes a task", 330, 404, dashed=True)
    s.save("build-method.svg")


def status():
    s = Svg(1200, 300, "Ledger status")
    s.heading("Where things stand", "122 tasks in the ledger")
    parts = [("Merged and verified", 103, "green"), ("iPhone phase", 9, "blue"),
             ("Phase exit gates", 5, "violet"), ("Owner card, delivery, fixes", 5, "amber")]
    total = sum(n for _, n, _ in parts)
    x, y, w, h = 40, 110, 1120, 46
    s.parts.append(f'<clipPath id="bar"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="23"/></clipPath>')
    cx = x
    for _, n, color in parts:
        seg = w * n / total
        s.parts.append(f'<rect x="{cx}" y="{y}" width="{seg + 0.5}" height="{h}" fill="{PALETTE[color][1]}" clip-path="url(#bar)"/>')
        cx += seg
    s.text(x + w * 103 / total / 2, y + 30, "103 merged, 84%", size=18, weight=700, fill="#ffffff")
    lx = 40
    for name, n, color in parts:
        s.parts.append(f'<rect x="{lx}" y="198" width="18" height="18" rx="5" fill="{PALETTE[color][1]}"/>')
        s.text(lx + 28, 213, f"{name}", size=15, weight=600, anchor="start")
        s.text(lx + 28, 238, f"{n} tasks", size=14, fill=MUTED, anchor="start")
        lx += 285
    s.save("status.svg")


if __name__ == "__main__":
    for draw in (architecture, request_flow, step_lifecycle, security_model, build_method, status):
        draw()
    print("wrote", ", ".join(sorted(f for f in os.listdir(OUT) if f.endswith(".svg"))))

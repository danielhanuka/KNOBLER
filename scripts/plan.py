#!/usr/bin/env python3
"""KNOBLER plan tooling (stdlib only). Works for any agent, vendor or IDE: plain Python 3, no network.

  orient              where the project stands and what to do next (run this first in a new session)
  validate            check tasks, deps, agents, executors, requirements, path conflicts, entry points, links
  ready               list unblocked open tasks (what can run in parallel right now)
  waves               show dependency levels and parallel width
  brief <ID>          print the compact context brief an agent receives for a task
  scope <ID> [base]   fail if the branch touched files outside the task's paths
  trace               write docs/TRACEABILITY.md (requirement -> tasks)
  gen                 regenerate vendor files from their single sources (OpenCode agents, skill mirrors)
"""
import sys
sys.dont_write_bytecode = True
import json, os, re, subprocess, time
from fnmatch import fnmatch

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LEDGER_ENV = os.environ.get("KNOBLER_LEDGER")
TODOS = os.path.join(ROOT, LEDGER_ENV or "IMPLEMENTATION_TODOS.md")
STRICT = LEDGER_ENV is None  # a dry-run ledger need not cover every requirement
REQS = os.path.join(ROOT, "docs", "REQUIREMENTS.md")
AGENTS = os.path.join(ROOT, "tasks", "agents.json")
EXECUTORS = os.path.join(ROOT, "tasks", "executors.json")
AGENT_DIR = os.path.join(ROOT, ".opencode", "agents")
SKILL_SRC = os.path.join(ROOT, ".agents", "skills")          # the one hand-written copy of every skill
SKILL_MIRRORS = [os.path.join(ROOT, ".claude", "skills")]    # tools that cannot discover .agents/skills
MIRROR_NOTE = "\n<!-- GENERATED mirror of .agents/skills/%s/SKILL.md by `scripts/plan.py gen`. Edit the source. -->\n"
TASK_RE = re.compile(
    r"^- \[( |x)\] ([TGS]\d+) \(([^)]*)\) ([a-z-]+) \| REQ: ([^|]*) \| paths: (.*?) — (.*)$")
SHELL_DENY = ["sudo *", "git push --force*", "git push -f*", "git reset --hard origin*",
              "rm -rf /*", "rm -rf ~*", "security find-generic-password*", "security dump-keychain*"]
READ_DENY = ["~/.codex/**", "~/.claude/**", "~/.ssh/**", "**/.env", "**/auth.json"]
IN_FLIGHT = ("running", "reviewing", "checking", "claimed", "review_claimed", "to_review", "passed", "quota_wait")
STUCK = ("needs_owner", "needs_lead", "failed")


def load_agents():
    with open(AGENTS, encoding="utf-8") as f:
        data = json.load(f)
    return data, {a["id"]: a for a in data["agents"]}


def load_executors():
    with open(EXECUTORS, encoding="utf-8") as f:
        return json.load(f)


def split_model(entry, reg=None):
    """A ladder entry is `executor:model`; without a known executor prefix it belongs to the default one."""
    reg = reg or load_executors()
    if ":" in entry:
        ex, model = entry.split(":", 1)
        if ex in reg["executors"]:
            return ex, model
    return reg["default"], entry


CRATE_SHARED = ("Cargo.toml", "src/lib.rs", "src/main.rs", "tests/**")


def crate_shared(paths):
    """A task that owns part of a crate's `src/` may also touch the crate's additive shared files: the manifest
    (dependencies), the module root (`mod x;`) and its tests. They merge with git's union driver (`.gitattributes`)
    and are exempt from the no-shared-path rule; the build after sync catches a bad union."""
    out = []
    for p in paths:
        m = re.match(r"crates/([\w-]+)/src/", p)
        if m:
            out += ["crates/%s/%s" % (m.group(1), x) for x in CRATE_SHARED]
    return [x for x in dict.fromkeys(out) if x not in paths]


def load_tasks():
    tasks, phase, bad = {}, None, []
    with open(TODOS, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            line = line.rstrip("\n")
            if line.startswith("## "):
                m = re.match(r"## Phase (\d+)", line)
                phase = int(m.group(1)) if m else None
            if not line.startswith("- ["):
                continue
            m = TASK_RE.match(line)
            if not m:
                bad.append(n)
                continue
            done, tid, deps, agent, reqs, paths, text = m.groups()
            split = lambda s: [x.strip() for x in s.split(",") if x.strip() and x.strip() != "-"]
            if tid in tasks:
                bad.append(n)
            check = re.search(r"Check: (.*)$", text)
            own = split(paths)
            tasks[tid] = dict(id=tid, done=done == "x", deps=[d for d in split(deps) if d != "start"],
                              agent=agent, reqs=split(reqs), paths=own + crate_shared(own), own_paths=own, text=text,
                              phase=phase, line=n,
                              owner="[owner]" in text, auto=(re.search(r"\[auto:([a-z]+)\]", text) or [None, None])[1],
                              sim=(re.search(r"\[sim:([a-z-]+)\]", text) or [None, "ok"])[1],
                              checks=re.findall(r"`([^`]+)`", check.group(1)) if check else [])
    return tasks, bad


def load_reqs():
    reqs = {}
    with open(REQS, encoding="utf-8") as f:
        for line in f:
            m = re.match(r"^\| ([A-Z]{3,4}-\d\d) \|", line)
            if m:
                reqs[m.group(1)] = line
    return reqs


def prefix(p):
    return re.sub(r"\*.*$", "", p)


def overlaps(a, b):
    pa, pb = prefix(a), prefix(b)
    return pa.startswith(pb) or pb.startswith(pa)


def ancestors(tasks):
    memo = {}

    def walk(t, stack=()):
        if t in memo:
            return memo[t]
        if t in stack:
            raise ValueError("dependency cycle through " + " -> ".join(stack + (t,)))
        acc = set()
        for d in tasks[t]["deps"]:
            if d in tasks:
                acc |= {d} | walk(d, stack + (t,))
        memo[t] = acc
        return acc

    for t in tasks:
        walk(t)
    return memo


# ---------------------------------------------------------------- generated vendor files

def agent_md(a, common):
    scope = a["scope"]
    rules = [("edit", "*", "deny"), ("edit", "evidence/**", "allow")]
    rules += [("edit", x, "allow") for x in scope]
    rules += [("read", r, "deny") for r in READ_DENY]
    rules += [("shell", x, "deny") for x in SHELL_DENY]
    if a["id"] == "lead":
        rules.append(("subagent", "*", "allow"))
    else:
        rules.append(("subagent", "*", "deny"))
    out = ["---", "description: " + json.dumps(a["description"], ensure_ascii=False),
           "mode: " + a["mode"], "permissions:"]
    for act, res, eff in rules:
        out += ["  - action: " + act, "    resource: " + json.dumps(res), "    effect: " + eff]
    scope_txt = ", ".join("`%s`" % x for x in scope) or "none (read-only on product code)"
    out += ["---", "",
            "<!-- GENERATED by scripts/plan.py gen from tasks/agents.json. Do not edit. -->",
            "",
            "You are the KNOBLER `%s` agent. %s" % (a["id"], a["focus"]), "",
            "Write scope: %s, plus `evidence/<TASK>/`. An OS sandbox enforces the task's own paths: a write "
            "outside them fails with `Operation not permitted`. Do not work around it; list it under Requests "
            "in your report." % scope_txt, "",
            "The message gives your task brief: row, requirements and the doc sections to consult. Open other "
            "documents only at a section the brief or a contract names. `AGENTS.md` holds the working rules.", "",
            "After each acceptance clause, update `evidence/<TASK>/CHECKPOINT.md` (done, next, open questions). "
            "Finish with `evidence/<TASK>/REPORT.md` per `.agents/skills/task-evidence/SKILL.md`, then stop. "
            "Never commit, merge, push, tick boxes or spend money: the supervisor does the first four.", ""]
    return "\n".join(out)


def skill_names():
    if not os.path.isdir(SKILL_SRC):
        return []
    return sorted(n for n in os.listdir(SKILL_SRC) if os.path.exists(os.path.join(SKILL_SRC, n, "SKILL.md")))


def generated_files():
    """Every generated file and its exact expected content: the single place that defines them."""
    data, _ = load_agents()
    out = {}
    for a in data["agents"]:
        out[os.path.join(AGENT_DIR, a["id"] + ".md")] = agent_md(a, data.get("common_reads", []))
    for name in skill_names():
        src = open(os.path.join(SKILL_SRC, name, "SKILL.md"), encoding="utf-8").read()
        for mirror in SKILL_MIRRORS:
            out[os.path.join(mirror, name, "SKILL.md")] = src + MIRROR_NOTE % name
    return out


def gen():
    files = generated_files()
    for path, content in files.items():
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(content)
    print("wrote %d generated files (OpenCode agents, skill mirrors)" % len(files))
    return 0


def entry_point_errors():
    """One source of instructions (AGENTS.md); every vendor entry point must lead to it."""
    errs = []
    need = [("AGENTS.md", "scripts/plan.py orient", "the canonical instructions must name the orient command"),
            ("CLAUDE.md", "@AGENTS.md", "Claude Code entry must import AGENTS.md"),
            (os.path.join(".gemini", "settings.json"), "AGENTS.md", "Gemini CLI context.fileName must list AGENTS.md"),
            ("opencode.json", "permissions", "OpenCode global deny rules are missing"),
            (os.path.join(".opencode", "commands", "wave.md"), "plan.py", "OpenCode /wave command is missing"),
            (os.path.join(".opencode", "commands", "verify.md"), "devloop.py", "OpenCode /verify command is missing"),
            (os.path.join(".opencode", "commands", "merge.md"), "devloop.py", "OpenCode /merge command is missing")]
    for rel, must, why in need:
        p = os.path.join(ROOT, rel)
        if not os.path.exists(p):
            errs.append("missing entry point %s (%s)" % (rel, why))
        elif must not in open(p, encoding="utf-8").read():
            errs.append("entry point %s: %s" % (rel, why))
    p = os.path.join(ROOT, ".gemini", "settings.json")
    if os.path.exists(p):
        try:
            names = json.load(open(p, encoding="utf-8")).get("context", {}).get("fileName", [])
            if "AGENTS.md" not in ([names] if isinstance(names, str) else names):
                errs.append("entry point .gemini/settings.json: context.fileName does not list AGENTS.md")
        except ValueError as e:
            errs.append(".gemini/settings.json is not valid JSON: %s" % e)
    for path, content in generated_files().items():
        rel = os.path.relpath(path, ROOT)
        if not os.path.exists(path):
            errs.append("missing generated file %s (run `python3 scripts/plan.py gen`)" % rel)
        elif open(path, encoding="utf-8").read() != content:
            errs.append("generated file %s drifted from its source (run `python3 scripts/plan.py gen`)" % rel)
    mem_index = os.path.join(ROOT, ".agents", "memory", "INDEX.md")  # shared memory stays an index, not a dump
    if os.path.exists(mem_index) and os.path.getsize(mem_index) > 4096:
        errs.append(".agents/memory/INDEX.md is over 4 KB: merge or delete entries")
    lead_log = os.path.join(ROOT, ".agents", "memory", "LEAD_LOG.md")  # README: newest first, keep the last 10
    if os.path.exists(lead_log):
        n = sum(1 for line in open(lead_log, encoding="utf-8") if line.startswith("## "))
        if n > 10:
            errs.append(".agents/memory/LEAD_LOG.md has %d entries: keep the newest 10 (git keeps the rest)" % n)
    for mirror in SKILL_MIRRORS:  # a mirror with no source would be a second source of truth
        if os.path.isdir(mirror):
            for n in os.listdir(mirror):
                if n not in skill_names():
                    errs.append("%s has no source under .agents/skills" % os.path.relpath(os.path.join(mirror, n), ROOT))
    size = os.path.getsize(os.path.join(ROOT, "AGENTS.md")) if os.path.exists(os.path.join(ROOT, "AGENTS.md")) else 0
    if size > 9000:
        errs.append("AGENTS.md is %d bytes; keep it under 9000 (it is loaded into every session)" % size)
    return errs


# ---------------------------------------------------------------- briefs

def brief(tid, attempt=1, role="impl", extra=""):
    """Compact per-task context: everything an agent of any vendor needs, nothing it must go and read."""
    tasks, _ = load_tasks()
    _, agents = load_agents()
    reqs = load_reqs()
    t = tasks[tid]
    a = agents["reviewer" if role == "review" else t["agent"]]
    work, _, accept = t["text"].partition("Accept:")
    lines = ["TASK %s - role %s - phase %s - attempt %d%s" % (tid, a["id"], t["phase"], attempt,
             " - REVIEW" if role == "review" else ""),
             "Role: " + a["focus"],
             "Prerequisites (merged): %s" % (", ".join(t["deps"]) or "none"),
             "Write paths: %s" % ("evidence/%s/** only" % tid if role == "review" else
                                  ", ".join(t["paths"] + ["evidence/%s/**" % tid])),
             "Work: " + re.sub(r"\s*\[(owner|auto:[a-z]+|sim:[a-z-]+)\]", "", work).strip(),
             "Accept: " + accept.strip()]
    if t["checks"]:
        lines.append("The supervisor also runs these deterministic checks: " + "; ".join(t["checks"]))
    lines.append("Requirements:")
    for r in t["reqs"]:
        cells = [c.strip() for c in reqs.get(r, "| %s | ? | ? | ? |" % r).split("|")[1:-1]]
        lines.append("- %s: %s. Accept: %s" % (cells[0], cells[1], cells[2] if len(cells) > 2 else "?"))
    if a.get("docs"):
        lines.append("Consult only as needed: " + ", ".join(a["docs"]))
    if attempt > 1 and role == "impl":
        lines.append("RESUME: read evidence/%s/CHECKPOINT.md, CHECKS.txt and REVIEW.md (those present) "
                     "first; keep finished work, fix what they report." % tid)
    if extra:
        lines.append(extra)
    # Measured (2026-12-12): 27% of sessions lost turns retrying nested-sandbox denials, and 56% of
    # Claude tool output came from results over 10k chars. One line each prevents both.
    lines.append("Environment: you run inside a sandbox, so `swift test`, `sandbox-exec`, `launchctl` and GUI or "
                 "browser runs fail with `Operation not permitted`; do not retry or work around them, list them "
                 "under Requests for the lead. Keep command output short: `-q` flags, `| tail -n 60`, then grep "
                 "for `error` if a run fails.")
    lines.append("Protocol: AGENTS.md (read it now if your tool did not load it). Update evidence/%s/CHECKPOINT.md "
                 "after each clause; finish with evidence/%s/%s (format: .agents/skills/task-evidence/SKILL.md); "
                 "never commit, merge or push. If your tool can run subagents or parallel workers, use them for independent "
                 "parts of this task when that is faster; they work under the same rules and paths." % (tid, tid, "REVIEW.md" if role == "review" else "REPORT.md"))
    return "\n".join(lines)


# ---------------------------------------------------------------- validation

def check_all():
    errs, warns = [], []
    data, agents = load_agents()
    tasks, bad = load_tasks()
    reqs = load_reqs()
    errs += ["%s:%d task line does not match the row grammar or repeats an ID" % (os.path.basename(TODOS), n) for n in bad]
    for t in tasks.values():
        for d in t["deps"]:
            if d not in tasks:
                errs.append("%s depends on unknown %s" % (t["id"], d))
        if t["agent"] not in agents:
            errs.append("%s uses unknown agent %s" % (t["id"], t["agent"]))
            continue
        if not t["reqs"]:
            errs.append("%s cites no requirement" % t["id"])
        for r in t["reqs"]:
            if r not in reqs:
                errs.append("%s cites unknown requirement %s" % (t["id"], r))
        if "Accept:" not in t["text"]:
            errs.append("%s has no `Accept:` criterion" % t["id"])
        if t["phase"] is None:
            errs.append("%s is outside a `## Phase N` section" % t["id"])
        scope = agents[t["agent"]]["scope"]
        for p in t["own_paths"]:
            if not any(prefix(p).startswith(prefix(s)) for s in scope):
                errs.append("%s path %s is outside agent %s scope" % (t["id"], p, t["agent"]))
    try:
        anc = ancestors(tasks)
    except (ValueError, KeyError) as e:
        errs.append(str(e))
        anc = None
    if anc is not None:
        ids = sorted(tasks)
        for i, a in enumerate(ids):
            for b in ids[i + 1:]:
                if a in anc[b] or b in anc[a]:
                    continue
                hit = [(x, y) for x in tasks[a]["own_paths"] for y in tasks[b]["own_paths"] if overlaps(x, y)]
                if hit:
                    errs.append("%s and %s can run in parallel but share %s" % (a, b, hit[0]))
        for g in [t for t in tasks.values() if t["id"].startswith("G")]:
            missing = [t["id"] for t in tasks.values()
                       if t["phase"] == g["phase"] and t["id"] != g["id"] and t["id"] not in anc[g["id"]]]
            if missing:
                errs.append("gate %s does not depend on %s" % (g["id"], ", ".join(sorted(missing))))
    cited = {r for t in tasks.values() for r in t["reqs"]}
    for r, line in reqs.items():
        if STRICT and r not in cited:
            errs.append("requirement %s has no task" % r)
    # executors and ladders
    try:
        reg = load_executors()
        if reg["default"] not in reg["executors"]:
            errs.append("tasks/executors.json: default executor %s is not defined" % reg["default"])
        for name, ex in reg["executors"].items():
            for key in ("bin", "argv", "prompt_args", "home_write", "creds", "quota", "auth"):
                if key not in ex:
                    errs.append("tasks/executors.json: executor %s lacks `%s`" % (name, key))
            if not any("{prompt}" in x for x in ex.get("prompt_args", [])):
                errs.append("tasks/executors.json: executor %s never passes {prompt}" % name)
        for tier, models in data["ladders"].items():
            if len(set(models)) != len(models):
                errs.append("ladder %s repeats a model" % tier)
        for a in data["agents"]:
            if a.get("tier", "build") not in data["ladders"]:
                errs.append("agent %s uses unknown tier %s" % (a["id"], a.get("tier")))
        if len(data["ladders"].get("review", [])) < 2:
            errs.append("ladder review needs at least two models so a reviewer can differ from the implementer")
    except (OSError, ValueError, KeyError) as e:
        errs.append("tasks/executors.json unreadable: %s" % e)
    for a in data["agents"]:
        if STRICT and not any(t["agent"] == a["id"] for t in tasks.values()):
            warns.append("agent %s has no task" % a["id"])
    errs += entry_point_errors()
    # links and named files in documents
    for base, dirs, files in os.walk(ROOT):
        dirs[:] = [d for d in dirs if d not in (".git", "research", "node_modules", "target", ".knobler-dev", "evidence", ".build")
                   and os.path.join(base, d) not in (os.path.join(ROOT, ".claude", "worktrees"),  # other checkouts
                                                     os.path.join(ROOT, "packaging", "dist"))]  # release output
        for fn in files:
            if not fn.endswith(".md"):
                continue
            full = os.path.join(base, fn)
            rel = os.path.relpath(full, ROOT)
            text = open(full, encoding="utf-8").read()
            for target in re.findall(r"\]\((?!https?:|#|mailto:)([^)#\s]+)", text) + \
                    re.findall(r'(?:src|href)="(?!https?:|#|mailto:)([^"#\s]+)"', text):
                if not os.path.exists(os.path.normpath(os.path.join(base, target))):
                    errs.append("%s links to missing %s" % (rel, target))
            for target in set(re.findall(r"`((?:docs|scripts|tasks|\.opencode|\.agents|\.claude|\.gemini)/[\w./-]+\.(?:md|py|json))`", text)):
                if not os.path.exists(os.path.join(ROOT, target)):
                    errs.append("%s names missing file %s" % (rel, target))
            if STRICT:  # counts quoted in prose must match the ledger and the registry
                for n, what in re.findall(r"\b(\d+) (tasks|requirements)\b", text):
                    actual = len(tasks) if what == "tasks" else len(reqs)
                    if int(n) != actual and int(n) > 20:
                        errs.append("%s says %s %s; the %s has %d" % (rel, n, what,
                                    "ledger" if what == "tasks" else "registry", actual))
                for tid in set(re.findall(r"\bT\d\d\b", text)):
                    if tid not in tasks:
                        errs.append("%s refers to %s, which is not in the ledger" % (rel, tid))
    errs += published_fact_errors(tasks)
    return errs, warns, tasks, reqs, agents


EVIDENCE_BINARY = re.compile(r"\.(zip|tar|gz|tgz|dylib|a|o|so|ipa|swiftmodule|swiftdoc|swiftsourceinfo|mov|mp4)$|\.dSYM/|/\.review-target/|/target/")


def published_fact_errors(tasks):
    """Facts that public pages repeat, and files that must never be tracked.

    Each check stands for a defect that reached a commit once: a README count that went
    stale, a status chart drawn from an old ledger, and build output (with local paths in
    its debug info) committed under evidence/."""
    errs = []
    done, total = sum(t["done"] for t in tasks.values()), len(tasks)
    # A dry-run ledger (KNOBLER ledger override, as in the supervisor selftest) is not what the
    # public pages describe; compare them only against the real one.
    for rel in ("README.md", "README.he.md") if STRICT else ():
        path = os.path.join(ROOT, rel)
        if not os.path.exists(path):
            continue
        for d, n in re.findall(r"ledger-(\d+)%2F(\d+)", open(path, encoding="utf-8").read()):
            if (int(d), int(n)) != (done, total):
                errs.append("%s badge says %s/%s tasks merged; the ledger has %d/%d" % (rel, d, n, done, total))
    chart = os.path.join(ROOT, "docs", "assets", "readme", "status.svg")
    if STRICT and os.path.exists(chart):
        for d, n in re.findall(r"(\d+) of (\d+) tasks", open(chart, encoding="utf-8").read()):
            if (int(d), int(n)) != (done, total):
                errs.append("docs/assets/readme/status.svg says %s of %s; the ledger has %d of %d "
                            "(run python3 docs/assets/readme/build.py)" % (d, n, done, total))
    try:
        tracked = subprocess.run(["git", "ls-files", "-z", "evidence"], cwd=ROOT, capture_output=True,
                                 text=True, check=True).stdout.split("\0")
    except (OSError, subprocess.CalledProcessError):
        tracked = []  # the seed folder is not a repository
    for rel in filter(None, tracked):
        full = os.path.join(ROOT, rel)
        if EVIDENCE_BINARY.search(rel) or (os.path.isfile(full) and os.path.getsize(full) > 5 * 1024 * 1024):
            errs.append("%s is build output or larger than 5 MiB: keep it out of git "
                        "(list it in evidence/BINARIES.md)" % rel)
    return errs


def validate():
    errs, warns, tasks, reqs, agents = check_all()
    for w in warns:
        print("warn:", w)
    for e in errs:
        print("ERROR:", e)
    done = sum(t["done"] for t in tasks.values())
    print("%d tasks (%d done), %d requirements, %d agents, %d errors" %
          (len(tasks), done, len(reqs), len(agents), len(errs)))
    return 1 if errs else 0


def levels(tasks):
    lvl = {}

    def depth(t):
        if t not in lvl:
            lvl[t] = 1 + max([depth(d) for d in tasks[t]["deps"]] or [-1])
        return lvl[t]

    for t in tasks:
        depth(t)
    return lvl


# ---------------------------------------------------------------- orientation for a cold session

def git(args, cwd=ROOT):
    try:
        r = subprocess.run(["git"] + args, cwd=cwd, capture_output=True, text=True)
        return r.stdout.strip() if r.returncode == 0 else None
    except OSError:
        return None


def main_root():
    """The checkout that holds .knobler-dev: a task worktree points back to it through its git dir."""
    common = git(["rev-parse", "--git-common-dir"])
    if common:
        common = os.path.abspath(os.path.join(ROOT, common))
        if os.path.basename(common) == ".git":
            return os.path.dirname(common)
    return ROOT


def load_dev_state():
    p = os.path.join(main_root(), ".knobler-dev", "state.json")
    try:
        with open(p, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return {"tasks": {}}


def age(ts):
    s = max(0, time.time() - ts)
    return "%dm" % (s // 60) if s < 5400 else "%dh" % (s // 3600)


def is_ready(t, tasks):
    return not t["done"] and all(tasks[d]["done"] for d in t["deps"] if d in tasks)


def orient():
    errs, _, tasks, reqs, _ = check_all()
    st = load_dev_state().get("tasks", {})
    done = sum(t["done"] for t in tasks.values())
    inside = git(["rev-parse", "--is-inside-work-tree"]) == "true" and git(["rev-parse", "--show-toplevel"]) is not None \
        and os.path.realpath(git(["rev-parse", "--show-toplevel"])) == os.path.realpath(ROOT)
    branch = git(["symbolic-ref", "--short", "-q", "HEAD"]) if inside else None
    mine = branch[5:] if branch and branch.startswith("task-") and branch[5:] in tasks else None
    out = ["KNOBLER 3.0 - project state (generated now from the ledger, git and the supervisor state)"]
    if not inside:
        out.append("Location: %s - SEED FOLDER, not yet a git repository. No product code exists." % ROOT)
    elif mine:
        out.append("Location: worktree of task %s (branch %s). Main checkout: %s" % (mine, branch, main_root()))
    else:
        dirty = git(["status", "--porcelain", "--untracked-files=no"])
        out.append("Location: %s on branch %s @ %s%s" % (ROOT, branch, git(["rev-parse", "--short", "HEAD"]),
                                                         " (uncommitted changes)" if dirty else ""))
    out.append("Plan: %d/%d tasks done, %d requirements, %d validation errors%s" % (
        done, len(tasks), len(reqs), len(errs), "" if not errs else " -> run `python3 scripts/plan.py validate`"))
    gates = [t for t in sorted(tasks.values(), key=lambda t: t["line"])
             if not t["done"] and (t["id"].startswith("G") or t["id"] == "T24")]
    if gates:
        g = gates[0]
        anc = ancestors(tasks)[g["id"]]
        out.append("Next integration gate: %s (phase %s), %d of its %d prerequisite tasks still open" % (
            g["id"], g["phase"], sum(1 for a in anc if not tasks[a]["done"]), len(anc)))
    flight = [(tid, ts) for tid, ts in st.items() if ts.get("status") in IN_FLIGHT + STUCK
              and tid in tasks and not tasks[tid]["done"]]
    if flight:
        out.append("In flight (do not start these; continue or wait):")
        for tid, ts in sorted(flight):
            last = (ts.get("review") if ts["status"] in ("reviewing", "review_claimed") else None) or \
                   (ts.get("attempts") or [{}])[-1]
            who = last.get("model", "-")
            out.append("  %-4s %-14s %s%s%s" % (tid, ts["status"], who,
                       ", started %s ago" % age(last["started"]) if last.get("started") else "",
                       " - " + ts["why"] if ts.get("why") and ts["status"] in STUCK else ""))
    busy = {tid for tid, _ in flight}
    ready = [t for t in sorted(tasks.values(), key=lambda t: t["line"]) if is_ready(t, tasks) and t["id"] not in busy]
    out.append("Ready to start (%d): %s" % (len(ready), ", ".join(
        t["id"] + ("[owner]" if t["owner"] else "[auto]" if t["auto"] else "") for t in ready) or "none"))
    out.append("What to do:")
    if mine:
        cp = os.path.join(ROOT, "evidence", mine, "CHECKPOINT.md")
        out.append("  You are the session for %s. Print the assignment: python3 scripts/plan.py brief %s" % (mine, mine))
        out.append("  %s" % ("Resume from evidence/%s/CHECKPOINT.md, then continue." % mine if os.path.exists(cp)
                             else "No checkpoint yet: start from the brief."))
        out.append("  When finished or interrupted, from the main checkout: python3 scripts/devloop.py submit %s "
                   "| release %s" % (mine, mine))
    elif not inside:
        out.append("  The owner creates the repository once: python3 scripts/devloop.py bootstrap DEST "
                   "(or `bootstrap --here` to turn this folder into it). Nothing else can start before that.")
        out.append("  Until then this folder may only be audited or improved as a plan; do not write product code.")
    else:
        out.append("  Given a task ID by a supervisor or the owner: python3 scripts/plan.py brief ID, and work only there.")
        out.append("  To take one task yourself (any IDE or CLI): python3 scripts/devloop.py claim ID --as YOUR-NAME, "
                   "work in the printed worktree, then `submit ID`; `release ID` hands it to the next agent.")
        out.append("  To drive many agents (owner or lead): python3 scripts/devloop.py run; see `devloop.py status` "
                   "and `devloop.py doctor` for executors. Tasks marked [owner] need the owner, not an agent.")
    out.append("Rules: AGENTS.md. Evidence format: .agents/skills/task-evidence/SKILL.md. "
               "Lead operations: .agents/skills/lead-operations/SKILL.md.")
    mem_index = os.path.join(ROOT, ".agents", "memory", "INDEX.md")
    if os.path.exists(mem_index):
        with open(mem_index, encoding="utf-8") as f:
            out.append("Shared memory: .agents/memory/INDEX.md (%d entries; open only the ones relevant to your task)."
                       % sum(1 for line in f if line.startswith("- ")))
    print("\n".join(out))
    return 0


def main(argv):
    cmd = argv[1] if len(argv) > 1 else "orient"
    if cmd == "validate":
        return validate()
    if cmd == "orient":
        return orient()
    if cmd in ("gen", "gen-agents"):
        return gen()
    tasks, _ = load_tasks()
    if cmd == "ready":
        st = load_dev_state().get("tasks", {})
        for t in sorted(tasks.values(), key=lambda t: t["line"]):
            if is_ready(t, tasks):
                s = st.get(t["id"], {}).get("status", "open")
                print("%-4s %-14s %-12s %s" % (t["id"], t["agent"], "" if s == "open" else "(" + s + ")", t["text"][:80]))
        return 0
    if cmd == "waves":
        lvl = levels(tasks)
        for n in range(max(lvl.values()) + 1):
            row = sorted(t for t in lvl if lvl[t] == n)
            print("level %2d  width %2d  %s" % (n, len(row), " ".join(row)))
        return 0
    if cmd == "brief" and len(argv) > 2:
        if argv[2] not in tasks:
            print("unknown task %s; see `python3 scripts/plan.py ready`" % argv[2])
            return 2
        print(brief(argv[2], role="review" if "--review" in argv else "impl"))
        return 0
    if cmd == "scope" and len(argv) > 2:
        t = tasks[argv[2]]
        base = argv[3] if len(argv) > 3 else "main"
        files = subprocess.run(["git", "diff", "--name-only", base + "...HEAD"], cwd=os.getcwd(),
                               capture_output=True, text=True, check=True).stdout.split()
        allowed = t["paths"] + ["evidence/%s/**" % t["id"]]
        out = [f for f in files if f != "Cargo.lock" and not any(fnmatch(f, p) or f == p for p in allowed)]  # lockfile: see devloop.LOCKFILES
        for f in out:
            print("OUT OF SCOPE:", f)
        print("%d files changed, %d out of scope" % (len(files), len(out)))
        return 1 if out else 0
    if cmd == "trace":
        reqs = load_reqs()
        rows = ["# Traceability (generated by `scripts/plan.py trace`; do not edit)", "",
                "Requirement → tasks → merge revision → evidence → independent reviewer (REL-03). "
                "State is `done` when every task citing the requirement is ticked.", "",
                "| Requirement | State | Tasks | Done |", "|---|---|---|---|"]
        for r in reqs:
            ts = [t for t in sorted(tasks.values(), key=lambda t: t["line"]) if r in t["reqs"]]
            done = sum(t["done"] for t in ts)
            state = "unresolved" if not ts else "done" if done == len(ts) else "open"
            rows.append("| %s | %s | %s | %d/%d |" % (r, state, ", ".join(t["id"] for t in ts) or "-",
                                                    done, len(ts)))
        merges = {}
        log = subprocess.run(["git", "log", "--first-parent", "--format=%h %s", "main"], cwd=ROOT,
                             capture_output=True, text=True).stdout.splitlines()
        for line in reversed(log):  # oldest first, so the latest merge of a task wins
            sha, _, subject = line.partition(" ")
            if subject.startswith("merge task-"):
                merges[subject[len("merge task-"):].strip()] = sha
        rows += ["", "## Tasks", "",
                 "| Task | Done | Merge | Evidence | Reviewer | Verdict |", "|---|---|---|---|---|---|"]
        for t in sorted(tasks.values(), key=lambda t: t["line"]):
            ev = os.path.join("evidence", t["id"])
            reviewer, verdict = "-", "-"
            review = os.path.join(ROOT, ev, "REVIEW.md")
            if os.path.isfile(review):
                text = open(review, encoding="utf-8", errors="replace").read()
                head = re.match(r"#\s*Review\s+\S+\s*[—-]\s*(.+?)\s*(?:\(|$)", text.splitlines()[0] if text else "")
                reviewer = head.group(1).replace("|", "/") if head else "-"
                found = re.findall(r"^VERDICT:\s*(PASS|FAIL|BLOCKED)", text, re.M)
                verdict = found[-1] if found else "-"
            rows.append("| %s | %s | %s | %s | %s | %s |" % (
                t["id"], "x" if t["done"] else " ", merges.get(t["id"], "-"),
                "`%s/`" % ev if os.path.isdir(os.path.join(ROOT, ev)) else "-", reviewer, verdict))
        with open(os.path.join(ROOT, "docs", "TRACEABILITY.md"), "w", encoding="utf-8") as f:
            f.write("\n".join(rows) + "\n")
        print("wrote docs/TRACEABILITY.md (%d requirements)" % len(reqs))
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))

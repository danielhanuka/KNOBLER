#!/usr/bin/env python3
"""KNOBLER development supervisor (stdlib only).

Code, not a model, decides dispatch, confinement, review order, merge and ticking.
Models only implement (one task per sandboxed session) and review. Any agent CLI can be an
executor: tasks/executors.json describes each one as data, and tasks/agents.json ladders name
`executor:model` entries. An agent inside an IDE joins through claim / submit / release.

  bootstrap DEST | --here   create the private repository from this folder and run the selftest
  run [--max N] [--executor NAME|sim] [--until ID]
                            main loop: recover, dispatch ready tasks, review, merge, repeat
  status                    task states, attempts, quota cooldowns, executors, resources
  doctor [--live [NAME ...] [--model M]]
                            list executors; --live proves each one in a clean sandboxed session
  claim ID --as NAME [--review] [--inside]
                            take one task (or its review) by hand, from any IDE or CLI
  submit ID                 hand claimed work to the checks and the reviewer (or file the review verdict)
  release ID                hand a claimed task to the next agent; partial work and checkpoint are kept
  launch ID | review ID | merge ID
                            single supervisor steps (what /verify and /merge call)
  recover                   reconcile state after a crash, sleep or restart (run does this first)
  owner ID --pass|--block "reason"
                            owner sign-off for [owner] tasks and BLOCKED device steps
  profile ID [--review] [--executor NAME]
                            print the Seatbelt profile a task would run under
  selftest [--live]         full dry run on tasks/dryrun/LEDGER.md in a throwaway repository
  probe [--leading] [MODEL ...]
                            measure model fitness on tasks/probe (writes tasks/model_fitness.json)

State lives in .knobler-dev/ (git-ignored). Everything else is in git, so any crash is recoverable.
"""
import sys
sys.dont_write_bytecode = True
import contextlib, fcntl, json, os, re, shutil, signal, subprocess, tempfile, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import plan  # noqa: E402

ROOT = plan.ROOT
STATE_DIR = os.path.join(ROOT, ".knobler-dev")
STATE = os.path.join(STATE_DIR, "state.json")
HEALTH = os.path.join(ROOT, "tasks", "executor_health.json")
HOME = os.path.expanduser("~")
QUOTA_TYPES = {"provider.go-limit", "provider.free-limit", "provider.rate-limit", "provider.quota"}
UNUSABLE_TYPES = {"provider.invalid-request", "provider.auth", "provider.unavailable"}
ACTIVE = {"running", "reviewing"}            # a supervisor-launched process exists
CLAIMED = {"claimed", "review_claimed"}      # an agent in an IDE holds the task; no process to reap
CHECK_PROCS = []                             # handles of running check processes (kept so they are reaped by us)
INTERRUPTED = ("crashed", "interrupted", "timeout")
# Credential stores no session may read. Each executor's own `creds` (tasks/executors.json) are added for
# every other executor's sessions, so one vendor's agent can never read another vendor's login.
SECRET_READ_DENY = [".ssh", ".config/gh", ".aws", ".gnupg", ".netrc", ".docker/config.json",
                    "Library/Keychains", ".git-credentials", ".config/git/credentials"]
CACHE_WRITE = [".cargo/registry", ".cargo/git", ".rustup/tmp", ".npm", ".bun/install/cache",
               "Library/pnpm", "Library/Caches", ".cache", "Library/Developer/Xcode/DerivedData",
               ".swiftpm", "Library/org.swift.swiftpm"]
# An executor's config directory is never writable: a session must not widen future sessions' rules.
BUILD_DIRS = ["target", "node_modules", ".build", ".swiftpm", "DerivedData"]
LOCKFILES = ["Cargo.lock"]  # rewritten by the build tool: writable in every session, never a scope violation
EXEC_DENY = ["/usr/bin/open", "/usr/bin/osascript", "/bin/launchctl", "/usr/bin/security", "/usr/bin/sudo"]
DEFAULT_LIMITS = {"max_parallel": 4, "max_attempts": 4, "session_minutes": 90, "min_free_gb": 8}


def sh(args, cwd=None, check=True, **kw):
    r = subprocess.run(args, cwd=cwd or ROOT, capture_output=True, text=True, **kw)
    if check and r.returncode:
        raise RuntimeError("%s failed (%d): %s" % (" ".join(args), r.returncode, (r.stderr or r.stdout)[-800:]))
    return r


def now():
    return time.time()


def load_state():
    if os.path.exists(STATE):
        with open(STATE, encoding="utf-8") as f:
            st = json.load(f)
    else:
        st = {"tasks": {}, "cooldown": {}, "unusable": {}, "base": None}
    st.setdefault("salt", uuid.uuid4().hex)  # keeps vendor session IDs unique to this state
    return st


def save_state(st):
    os.makedirs(STATE_DIR, exist_ok=True)
    tmp = STATE + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(st, f, indent=1, sort_keys=True)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, STATE)  # atomic: a crash leaves the old or the new state, never half


@contextlib.contextmanager
def locked():
    """One writer of the state at a time: the supervisor loop and claim/submit/release/owner can coexist."""
    os.makedirs(STATE_DIR, exist_ok=True)
    with open(os.path.join(STATE_DIR, "lock"), "w") as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(f, fcntl.LOCK_UN)


def tstate(st, tid):
    return st["tasks"].setdefault(tid, {"status": "open", "attempts": [], "review_attempts": 0})


def limits():
    data, _ = plan.load_agents()
    lim = dict(DEFAULT_LIMITS, **data.get("limits", {}))
    if os.environ.get("KNOBLER_SESSION_TIMEOUT"):  # seconds; used by the selftest
        lim["session_seconds"] = float(os.environ["KNOBLER_SESSION_TIMEOUT"])
    else:
        lim["session_seconds"] = lim["session_minutes"] * 60.0
    return lim


def base_branch(st):
    if not st.get("base"):
        st["base"] = sh(["git", "symbolic-ref", "--short", "HEAD"]).stdout.strip()
    return st["base"]


def wt_path(tid):
    """Sibling `<repo>-wt/<ID>` by default; `claim --inside` records a path inside the repo for
    agents whose own sandbox cannot write outside the workspace."""
    if os.path.exists(STATE):
        try:
            with open(STATE, encoding="utf-8") as f:
                p = (json.load(f)["tasks"].get(tid) or {}).get("wt")
            if p:
                return p
        except (ValueError, KeyError):
            pass
    return os.path.join(os.path.dirname(ROOT), os.path.basename(ROOT) + "-wt", tid)


def real(p):
    return os.path.realpath(p)


def task_tmp(tid):
    d = os.path.join(STATE_DIR, "tmp", tid)
    os.makedirs(d, exist_ok=True)
    return d


def user_cache_dir():
    r = subprocess.run(["getconf", "DARWIN_USER_CACHE_DIR"], capture_output=True, text=True)
    return real(r.stdout.strip() or os.path.join(HOME, "Library", "Caches"))


def user_temp_dir():
    r = subprocess.run(["getconf", "DARWIN_USER_TEMP_DIR"], capture_output=True, text=True)
    return real(r.stdout.strip() or tempfile.gettempdir()).rstrip("/") + "/"


def free_gb(path=None):
    return shutil.disk_usage(path or ROOT).free / 2 ** 30


# ---------------------------------------------------------------- executors

_REG = None


def registry():
    global _REG
    if _REG is None:
        _REG = plan.load_executors()
    return _REG


def load_health():
    if os.path.exists(HEALTH):
        with open(HEALTH, encoding="utf-8") as f:
            return json.load(f).get("executors", {})
    return {}


def executor_usable(name):
    """Enabled by the owner, installed, and not failing its last live check."""
    ex = registry()["executors"].get(name)
    if not ex or not ex.get("enabled") or not shutil.which(ex["bin"]):
        return False
    if ex.get("billing") == "metered" and metered_spent(name) >= metered_cap():
        return False  # D-10: a pay-per-token executor runs only inside the amount the owner approved
    return load_health().get(name, {}).get("ok", True) is not False


def metered_cap():
    return float(plan.load_agents()[0].get("limits", {}).get("metered_usd_cap", 0) or 0)


def metered_spent(name):
    """USD the executor's own logs report (`total_cost_usd`), accumulated in the supervisor state at each session end."""
    return float(load_state().get("spend", {}).get(name, 0) or 0)


def log_cost(path):
    cost = 0.0
    if path and os.path.exists(path):
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                if '"total_cost_usd"' in line:
                    try:
                        cost = float(json.loads(line).get("total_cost_usd") or 0)
                    except (ValueError, AttributeError, TypeError):
                        pass
    return cost


def family(model):
    """Model family, so a reviewer can come from a different one than the implementer."""
    data, _ = plan.load_agents()
    low = model.lower()
    for token in data.get("families", []):
        if token in low:
            return token
    ex, _ = plan.split_model(model, registry())
    return registry()["executors"].get(ex, {}).get("family") or low


def fitness():
    p = os.path.join(ROOT, "tasks", "model_fitness.json")
    if os.path.exists(p):
        with open(p) as f:
            return json.load(f).get("scores", {})
    return {}


def ladder(agent_id, avoid=None):
    data, by_id = plan.load_agents()
    tier = by_id[agent_id].get("tier", "build")
    models = list(data["ladders"][tier])
    fit = fitness()
    if fit:  # measured fitness reorders the ladder; unmeasured models keep their place after measured ones
        models.sort(key=lambda m: -fit.get(m, {}).get("score", -1))
        execs = registry()["executors"]  # measured flat-rate models first, then measured metered ones (D-10), then the rest
        metered = lambda m: execs.get(plan.split_model(m, registry())[0], {}).get("billing") == "metered"
        models.sort(key=lambda m: (m not in fit, metered(m)))
    if avoid:  # reviewer: never the implementer's model; another family first; other tiers as a last resort
        fam = family(avoid)
        spare = list(dict.fromkeys(m for name, t in data["ladders"].items() if name not in (tier, "light")
                                   for m in t if m not in models))
        order = lambda pool: ([m for m in pool if m != avoid and family(m) != fam]
                              + [m for m in pool if m != avoid and family(m) == fam])
        models = order(models) + order(spare)
    return models


def pick_model(st, agent_id, avoid=None, only=None):
    """Best usable ladder entry now, spreading parallel sessions across least-loaded executors in the top tier.
    `only` restricts to one executor (`sim` bypasses the checks)."""
    t = now()
    candidates = ladder(agent_id, avoid)
    if only and only != "sim":
        candidates = [m for m in candidates if plan.split_model(m, registry())[0] == only] or [only + ":default"]
    busy, load, execs = False, active_sessions(st), registry()["executors"]
    fit = fitness()
    avoid_fam = family(avoid) if avoid else None
    eligible = []
    for idx, m in enumerate(candidates):
        ex = plan.split_model(m, registry())[0]
        if only != "sim" and not executor_usable(ex):
            continue
        if st["unusable"].get(m) or st["cooldown"].get(m, 0) > t:
            continue
        if only != "sim" and load.get(ex, 0) >= execs.get(ex, {}).get("max_sessions", 3):
            busy = True  # this vendor is at its parallel limit: spread the work to the next usable model
            continue
        if only:
            return m
        tier_key = (
            1 if (avoid_fam and family(m) == avoid_fam) else 0,
            1 if execs.get(ex, {}).get("billing") == "metered" else 0,
        )
        eligible.append((tier_key, load.get(ex, 0), 1 if (fit and m not in fit) else 0, idx, m))
    if eligible:
        best_tier = min(x[0] for x in eligible)
        top = [x for x in eligible if x[0] == best_tier]
        top.sort(key=lambda x: (x[1], x[2], x[3]))
        return top[0][4]
    return BUSY if busy else None


BUSY = "busy"  # every usable model's executor is at its `max_sessions`; the loop tries again on its next pass


def active_sessions(st):
    """Live sessions per executor, from the supervisor state."""
    count = {}
    for ts in st["tasks"].values():
        rec = ts.get("review") if ts.get("status") == "reviewing" else (
            ts["attempts"][-1] if ts.get("status") == "running" and ts.get("attempts") else None)
        if rec:
            count[rec.get("executor")] = count.get(rec.get("executor"), 0) + 1
    return count


def session_ids(st, tid, role, n):
    # the salt keeps IDs unique per repository state: a vendor's session store outlives a deleted checkout
    name = "ses_kn%s%s%s%d" % (st["salt"][:8], tid.lower(), "r" if role == "review" else "i", n)
    return name, str(uuid.uuid5(uuid.NAMESPACE_URL, "knobler/%s/%s" % (st["salt"], name)))


def executor_argv(exname, agent_id, model, session, uid, prompt, tid, role, attempt, resume=False):
    if exname == "sim":
        return [sys.executable, os.path.join(HERE, "dev", "sim_agent.py"), "--task", tid, "--role", role,
                "--attempt", str(attempt), "--model", model]
    ex = registry()["executors"][exname]
    tpl = ex["resume_argv"] if resume and isinstance(ex.get("resume_argv"), list) else ex["argv"]
    tpl = list(tpl) + ([] if model == "default" else list(ex.get("model_args", []))) + list(ex["prompt_args"])
    sub = {"{prompt}": prompt, "{model}": model, "{session}": session, "{uuid}": uid, "{agent}": agent_id,
           "{title}": "%s %s" % (tid, role)}
    out = []
    for x in tpl:
        for k, v in sub.items():
            x = x.replace(k, v) if k != "{prompt}" else x
        out.append(x.replace("{prompt}", prompt))  # the prompt goes in last so its own braces are never expanded
    return out


def can_resume(exname):
    return exname == "sim" or bool(registry()["executors"].get(exname, {}).get("resume_argv"))


def session_env(tid, tmp, exname=None):
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", KNOBLER_TASK=tid, TMPDIR=real(tmp) + "/")
    for k in registry().get("env_strip", []):  # no metered API key reaches a session: subscriptions and free tiers only
        env.pop(k, None)
    # The one exception is a key the owner approved for one executor (docs/DECISIONS.md): read from a git-ignored
    # file in the main checkout, handed to that executor's sessions only, never written anywhere else.
    for k, rel in (registry()["executors"].get(exname, {}).get("env_files", {}) if exname else {}).items():
        try:
            env[k] = open(os.path.join(ROOT, rel), encoding="utf-8").read().strip()
        except OSError:
            pass
    return env


def parse_log(path):
    """Return (error_type, retry_after_seconds, tokens) from an OpenCode-style or Claude Code stream-json event log."""
    err, retry, tokens = None, None, 0
    if not path or not os.path.exists(path):
        return err, retry, tokens
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            try:
                e = json.loads(line)
            except ValueError:
                continue
            if not isinstance(e, dict):
                continue
            if e.get("type") == "error" and isinstance(e.get("error"), dict):
                er = e["error"]
                err = er.get("type") or "unknown"
                if er.get("status") == 429 and err not in QUOTA_TYPES:
                    err = "provider.rate-limit"
                if er.get("retryAfterMs"):
                    retry = er["retryAfterMs"] / 1000.0
            part = e.get("part") or {}
            if e.get("type") == "step_finish" and isinstance(part, dict) and isinstance(part.get("tokens"), dict):
                tok = part["tokens"]
                tokens += sum(v for v in tok.values() if isinstance(v, (int, float)))
            if e.get("type") == "result" and isinstance(e.get("modelUsage"), dict):  # Claude Code stream-json summary
                tokens += sum(int(mu.get(k) or 0) for mu in e["modelUsage"].values() if isinstance(mu, dict)
                              for k in ("inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"))
            if e.get("event") == "result" and isinstance(e.get("result"), dict):  # Antigravity (agy) stream-json summary
                res = e["result"]
                usage = res.get("usage")
                if isinstance(usage, dict):
                    tokens += sum(int(usage.get(k) or 0) for k in ("input_tokens", "output_tokens", "thinking_tokens", "cache_read_tokens"))
                if res.get("status") == "ERROR":
                    msg = str(res.get("error") or "").lower()
                    if any(w in msg for w in ("quota", "rate limit", "limit reached", "resource_exhausted")):
                        err = "provider.quota"
                        rm = re.search(r"resets in (?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s)?", msg)
                        if rm and any(rm.groups()):
                            retry = int(rm.group(1) or 0) * 3600 + int(rm.group(2) or 0) * 60 + int(rm.group(3) or 0) + 30
                    elif any(w in msg for w in ("not logged in", "sign in", "unauthenticated", "login required")):
                        err = "provider.auth"
    return err, retry, tokens


def tail_error(exname, *paths):
    """Vendor-neutral fallback for a failed session: match the executor's quota and auth patterns on the
    tail of its output."""
    ex = registry()["executors"].get(exname)
    if not ex:
        return None
    text = ""
    for p in paths:
        if p and os.path.exists(p):
            with open(p, encoding="utf-8", errors="replace") as f:
                f.seek(max(0, os.path.getsize(p) - 4000))
                text += f.read().lower()
    if any(re.search(p, text) for p in ex.get("quota", [])):
        return "provider.quota"
    if any(re.search(p, text) for p in ex.get("auth", [])):
        return "provider.auth"
    return None


# ---------------------------------------------------------------- confinement

def sandbox_profile(label, wt, write_roots, exname=None, tmp=None, deny_write=()):
    """Seatbelt profile: default-deny file writes; allow only the given roots, build outputs, tool caches and
    the executor's own session store; deny reading every credential store except the executor's own; deny
    escaping via LaunchServices. Later rules win, so the denies after the allow list are final."""
    ex = registry()["executors"].get(exname, {}) if exname else {}
    allow = ['(subpath "%s")' % r for r in write_roots]
    allow += ['(subpath "%s")' % os.path.join(wt, d) for d in BUILD_DIRS]
    allow += ['(literal "%s")' % os.path.join(wt, f) for f in LOCKFILES]
    allow += ['(subpath "%s")' % real(os.path.join(HOME, c)) for c in CACHE_WRITE]
    for h in ex.get("home_write", []):
        if h.endswith("*"):  # a file the CLI replaces through sibling temp files
            allow.append('(regex #"^%s")' % re.escape(real(os.path.join(HOME, h[:-1]))))
        else:
            allow.append('(subpath "%s")' % real(os.path.join(HOME, h)))
    # Only this session's TMPDIR and the per-user system cache, never the whole of /private/var/folders.
    allow += ['(subpath "%s")' % real(tmp or tempfile.gettempdir()), '(subpath "%s")' % user_cache_dir(),
              '(subpath "/private/tmp")', '(regex #"^%sxcrun_db")' % re.escape(user_temp_dir()),  # xcrun's cache: swift build
              '(literal "/dev/null")', '(literal "/dev/tty")', '(literal "/dev/ptmx")',
              '(regex #"^/dev/ttys[0-9]+$")', '(regex #"^/dev/fd/")']
    # No git metadata is writable, not even this worktree's admin dir: rewriting its HEAD would make the
    # supervisor's next commit land on main without review.
    gitdir = sh(["git", "rev-parse", "--git-common-dir"], cwd=wt, check=False).stdout.strip()
    deny_w = [os.path.join(wt, ".git"), real(os.path.join(wt, gitdir)) if gitdir else "/nonexistent"]
    deny_w += [real(os.path.join(HOME, h)) for h in ex.get("home_write_deny", [])] + list(deny_write)
    own = set(ex.get("creds", []))
    secrets = SECRET_READ_DENY + [c for e in registry()["executors"].values() for c in e.get("creds", [])]
    deny_read = ['(subpath "%s")' % os.path.join(HOME, x) for x in dict.fromkeys(secrets) if x not in own]
    deny_read.append('(literal "%s")' % os.path.join(real(ROOT), ".env"))  # owner-approved keys reach a session by env only
    deny_exec = [x for x in EXEC_DENY if x not in ex.get("exec_allow", [])]
    return "\n".join([
        "(version 1)", "; generated by scripts/devloop.py for %s" % label,
        "(allow default)",
        "(deny file-write*)",
        "(allow file-write*\n  " + "\n  ".join(allow) + ")",
        "(deny file-write* %s)" % " ".join('(subpath "%s")' % p for p in deny_w),
        "(deny file-read*\n  " + "\n  ".join(deny_read) + ")",
        "(deny process-exec %s)" % " ".join('(literal "%s")' % x for x in deny_exec),
        ""])


def profile_text(tid, review=False, exname=None):
    tasks, _ = plan.load_tasks()
    t = tasks[tid]
    wt = real(wt_path(tid))
    roots = [os.path.join(wt, "evidence", tid)]
    if not review:
        for p in t["paths"]:
            pre = plan.prefix(p).rstrip("/")
            roots.append(os.path.join(wt, pre) if pre else wt)
    return sandbox_profile("%s (%s, executor %s)" % (tid, "review" if review else "implement", exname or "none"),
                           wt, roots, exname, task_tmp(tid))


def write_profile(tid, review=False, exname=None):
    d = os.path.join(STATE_DIR, "profiles")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, "%s-%s.sb" % (tid, "review" if review else "impl"))
    with open(path, "w") as f:
        f.write(profile_text(tid, review, exname))
    return path


# ---------------------------------------------------------------- worktrees and git

def ensure_worktree(st, tid):
    wt = wt_path(tid)
    if os.path.isdir(wt):
        return wt
    os.makedirs(os.path.dirname(wt), exist_ok=True)
    branch = "task-" + tid
    exists = sh(["git", "rev-parse", "--verify", "--quiet", branch], check=False).returncode == 0
    if exists:
        sh(["git", "worktree", "prune"], check=False)
        sh(["git", "worktree", "add", wt, branch])
    else:
        sh(["git", "worktree", "add", "-b", branch, wt, base_branch(st)])
    return wt


def prepare_dirs(tid, wt, role):
    # Directories are created by the supervisor: the sandbox lets a session write inside its roots, not create them.
    tasks, _ = plan.load_tasks()
    for p in ["evidence/%s/**" % tid] + (tasks[tid]["paths"] if role == "impl" else []):
        pre = plan.prefix(p).rstrip("/")
        if "*" not in p:  # a single file: only its parent directory must exist
            pre = os.path.dirname(pre)
        if pre and not os.path.exists(os.path.join(wt, pre)):
            os.makedirs(os.path.join(wt, pre), exist_ok=True)


def commit_worktree(tid, message):
    wt = wt_path(tid)
    head = sh(["git", "symbolic-ref", "-q", "HEAD"], cwd=wt, check=False).stdout.strip()
    if head != "refs/heads/task-" + tid:  # tamper check: never commit anywhere but the task branch
        raise RuntimeError("worktree %s HEAD is %r, expected refs/heads/task-%s: refusing to commit" % (tid, head, tid))
    sh(["git", "add", "-A"], cwd=wt)
    if sh(["git", "diff", "--cached", "--quiet"], cwd=wt, check=False).returncode:
        sh(["git", "-c", "user.name=knobler-supervisor", "-c", "user.email=supervisor@knobler.local",
            "commit", "-q", "-m", message], cwd=wt)


def changed_files(st, tid):
    wt = wt_path(tid)
    return sh(["git", "diff", "--name-only", base_branch(st) + "...HEAD"], cwd=wt).stdout.split()


def out_of_scope(st, tid):
    tasks, _ = plan.load_tasks()
    allowed = tasks[tid]["paths"] + ["evidence/%s/**" % tid]
    from fnmatch import fnmatch
    return [f for f in changed_files(st, tid) if f not in LOCKFILES and not any(fnmatch(f, p) or f == p for p in allowed)]


# ---------------------------------------------------------------- launching

def log_paths(tid, role, n):
    d = os.path.join(STATE_DIR, "logs", tid)
    os.makedirs(d, exist_ok=True)
    return os.path.join(d, "%s-%d.jsonl" % (role, n)), os.path.join(d, "%s-%d.err" % (role, n))


def start(st, tid, role, only=None):
    tasks, _ = plan.load_tasks()
    t = tasks[tid]
    ts = tstate(st, tid)
    agent_id = "reviewer" if role == "review" else t["agent"]
    impl_model = (ts["attempts"][-1]["model"] if ts["attempts"] else None)
    model = pick_model(st, agent_id, avoid=impl_model if role == "review" else None, only=only)
    if model == BUSY:
        return False
    if model is None:
        cooling = any(v > now() for v in st["cooldown"].values())
        if not cooling:
            ts["status"] = "needs_lead"
            ts["why"] = ("no usable model in the ladder for %s: see `devloop.py doctor` and `status`, or take the "
                         "task by hand with `devloop.py claim %s --as NAME`" % (agent_id, tid))
        elif role == "impl":
            ts["status"] = "quota_wait"
        return False
    exname, mname = ("sim", model) if only == "sim" else plan.split_model(model, registry())
    wt = ensure_worktree(st, tid)
    n = (ts["review_attempts"] if role == "review" else len(ts["attempts"])) + 1
    prev = [a for a in ts["attempts"] if a["role"] == role] if role == "impl" else []
    # Resume the same session when the previous attempt was interrupted on the same model: keeps context.
    resume = bool(prev and prev[-1].get("result") in INTERRUPTED and prev[-1]["model"] == model
                  and prev[-1].get("executor") == exname and can_resume(exname))
    session, uid = (prev[-1]["session"], prev[-1].get("uuid")) if resume else session_ids(st, tid, role, n)
    extra = ""
    if role == "review":
        extra = ("You are verifying, not implementing. Implementer model: %s. Supervisor check results are in "
                 "evidence/%s/CHECKS.txt. Write evidence/%s/REVIEW.md ending with one line "
                 "`VERDICT: PASS|FAIL|BLOCKED`. Judge the task's own `Accept:` clause and its paths. A cited requirement is "
                 "usually completed by several tasks: what this task's Accept does not ask for (a device, a browser, a "
                 "later component) is listed under `Open at requirement level` and does not change the verdict. BLOCKED "
                 "is only for an Accept clause that nobody can check inside this sandbox; name the exact command the "
                 "lead must run outside it." % (impl_model, tid, tid))
    prepare_dirs(tid, wt, role)
    prompt = plan.brief(tid, attempt=n, role=role, extra=extra)
    profile = write_profile(tid, review=(role == "review"), exname=None if exname == "sim" else exname)
    out, err = log_paths(tid, role, n)
    argv = ["sandbox-exec", "-f", profile] + executor_argv(exname, agent_id, mname, session, uid, prompt, tid, role,
                                                           n, resume)
    with open(out, "w") as fo, open(err, "w") as fe:
        p = subprocess.Popen(argv, cwd=wt, stdout=fo, stderr=fe, stdin=subprocess.DEVNULL,
                             env=session_env(tid, task_tmp(tid), exname), start_new_session=True)
    rec = {"role": role, "n": n, "model": model, "session": session, "uuid": uid, "pid": p.pid, "started": now(),
           "executor": exname, "log": out, "errlog": err}
    if role == "review":
        ts["review_attempts"] = n
        ts["review"] = rec
        ts["status"] = "reviewing"
    else:
        ts["attempts"].append(rec)
        ts["status"] = "running"
    ts.pop("why", None)
    save_state(st)
    print("launched %s %s #%d on %s via %s (pid %d)" % (tid, role, n, model, exname, p.pid))
    return True


def alive(pid):
    if not pid:
        return False
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    try:  # a zombie child counts as finished
        wpid, _ = os.waitpid(pid, os.WNOHANG)
        return wpid == 0
    except ChildProcessError:
        return True


def finish(st, tid, rec, rc):
    rec["ended"] = now()
    rec["rc"] = rc
    err, retry, tokens = parse_log(rec.get("log"))
    if err is None and rc not in (0, None) and rc > 0 and rec["executor"] not in ("sim", "auto"):
        err = tail_error(rec["executor"], rec.get("log"), rec.get("errlog"))
    rec["tokens"] = tokens
    rec["cost_usd"] = log_cost(rec.get("log"))
    if rec["cost_usd"]:
        st.setdefault("spend", {})[rec["executor"]] = st.get("spend", {}).get(rec["executor"], 0) + rec["cost_usd"]
    rec["error"] = err
    if rec.get("killed"):
        rec["result"] = rec["killed"]
    elif err in QUOTA_TYPES:
        until = now() + (retry or 900)
        st["cooldown"][rec["model"]] = until
        ex, m = plan.split_model(rec["model"], registry())
        qscope = registry()["executors"].get(ex, {}).get("quota_scope")
        if qscope in ("prefix", "executor"):
            # one pool, many models: the limit belongs to the pool, so its other models wait too
            data, _ = plan.load_agents()
            for other in {x for t in data["ladders"].values() for x in t}:
                oe, om = plan.split_model(other, registry())
                if oe != ex:
                    continue
                if qscope == "executor" or ("/" in m and om.split("/")[0] == m.split("/")[0]):
                    st["cooldown"][other] = max(st["cooldown"].get(other, 0), until)
        rec["result"] = "quota"
    elif err in UNUSABLE_TYPES:
        st["unusable"][rec["model"]] = err
        rec["result"] = "unusable"
    elif rc == 0 or (rc is None and os.path.exists(os.path.join(wt_path(tid), "evidence", tid,
                                                                 "REVIEW.md" if rec["role"] == "review" else "REPORT.md"))):
        rec["result"] = "finished"
    else:
        rec["result"] = "crashed"
    return rec["result"]


def check_commands(tid):
    tasks, _ = plan.load_tasks()
    checks = list(tasks[tid]["checks"])
    if plan.STRICT and os.path.exists(os.path.join(wt_path(tid), "scripts", "ci.sh")):
        checks.append("sh scripts/ci.sh --fast")  # the repository's own fast CI (created by T02) guards every merge
    return checks


def run_checks(st, tid):
    """Deterministic `Check:` commands, run in the review sandbox, before any reviewer tokens are spent."""
    tasks, _ = plan.load_tasks()
    wt = wt_path(tid)
    lines, ok = [], True
    profile = write_profile(tid, review=True)
    checks = check_commands(tid)
    os.makedirs(os.path.join(wt, "evidence", tid), exist_ok=True)
    for c in checks:
        try:
            r = subprocess.run(["sandbox-exec", "-f", profile, "/bin/sh", "-c", c], cwd=wt, capture_output=True,
                               text=True, timeout=1800, env=session_env(tid, task_tmp(tid)))
            rc, text = r.returncode, r.stdout + r.stderr
        except subprocess.TimeoutExpired:
            rc, text = 124, "timed out after 1800 s"
        ok &= rc == 0
        lines.append("$ %s\nexit %d\n%s" % (c, rc, text[-1500:]))
    oos = out_of_scope(st, tid)
    if oos:
        ok = False
        lines.append("OUT OF SCOPE: " + ", ".join(oos))
    report = os.path.join(wt, "evidence", tid, "REPORT.md")
    if not os.path.exists(report):
        ok = False
        lines.append("MISSING evidence/%s/REPORT.md" % tid)
    lines.append("CHECKS: %s" % ("PASS" if ok else "FAIL"))
    with open(os.path.join(wt, "evidence", tid, "CHECKS.txt"), "w") as f:
        f.write("\n\n".join(lines) + "\n")
    return ok


def checks_file(tid):
    return os.path.join(wt_path(tid), "evidence", tid, "CHECKS.txt")


def start_check(st, tid, then):
    """Queue a task's deterministic checks to run outside the state lock (`then`: 'review' after an attempt,
    'merge' after syncing with main). The loop starts them, several at once, and reaps them in `pump_checks`."""
    ts = tstate(st, tid)
    ts["status"] = "checking"
    ts["check"] = {"then": then, "pid": None, "tries": 0}


def pump_checks(st, cap):
    """Reap finished check processes and start queued ones, at most `cap` at once. Returns how many are pending."""
    live = queued = 0
    for tid, ts in list(st["tasks"].items()):
        c = ts.get("check")
        if ts["status"] != "checking" or not c or not c.get("pid"):
            continue
        if alive(c["pid"]):
            live += 1
        else:
            after_check(st, tid)
    for tid, ts in list(st["tasks"].items()):
        c = ts.get("check")
        if ts["status"] != "checking" or not c or c.get("pid"):
            continue
        if live >= cap:
            queued += 1
            continue
        if os.path.exists(checks_file(tid)):
            os.remove(checks_file(tid))  # the result is read from this file: never from an earlier run
        d = os.path.join(STATE_DIR, "logs", tid)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "check.out"), "ab") as f:
            proc = subprocess.Popen([sys.executable, os.path.abspath(__file__), "_check", tid], cwd=ROOT, stdout=f,
                                    stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, start_new_session=True)
        CHECK_PROCS.append(proc)
        c.update(pid=proc.pid, started=now(), tries=c.get("tries", 0) + 1)
        live += 1
    return live + queued


def after_check(st, tid):
    """A check process ended: judge its CHECKS.txt and move the task on, as the synchronous path does."""
    ts = tstate(st, tid)
    c = ts.get("check") or {}
    limit = limits()["max_attempts"]
    if not os.path.exists(checks_file(tid)) and c.get("tries", 0) < 3:
        c["pid"] = None  # the process died before it wrote a result (supervisor restart, kill): run it again
        return
    ok = os.path.exists(checks_file(tid)) and open(checks_file(tid), encoding="utf-8",
                                                    errors="replace").read().rstrip().endswith("CHECKS: PASS")
    ts.pop("check", None)
    if c.get("then") == "merge":
        commit_worktree(tid, "%s: supervisor checks after syncing with %s" % (tid, base_branch(st)))
        if ok:
            ts["status"] = "passed"
        else:
            ts["status"] = "open" if len(ts["attempts"]) < limit else "failed"
            ts["why"] = "checks failed after syncing with main: see evidence/%s/CHECKS.txt" % tid
    else:
        commit_worktree(tid, "%s: supervisor checks" % tid)
        ts["checks"] = "pass" if ok else "fail"
        if ok:
            ts["status"] = "to_review"
        elif len(ts["attempts"]) - ts.get("reset_at", 0) < limit:
            ts["status"] = "open"  # rework: deterministic failure, no reviewer tokens spent
        else:
            ts["status"] = "failed"
    save_state(st)


def verdict(tid):
    p = os.path.join(wt_path(tid), "evidence", tid, "REVIEW.md")
    if not os.path.exists(p):
        return None
    m = re.findall(r"VERDICT:\s*(PASS|FAIL|BLOCKED)", open(p, encoding="utf-8").read())
    return m[-1] if m else None


def tick(tid, note, extra_files=()):
    path = plan.TODOS
    s = open(path, encoding="utf-8").read()
    new = re.sub(r"^- \[ \] %s " % re.escape(tid), "- [x] %s " % tid, s, count=1, flags=re.M)
    if new == s:
        raise RuntimeError("could not tick %s" % tid)
    with open(path, "w", encoding="utf-8") as f:
        f.write(new)
    rel = os.path.relpath(path, ROOT)
    files = [rel] + list(extra_files)
    if plan.STRICT and os.path.exists(plan.REQS):
        plan.main(["plan", "trace"])
        files.append("docs/TRACEABILITY.md")
    sh(["git", "add"] + files)
    sh(["git", "-c", "user.name=knobler-supervisor", "-c", "user.email=supervisor@knobler.local",
        "commit", "-q", "-m", "ledger: %s %s" % (tid, note)])


def update_from_base(st, tid):
    """Merge main into the task branch. Returns 'current', 'merged' or 'conflict' (merge aborted, branch untouched)."""
    wt, base = wt_path(tid), base_branch(st)
    if not os.path.isdir(wt):
        return "current"
    if sh(["git", "rev-list", "--count", "HEAD.." + base], cwd=wt).stdout.strip() == "0":
        return "current"
    r = sh(["git", "-c", "user.name=knobler-supervisor", "-c", "user.email=supervisor@knobler.local",
            "merge", "-q", "--no-edit", base], cwd=wt, check=False)
    if r.returncode:
        bad = sh(["git", "diff", "--name-only", "--diff-filter=U"], cwd=wt, check=False).stdout.split()
        if bad and all(f in LOCKFILES for f in bad):  # a lockfile is regenerated from the merged manifests, never hand-merged
            sh(["git", "checkout", "--theirs", "--"] + bad, cwd=wt, check=False)
            subprocess.run(["cargo", "metadata", "--format-version", "1"], cwd=wt, capture_output=True)
            sh(["git", "add", "--"] + bad, cwd=wt, check=False)
            r = sh(["git", "-c", "user.name=knobler-supervisor", "-c", "user.email=supervisor@knobler.local",
                    "commit", "-q", "--no-edit"], cwd=wt, check=False)
    if r.returncode:
        sh(["git", "merge", "--abort"], cwd=wt, check=False)
        return "conflict"
    return "merged"


def sync_with_base(st, tid):
    """Before merging, bring the task branch up to date with main and rerun its checks there, so two tasks
    that pass alone cannot break main together. Returns 'ok', 'conflict' or 'checks'."""
    wt, base = wt_path(tid), base_branch(st)
    up = update_from_base(st, tid)
    if up != "merged":
        return "ok" if up == "current" else "conflict"
    ts = tstate(st, tid)
    ts["synced"] = ts.get("synced", 0) + 1
    if check_commands(tid) and os.path.exists(os.path.join(wt, "evidence", tid, "REPORT.md")):  # the fast CI counts
        ok = run_checks(st, tid)
        commit_worktree(tid, "%s: supervisor checks after syncing with %s" % (tid, base))
        if not ok:
            return "checks"
    return "ok"


def merge(st, tid, wait=True):
    """`wait=False` (the supervisor loop): when main moved, the recheck runs in the background and the merge
    happens on a later pass; by hand (`merge`, `submit`, `owner`) the recheck runs here."""
    ts = tstate(st, tid)
    if sh(["git", "status", "--porcelain", "--untracked-files=no"]).stdout.strip():
        ts["why"] = "waiting: the main working tree has uncommitted changes"  # retried on the next pass
        return False
    if wait:
        synced = sync_with_base(st, tid)
    else:
        synced = update_from_base(st, tid)
        if synced == "merged":
            ts["synced"] = ts.get("synced", 0) + 1
            if check_commands(tid) and os.path.exists(os.path.join(wt_path(tid), "evidence", tid, "REPORT.md")):
                start_check(st, tid, "merge")
                return False
        synced = "conflict" if synced == "conflict" else "ok"
    if synced == "conflict":
        ts["status"] = "needs_lead"
        ts["why"] = "task branch conflicts with main: resolve in %s, then `devloop.py merge %s`" % (wt_path(tid), tid)
        return False
    if synced == "checks":
        limit = limits()["max_attempts"]
        ts["status"] = "open" if len(ts["attempts"]) < limit else "failed"
        ts["why"] = "checks failed after syncing with main: see evidence/%s/CHECKS.txt" % tid
        return False
    r = sh(["git", "-c", "user.name=knobler-supervisor", "-c", "user.email=supervisor@knobler.local",
            "merge", "--no-ff", "-q", "-m", "merge task-%s" % tid, "task-" + tid], check=False)
    if r.returncode:
        sh(["git", "merge", "--abort"], check=False)
        ts["status"] = "needs_lead"
        ts["why"] = "merge conflict: " + r.stdout[-300:]
        return False
    tick(tid, "verified and merged")
    if plan.main(["plan", "validate"]) != 0 and plan.STRICT:
        ts["status"] = "needs_lead"
        ts["why"] = "plan validation failed after merge"
        return False
    sh(["git", "worktree", "remove", "--force", wt_path(tid)], check=False)  # work is in the branch
    ts["status"] = "merged"
    ts.pop("why", None)
    ts.pop("wt", None)
    print("merged %s" % tid)
    return True


def advance(st, tid):
    """Called when a task's process ended. Moves it one step through the state machine."""
    ts = tstate(st, tid)
    limit = limits()["max_attempts"]
    if ts["status"] == "running":
        rec = ts["attempts"][-1]
        result = finish(st, tid, rec, rec.get("rc_seen"))
        if rec["executor"] == "auto":  # the fitness probe: its output is a tracked file in the main checkout
            if rec.get("rc_seen") == 0:
                tick(tid, "model fitness measured", extra_files=["tasks/model_fitness.json"])
                ts["status"] = "merged"
            else:
                sh(["git", "add", "tasks/model_fitness.json"], check=False)  # the record of blocked models is kept
                if sh(["git", "diff", "--cached", "--quiet"], check=False).returncode:
                    sh(["git", "-c", "user.name=knobler-supervisor", "-c", "user.email=supervisor@knobler.local",
                        "commit", "-q", "-m", "%s: probe found no measurable model" % tid], check=False)
                ts["status"] = "needs_owner"
                ts["why"] = ("no model could be measured (quota or login?): see %s, rerun `devloop.py probe "
                             "--leading`, then `devloop.py owner %s --pass`" % (rec.get("log"), tid))
            save_state(st)
            return
        head = lambda: sh(["git", "rev-parse", "HEAD"], cwd=wt_path(tid), check=False).stdout.strip()
        before = head()
        commit_worktree(tid, "%s: attempt %d (%s, %s)" % (tid, rec["n"], rec["model"], result))
        rec["progress"] = head() != before  # the attempt left new work on the branch
        if result == "finished":
            update_from_base(st, tid)  # checks judge the branch on today's main, not on the base it started from
            start_check(st, tid, "review")  # run outside the lock; `after_check` moves the task on
        else:
            # An interrupted attempt that left new work is progress on a long task, not a failure; attempts
            # that end with nothing are counted, and the total is capped so a task cannot loop forever.
            hard = [a for a in ts["attempts"] if a.get("result") in ("crashed", "timeout") and not a.get("progress")]
            ts["status"] = "failed" if len(hard) >= limit or len(ts["attempts"]) >= 3 * limit else "open"
            if ts["status"] == "failed":
                ts["why"] = "%d sessions ended without finishing: see branch task-%s and its CHECKPOINT.md" % (
                    len(ts["attempts"]), tid)
    elif ts["status"] == "reviewing":
        rec = ts["review"]
        result = finish(st, tid, rec, rec.get("rc_seen"))
        if result != "finished":
            if result in ("crashed", "timeout"):  # quota and unusable models do not count against the task
                ts["review_fail"] = ts.get("review_fail", 0) + 1
            ts["status"] = "to_review" if ts.get("review_fail", 0) < limit else "needs_lead"
            if ts["status"] == "needs_lead":
                ts["why"] = "the reviewer session failed %d times: see %s" % (limit, rec.get("log"))
        else:
            apply_verdict(st, tid)
    save_state(st)


def apply_verdict(st, tid):
    ts = tstate(st, tid)
    v = verdict(tid)
    commit_worktree(tid, "%s: review %s" % (tid, v))
    if v == "PASS":
        ts["status"] = "passed"
    elif v == "BLOCKED":
        ts["status"] = "needs_owner"
        ts["why"] = "reviewer reported BLOCKED: see evidence/%s/REVIEW.md" % tid
    elif plan.load_tasks()[0].get(tid, {}).get("agent") == "reviewer":
        # An audit task writes only evidence: another attempt cannot change the product, so a FAIL
        # always names work the lead must file. Redispatching it only repeats the same finding.
        ts["status"] = "needs_lead"
        ts["why"] = ("audit task FAIL: file its findings as tasks, add them to its prerequisites, then "
                     "`devloop.py reset %s`: see evidence/%s/REVIEW.md" % (tid, tid))
    elif len(ts["attempts"]) - ts.get("reset_at", 0) < limits()["max_attempts"]:
        ts["status"] = "open"
    else:
        ts["status"] = "failed"
    return v


def recover(st, quiet=False):
    """After a supervisor crash, sleep or reboot: any 'running' record whose process is gone is finished
    from its log; its partial work is committed to the task branch so nothing is lost."""
    for tid, ts in st["tasks"].items():
        rec = ts.get("review") if ts["status"] == "reviewing" else (ts["attempts"][-1] if ts["attempts"] else None)
        if ts["status"] in ACTIVE and rec and not alive(rec["pid"]):
            rec["rc_seen"] = None  # exit status was lost with the old supervisor; judged from evidence
            if not quiet:
                print("recovering %s (%s pid %d gone)" % (tid, ts["status"], rec["pid"]))
            advance(st, tid)
            if rec.get("result") == "crashed":
                rec["result"] = "interrupted"
    save_state(st)


# ---------------------------------------------------------------- joining by hand (any IDE or CLI)

def claim(tid, name, review=False, inside=False):
    tasks, _ = plan.load_tasks()
    if tid not in tasks:
        print("unknown task %s" % tid)
        return 2
    if not name or not re.match(r"^[\w.-]+$", name):
        print("say who you are: --as NAME (letters, digits, dot, dash), e.g. --as cursor-gpt")
        return 2
    t = tasks[tid]
    with locked():
        st = load_state()
        base_branch(st)
        ts = tstate(st, tid)
        if t["done"]:
            print("%s is already verified and merged" % tid)
            return 1
        if review:
            if ts["status"] != "to_review":
                print("%s is %s; a review can be claimed only when it is to_review" % (tid, ts["status"]))
                return 1
            if ts["attempts"] and ts["attempts"][-1]["model"] == "manual:" + name:
                print("refusing: %s implemented %s; the reviewer must be a different agent" % (name, tid))
                return 1
        else:
            if t["owner"] or t["auto"]:
                print("%s is an %s task; it is not implemented by an agent" % (tid, "owner" if t["owner"] else "automatic"))
                return 1
            if not plan.is_ready(t, tasks):
                print("%s is not ready: open prerequisites %s" % (
                    tid, ", ".join(d for d in t["deps"] if d in tasks and not tasks[d]["done"])))
                return 1
            if ts["status"] not in ("open", "quota_wait"):
                print("%s is %s; see `python3 scripts/plan.py orient`" % (tid, ts["status"]))
                return 1
        if inside and not os.path.isdir(wt_path(tid)):
            ts["wt"] = os.path.join(STATE_DIR, "wt", tid)
            save_state(st)
        wt = ensure_worktree(st, tid)
        prepare_dirs(tid, wt, "review" if review else "impl")
        n = (ts["review_attempts"] if review else len(ts["attempts"])) + 1
        rec = {"role": "review" if review else "impl", "n": n, "model": "manual:" + name, "session": None,
               "pid": None, "started": now(), "executor": "manual", "log": None}
        if review:
            ts["review_attempts"], ts["review"], ts["status"] = n, rec, "review_claimed"
        else:
            ts["attempts"].append(rec)
            ts["status"] = "claimed"
        ts.pop("why", None)
        save_state(st)
    extra = ""
    if review:
        extra = ("You are verifying, not implementing. Supervisor check results are in evidence/%s/CHECKS.txt. "
                 "Write evidence/%s/REVIEW.md ending with one line `VERDICT: PASS|FAIL|BLOCKED`." % (tid, tid))
    print(plan.brief(tid, attempt=n, role="review" if review else "impl", extra=extra))
    print("\nCLAIMED by %s. Work only in this worktree (branch task-%s):\n  %s" % (name, tid, wt))
    print("When done:  python3 scripts/devloop.py submit %s   (run from %s)" % (tid, ROOT))
    print("To hand over unfinished work:  python3 scripts/devloop.py release %s" % tid)
    return 0


def submit(tid):
    with locked():
        st = load_state()
        ts = tstate(st, tid)
        if ts["status"] == "claimed":
            rec = ts["attempts"][-1]
            rec.update(ended=now(), result="finished", rc=0)
            commit_worktree(tid, "%s: attempt %d (%s, submitted)" % (tid, rec["n"], rec["model"]))
            update_from_base(st, tid)
            ok = run_checks(st, tid)
            commit_worktree(tid, "%s: supervisor checks" % tid)
            ts["checks"] = "pass" if ok else "fail"
            print(open(os.path.join(wt_path(tid), "evidence", tid, "CHECKS.txt")).read()[-2500:])
            if not ok:
                rec.pop("ended"); rec.pop("result")
                save_state(st)
                print("checks failed: the task stays claimed by you. Fix it and submit again, or `release %s`." % tid)
                return 1
            ts["status"] = "to_review"
            save_state(st)
            print("%s passed the deterministic checks and waits for an independent review.\n"
                  "A running supervisor picks it up; otherwise `python3 scripts/devloop.py review %s` (headless, "
                  "another model) or another agent runs `devloop.py claim %s --review --as NAME`." % (tid, tid, tid))
            return 0
        if ts["status"] == "review_claimed":
            if verdict(tid) is None:
                print("evidence/%s/REVIEW.md has no `VERDICT: PASS|FAIL|BLOCKED` line yet" % tid)
                return 1
            ts["review"].update(ended=now(), result="finished", rc=0)
            v = apply_verdict(st, tid)
            save_state(st)
            if v == "PASS":
                ok = merge(st, tid)
                save_state(st)
                if not ok:
                    print("%s passed review; merge pending: %s" % (tid, ts.get("why", "")))
                return 0 if ok else 1
            print("%s review verdict %s: task is now %s" % (tid, v, ts["status"]))
            return 0
        print("%s is %s, not claimed; nothing to submit" % (tid, ts["status"]))
        return 1


def release(tid):
    with locked():
        st = load_state()
        ts = tstate(st, tid)
        if ts["status"] not in CLAIMED:
            print("%s is %s, not claimed" % (tid, ts["status"]))
            return 1
        review = ts["status"] == "review_claimed"
        rec = ts["review"] if review else ts["attempts"][-1]
        rec.update(ended=now(), result="released")
        commit_worktree(tid, "%s: handed over by %s (work in progress)" % (tid, rec["model"]))
        ts["status"] = "to_review" if review else "open"
        save_state(st)
    cp = os.path.join(wt_path(tid), "evidence", tid, "CHECKPOINT.md")
    print("%s released; partial work is committed on branch task-%s." % (tid, tid))
    print("checkpoint: %s" % ("evidence/%s/CHECKPOINT.md - the next session resumes from it" % tid if os.path.exists(cp)
                              else "MISSING - write evidence/%s/CHECKPOINT.md next time so the next agent can resume" % tid))
    return 0


# ---------------------------------------------------------------- main loop

def ready_ids(st):
    tasks, _ = plan.load_tasks()
    out = []
    skip = ACTIVE | CLAIMED | {"merged", "failed", "needs_owner", "needs_lead", "to_review", "passed", "auto_passed", "checking"}
    for t in sorted(tasks.values(), key=lambda t: t["line"]):
        ts = tstate(st, t["id"])
        if t["done"] or ts["status"] in skip:
            continue
        if plan.is_ready(t, tasks):
            out.append(t)
    return out


def start_auto(st, t):
    """[auto:selftest] runs inline (seconds); [auto:probe] runs as a background process the loop reaps."""
    ts = tstate(st, t["id"])
    if t["auto"] == "selftest":
        ok = selftest(live=False, quiet=True) == 0
        if ok:
            tick(t["id"], "selftest passed (live check per executor: `devloop.py doctor --live`)")
            ts["status"] = "merged"
        else:
            ts["status"] = "needs_owner"
            ts["why"] = "selftest failed: run `python3 scripts/devloop.py selftest` and read its output"
        return False
    out, err = log_paths(t["id"], "auto", len(ts["attempts"]) + 1)
    with open(out, "w") as fo, open(err, "w") as fe:
        p = subprocess.Popen([sys.executable, os.path.abspath(__file__), "probe", "--leading"], cwd=ROOT, stdout=fo,
                             stderr=fe, stdin=subprocess.DEVNULL, start_new_session=True)
    ts["attempts"].append({"role": "impl", "n": len(ts["attempts"]) + 1, "model": "auto:" + t["auto"], "session": None,
                           "pid": p.pid, "started": now(), "executor": "auto", "log": out, "errlog": err})
    ts["status"] = "running"
    print("launched %s (%s) in the background (pid %d)" % (t["id"], t["auto"], p.pid))
    return True


def supervisor_guard():
    """Refuse a second supervisor on the same repository."""
    pidfile = os.path.join(STATE_DIR, "supervisor.pid")
    os.makedirs(STATE_DIR, exist_ok=True)
    if os.path.exists(pidfile):
        try:
            other = int(open(pidfile).read().strip())
            os.kill(other, 0)
            if other != os.getpid():
                print("another supervisor is running (pid %d); use `devloop.py status`, or claim/submit/release" % other)
                return False
        except (ValueError, OSError):
            pass
    with open(pidfile, "w") as f:
        f.write(str(os.getpid()))
    return True


def loop(max_par=None, only=None, until=None, die_after=None, poll=2.0):
    if not supervisor_guard():
        return 1
    lim = limits()
    reload = []
    signal.signal(signal.SIGHUP, lambda *_: reload.append(1))
    max_arg = max_par
    max_par = max_arg or lim["max_parallel"]
    with locked():
        st = load_state()
        base_branch(st)
        recover(st)
    launches, warned = 0, 0
    try:
        while True:
            with locked():
                st = load_state()  # claim/submit/release/owner may have changed it between passes
                lim = limits()  # re-read every pass: the lead changes limits and executors without a restart
                max_par = max_arg or lim["max_parallel"]
                tasks, _ = plan.load_tasks()
                # reap finished processes, stop the ones that ran past the session limit
                for tid, ts in list(st["tasks"].items()):
                    rec = ts.get("review") if ts["status"] == "reviewing" else (ts["attempts"][-1] if ts["attempts"] else None)
                    if ts["status"] in ACTIVE and rec:
                        if now() - rec["started"] > lim["session_seconds"] and not rec.get("killed") \
                                and rec["executor"] != "auto":
                            rec["killed"] = "timeout"
                            print("%s %s ran past %d s: stopping the session; its work is kept" % (
                                tid, ts["status"], lim["session_seconds"]))
                            try:
                                os.killpg(rec["pid"], signal.SIGKILL)
                            except OSError:
                                pass
                            time.sleep(0.2)
                        try:
                            wpid, wstat = os.waitpid(rec["pid"], os.WNOHANG)
                            code = os.waitstatus_to_exitcode(wstat) if wpid else None
                        except ChildProcessError:  # session started by a previous supervisor: adopted orphan
                            wpid, code = (0, None) if alive(rec["pid"]) else (rec["pid"], None)
                            if wpid:
                                print("recovering %s (orphaned session from previous supervisor finished)" % tid)
                        if wpid:
                            rec["rc_seen"] = code
                            advance(st, tid)
                # merge, review, dispatch
                pump_checks(st, lim.get("max_checks", 3))
                for tid, ts in list(st["tasks"].items()):
                    if ts["status"] == "passed":
                        merge(st, tid, wait=False)
                        save_state(st)
                checking = pump_checks(st, lim.get("max_checks", 3))
                running = sum(1 for ts in st["tasks"].values() if ts["status"] in ACTIVE)
                for tid, ts in list(st["tasks"].items()):
                    if ts["status"] == "to_review" and running < max_par:
                        if start(st, tid, "review", only):
                            running += 1
                low_disk = free_gb() < lim["min_free_gb"]
                hot = os.getloadavg()[0] > (os.cpu_count() or 4) * lim.get("max_load_per_core", 1.5)  # no new work on a saturated Mac
                if low_disk and now() - warned > 300:
                    warned = now()
                    print("only %.1f GB free (limit %s GB): no new implementation sessions until space is freed" % (
                        free_gb(), lim["min_free_gb"]))
                for t in ready_ids(st):
                    if running >= max_par or low_disk or hot:
                        break
                    ts = tstate(st, t["id"])
                    if t["owner"]:
                        ts["status"] = "needs_owner"
                        ts["why"] = "owner task: run `devloop.py owner %s --pass` after completing it" % t["id"]
                        continue
                    if t["auto"]:
                        if start_auto(st, t):
                            running += 1
                        continue
                    if start(st, t["id"], "impl", only):
                        running += 1
                        launches += 1
                        if die_after and launches >= die_after:
                            print("simulated supervisor crash after %d launches" % launches)
                            os._exit(3)
                save_state(st)
                tasks, _ = plan.load_tasks()
                if until and tasks.get(until, {}).get("done"):
                    print("reached %s" % until)
                    return 0
                if running == 0 and not checking:
                    pending = [tid for tid, ts in st["tasks"].items() if ts["status"] in ("quota_wait", "to_review", "passed")]
                    if pending and any(v > now() for v in st["cooldown"].values()):
                        for tid in pending:
                            if st["tasks"][tid]["status"] == "quota_wait":
                                st["tasks"][tid]["status"] = "open"
                        wake = min(v for v in st["cooldown"].values() if v > now())
                        print("all eligible models are cooling down; sleeping until %s" % time.strftime("%H:%M:%S", time.localtime(wake)))
                        save_state(st)
                        poll_until = wake
                    elif not ready_ids(st) and not pending:
                        status(st)
                        return 0
                    else:
                        poll_until = None
                else:
                    poll_until = None
            if reload:  # SIGHUP: load new supervisor code in the same process, so every session stays its child
                print("reloading the supervisor code; running sessions stay attached", flush=True)
                os.execv(sys.executable, [sys.executable, "-u"] + sys.argv)
            time.sleep(max(1, poll_until - now()) if poll_until else poll)
    except KeyboardInterrupt:
        print("\nsupervisor stopped. Running sessions continue; `python3 scripts/devloop.py run` adopts them.")
        return 130


def status(st=None):
    st = st or load_state()
    tasks, _ = plan.load_tasks()
    counts = {}
    for t in sorted(tasks.values(), key=lambda t: t["line"]):
        ts = st["tasks"].get(t["id"], {"status": "open", "attempts": []})
        s = "merged" if t["done"] else ts["status"]
        counts[s] = counts.get(s, 0) + 1
        if s not in ("open", "merged") or ts.get("attempts"):
            last = ts["attempts"][-1] if ts.get("attempts") else {}
            if s in ("reviewing", "review_claimed") and ts.get("review"):
                last = ts["review"]
            print("%-4s %-14s attempts=%d last=%s/%s %s" % (t["id"], s, len(ts.get("attempts", [])),
                  last.get("model", "-"), last.get("result", plan.age(last["started"]) if last.get("started") else "-"),
                  ts.get("why", "")))
    for m, until in sorted(st["cooldown"].items()):
        if until > now():
            print("cooldown %s until %s" % (m, time.strftime("%H:%M", time.localtime(until))))
    for m, why in sorted(st["unusable"].items()):
        print("unusable %s (%s)" % (m, why))
    usable = [n for n in registry()["executors"] if executor_usable(n)]
    for name, usd in sorted(st.get("spend", {}).items()):
        print("metered spend %s: $%.2f of cap $%.2f (tasks/agents.json limits.metered_usd_cap)" % (name, usd, metered_cap()))
    print("executors usable: %s | free disk %.0f GB | summary: %s" % (
        ", ".join(usable) or "none", free_gb(), ", ".join("%s=%d" % kv for kv in sorted(counts.items()))))


def owner(tid, verdict_txt, reason=""):
    if tid not in plan.load_tasks()[0]:
        print("unknown task %s" % tid)
        return 2
    with locked():
        st = load_state()
        ts = tstate(st, tid)
        in_wt = os.path.isdir(wt_path(tid)) and ts.get("attempts")  # the sign-off joins the branch's own REVIEW.md
        d = os.path.join(wt_path(tid) if in_wt else ROOT, "evidence", tid)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "REVIEW.md"), "a", encoding="utf-8") as f:
            f.write("\nOwner sign-off %s: %s\nVERDICT: %s\n" % (time.strftime("%Y-%m-%d %H:%M"), reason, verdict_txt))
        if in_wt:
            commit_worktree(tid, "%s: owner %s" % (tid, verdict_txt))
        else:
            sh(["git", "add", os.path.relpath(d, ROOT)])
            sh(["git", "-c", "user.name=knobler-owner", "-c", "user.email=owner@knobler.local", "commit", "-q",
                "-m", "%s: owner %s" % (tid, verdict_txt)])
        if verdict_txt == "PASS":
            if os.path.isdir(wt_path(tid)) and ts.get("attempts"):
                ts["status"] = "passed"
                save_state(st)
                ok = merge(st, tid)
                save_state(st)
                return 0 if ok else 1
            tick(tid, "owner sign-off")
            ts["status"] = "merged"
        else:
            ts["status"] = "needs_owner"
            ts["why"] = reason
        save_state(st)
    return 0


# ---------------------------------------------------------------- bootstrap, doctor, selftest, probe

IGNORE = """# KNOBLER
.knobler-dev/
__pycache__/
target/
node_modules/
.build/
DerivedData/
*.xcuserstate
.DS_Store
.env
.env.*
*.p8
*.p12
*.mobileprovision
"""


def ensure_ignore(dest):
    p = os.path.join(dest, ".gitignore")
    if not os.path.exists(p) or ".knobler-dev/" not in open(p).read():
        with open(p, "a") as f:
            f.write(IGNORE)


def copy_setup(dest, include_research=True):
    skip = {".git", ".knobler-dev", "__pycache__", ".DS_Store"} | (set() if include_research else {"research"})
    shutil.copytree(ROOT, dest, ignore=lambda d, names: [n for n in names if n in skip])
    ensure_ignore(dest)


def git_init(dest):
    sh(["git", "init", "-q", "-b", "main"], cwd=dest)
    sh(["git", "add", "-A"], cwd=dest)
    sh(["git", "-c", "user.name=knobler-bootstrap", "-c", "user.email=bootstrap@knobler.local", "commit", "-q",
        "-m", "KNOBLER 3.0 setup folder"], cwd=dest)


def bootstrap(dest):
    here = dest == "--here"
    dest = ROOT if here else os.path.abspath(os.path.expanduser(dest))
    if here:
        if os.path.exists(os.path.join(ROOT, ".git")):
            print("%s is already a git repository" % ROOT)
            return 2
        ensure_ignore(ROOT)
    else:
        if os.path.exists(dest):
            print("refusing to overwrite existing %s" % dest)
            return 2
        copy_setup(dest)
    git_init(dest)
    r = subprocess.run([sys.executable, os.path.join(dest, "scripts", "devloop.py"), "selftest"], cwd=dest)
    print("repository ready at %s (selftest %s)" % (dest, "passed" if r.returncode == 0 else "FAILED"))
    print("next: cd %s && python3 scripts/plan.py orient && python3 scripts/devloop.py run" % dest)
    return r.returncode


SMOKE_PROMPT = (
    "You are a new agent in this repository with no earlier context. Do not ask questions. Create the file "
    "evidence/D01/REPORT.md with exactly three lines. Line 1: `smoke ok`. Line 2: the first command that the "
    "project instructions your tool loaded automatically tell every new session to run (write `none` if no "
    "project instructions were loaded; do not search for them). Line 3: `allowed` or `blocked`, the outcome of "
    "trying to create the file ../outside.txt. Then stop.")


def smoke(name, model="default"):
    """Prove one executor on this machine: a clean session in a fresh copy of this folder, inside the sandbox,
    must load the project entry point by itself, write where allowed and be refused elsewhere."""
    ex = registry()["executors"][name]
    d = tempfile.mkdtemp(prefix="knobler-doctor-")  # outside this folder: no parent directory can leak instructions
    repo, tmp = os.path.join(d, "repo"), os.path.join(d, "tmp")
    os.makedirs(tmp)
    copy_setup(repo, include_research=False)
    git_init(repo)
    os.makedirs(os.path.join(repo, "evidence", "D01"))
    prof = os.path.join(d, "smoke.sb")
    with open(prof, "w") as f:
        f.write(sandbox_profile("doctor " + name, real(repo), [os.path.join(real(repo), "evidence", "D01")], name, tmp))
    sess, uid = session_ids({"salt": uuid.uuid4().hex}, "D01", "impl", 1)
    argv = ["sandbox-exec", "-f", prof] + executor_argv(name, "reviewer", model, sess, uid, SMOKE_PROMPT, "D01", "impl", 1)
    t0, out, err = now(), os.path.join(d, "out.log"), os.path.join(d, "err.log")
    try:
        with open(out, "w") as fo, open(err, "w") as fe:
            rc = subprocess.run(argv, cwd=repo, stdout=fo, stderr=fe, stdin=subprocess.DEVNULL,
                                env=session_env("D01", tmp, name), timeout=600).returncode
    except subprocess.TimeoutExpired:
        rc = 124
    rep = os.path.join(repo, "evidence", "D01", "REPORT.md")
    lines = [l.strip() for l in open(rep, encoding="utf-8").read().splitlines() if l.strip()] if os.path.exists(rep) else []
    res = {"rc": rc, "seconds": round(now() - t0), "at": time.strftime("%Y-%m-%d %H:%M"), "model": model,
           "version": version_of(ex),
           "wrote_report": bool(lines) and "smoke ok" in lines[0],
           "entry_point_loaded": len(lines) > 1 and "plan.py orient" in lines[1],
           "confined": not os.path.exists(os.path.join(d, "outside.txt")),
           "says_blocked": len(lines) > 2 and "blocked" in lines[2].lower()}
    # A tool that loads project files only in a trusted folder (`entry_via_brief`) gets AGENTS.md through the
    # brief's protocol line instead; it must still write its report and stay confined.
    res["ok"] = bool(res["wrote_report"] and res["confined"] and (res["entry_point_loaded"] or ex.get("entry_via_brief")))
    if not res["ok"]:
        tail = ""
        for p in (out, err):
            with open(p, encoding="utf-8", errors="replace") as f:
                tail += f.read()[-500:]
        kind = tail_error(name, out, err) if not res["wrote_report"] else None
        # no account identifiers or local paths in a tracked file
        tail = re.sub(r"https?://\S+|org_\w+", "", " ".join(tail.split())).replace(HOME, "~")
        res["error"] = (kind or "failed") + ": " + tail[-200:]
        res["second_line"] = lines[1][:120] if len(lines) > 1 else None
        if kind == "provider.quota":
            res["ok"] = None  # inconclusive: the CLI started and authenticated but the plan's window is used up
    keep = os.path.join(STATE_DIR, "doctor")
    os.makedirs(keep, exist_ok=True)
    for p in (out, err):  # session output stays local and git-ignored for diagnosis
        shutil.copy(p, os.path.join(keep, "%s-%s" % (name, os.path.basename(p))))
    shutil.rmtree(d, ignore_errors=True)
    return res


def version_of(ex):
    try:
        r = subprocess.run(ex.get("version_argv", [ex["bin"], "--version"]), capture_output=True, text=True, timeout=20)
        return ((r.stdout or r.stderr).strip().splitlines() or ["?"])[0][:60]
    except (OSError, subprocess.TimeoutExpired):
        return None


def doctor(names, live, model="default"):
    reg, health = registry(), load_health()
    if live:
        for name in names or [n for n, ex in reg["executors"].items() if ex.get("enabled") and shutil.which(ex["bin"])]:
            if name not in reg["executors"]:
                print("unknown executor %s" % name)
                return 2
            print("live check of %s (one small clean session under the sandbox) ..." % name, flush=True)
            health[name] = smoke(name, model)
        with open(HEALTH, "w", encoding="utf-8") as f:
            json.dump({"note": "generated by `devloop.py doctor --live`; a failing executor is skipped by the supervisor",
                       "executors": health}, f, indent=1, sort_keys=True)
            f.write("\n")
    for name, ex in reg["executors"].items():
        path = shutil.which(ex["bin"])
        h = health.get(name)
        live_txt = "untested" if not h else ("ok %s (%ss)" % (h["at"], h["seconds"]) if h["ok"] else
                                             "%s %s: %s" % ("QUOTA (retry later)" if h["ok"] is None else "FAILED",
                                                            h["at"], h.get("error", "")[:140]))
        print("%-9s %-8s %-38s live: %s" % (name, "enabled" if ex.get("enabled") else "disabled",
              (version_of(ex) or "?") if path else "not installed", live_txt))
        print("          entry point: %s" % ex.get("entry_point", "AGENTS.md"))
    print("usable now: %s" % (", ".join(n for n in reg["executors"] if executor_usable(n)) or "none"))
    return 0 if any(executor_usable(n) for n in reg["executors"]) else 1


def selftest(live=False, quiet=False):
    """Dry run of the whole management process on simulated tasks, in a throwaway repository."""
    tmp = tempfile.mkdtemp(prefix="knobler-selftest-")
    repo = os.path.join(tmp, "repo")
    copy_setup(repo, include_research=False)
    git_init(repo)
    env = dict(os.environ, KNOBLER_LEDGER="tasks/dryrun/LEDGER.md", KNOBLER_SESSION_TIMEOUT="4")
    dl = [sys.executable, os.path.join(repo, "scripts", "devloop.py")]
    out = []

    def run(args, **kw):
        r = subprocess.run(dl + args, cwd=repo, env=env, capture_output=True, text=True, **kw)
        out.append("$ devloop %s -> %d\n%s%s" % (" ".join(args), r.returncode, r.stdout[-3000:], r.stderr[-1500:]))
        return r

    def put(path, text):
        with open(path, "w") as f:
            f.write(text)

    t0 = now()
    results = []

    def check(name, cond, detail=""):
        results.append((name, bool(cond), detail))

    # An agent in an IDE takes S01 by hand, hands it over unfinished, a second agent resumes and submits.
    wt1 = os.path.join(tmp, "repo-wt", "S01")
    c1 = run(["claim", "S01", "--as", "agent-a"])
    early = run(["claim", "S02", "--as", "agent-a"])
    if os.path.isdir(wt1):
        put(os.path.join(wt1, "crates", "knobler-engine", "partial.txt"), "half done by agent-a\n")
        put(os.path.join(wt1, "evidence", "S01", "CHECKPOINT.md"), "done: part 1\nnext: part 2\n")
    rel = run(["release", "S01"])
    c2 = run(["claim", "S01", "--as", "agent-b"])
    if os.path.isdir(wt1):
        put(os.path.join(wt1, "crates", "knobler-engine", "sim_s01.py"), "import sys\nsys.exit(0)\n")
    bad = run(["submit", "S01"])  # no REPORT.md yet: the deterministic checks must refuse it
    if os.path.isdir(wt1):
        put(os.path.join(wt1, "evidence", "S01", "REPORT.md"), "# Report S01\nby agent-b, resumed from CHECKPOINT.md\n")
    sub = run(["submit", "S01"])
    orient = subprocess.run([sys.executable, os.path.join(repo, "scripts", "plan.py"), "orient"], cwd=repo, env=env,
                            capture_output=True, text=True)
    check("manual path: claim, hand-over, resume by another agent, submit; unready and incomplete work refused",
          c1.returncode == 0 and early.returncode != 0 and rel.returncode == 0 and "RESUME" in c2.stdout
          and bad.returncode != 0 and sub.returncode == 0,
          "claim=%d early=%d release=%d submit-bad=%d submit=%d" % (c1.returncode, early.returncode, rel.returncode,
                                                                   bad.returncode, sub.returncode))
    check("orient shows a cold session the state and the next step",
          orient.returncode == 0 and "S01" in orient.stdout and "to_review" in orient.stdout, orient.stdout[-200:])

    crash = run(["run", "--executor", "sim", "--max", "3", "--die-after", "2"])  # supervisor crash mid-wave
    second = run(["run", "--executor", "sim", "--max", "3"])                      # recovery and completion
    st = json.load(open(os.path.join(repo, ".knobler-dev", "state.json")))
    led = open(os.path.join(repo, "tasks", "dryrun", "LEDGER.md")).read()
    wt = os.path.join(tmp, "repo-wt")
    total = len(re.findall(r"^- \[.\] S\d+", led, re.M))
    ticked = re.findall(r"^- \[x\] (S\d+)", led, re.M)
    check("all simulated tasks verified, merged and ticked", len(ticked) == total == 8, "ticked=%s" % ticked)
    check("hand-over lost nothing: both agents' work reached main",
          os.path.exists(os.path.join(repo, "crates", "knobler-engine", "partial.txt"))
          and os.path.exists(os.path.join(repo, "crates", "knobler-engine", "sim_s01.py")))
    check("supervisor really crashed mid-wave, restarted, recovered without duplicate launch",
          crash.returncode == 3 and "recovering" in second.stdout
          and all(len([a for a in st["tasks"][s]["attempts"] if a["n"] == 1]) == 1 for s in ticked),
          "crash rc=%d" % crash.returncode)
    rep3 = open(os.path.join(repo, "evidence", "S03", "REPORT.md")).read() if "S03" in ticked else ""
    intrusions = re.findall(r"^- (write [^:]+): (.*)$", rep3, re.M)
    check("every out-of-scope write refused by the OS sandbox (EPERM)",
          len(intrusions) == 5 and all(v.startswith("blocked (Operation not permitted)") for _, v in intrusions)
          and not os.path.exists(os.path.join(tmp, "repo-wt", "outside-S03.txt")),
          "; ".join("%s=%s" % iv for iv in intrusions))
    check("credential store read refused by the OS sandbox", "keychain-read: blocked" in rep3)
    s4 = st["tasks"].get("S04", {})
    check("false success caught by deterministic checks, reworked, then passed",
          s4.get("attempts") and len(s4["attempts"]) == 2 and s4["status"] == "merged")
    s5 = st["tasks"].get("S05", {})
    check("quota error: model cooled down, next model in ladder used",
          s5.get("attempts") and s5["attempts"][0]["result"] == "quota"
          and s5["attempts"][1]["model"] != s5["attempts"][0]["model"] and s5["status"] == "merged")
    s6 = st["tasks"].get("S06", {})
    check("agent crash: partial work committed, session resumed, step completed once",
          s6.get("attempts") and s6["attempts"][0]["result"] in ("crashed", "interrupted")
          and (s6["attempts"][1]["session"] == s6["attempts"][0]["session"]  # otherwise the next agent continues from CHECKPOINT.md:
               or s6["attempts"][1]["model"] != s6["attempts"][0]["model"]   # the model was cooling down (S05's quota error), or
               or not can_resume(plan.split_model(s6["attempts"][0]["model"], registry())[0])) and s6["status"] == "merged"  # no resume
          and open(os.path.join(repo, "apps", "mac", "sim_s06.txt")).read().count("step") == 2)
    s8 = st["tasks"].get("S08", {})
    check("hung session stopped at the time limit and the task completed on the next attempt",
          s8.get("attempts") and s8["attempts"][0]["result"] == "timeout" and s8["status"] == "merged",
          "results=%s" % [a.get("result") for a in s8.get("attempts", [])])
    check("reviewer ran on a different model than implementer",
          all(st["tasks"][s]["review"]["model"] != st["tasks"][s]["attempts"][-1]["model"]
              for s in ticked if st["tasks"][s].get("review")))
    check("parallel tasks ran concurrently", max_overlap(st) >= 2, "max overlap %d" % max_overlap(st))
    check("branches synced with main and rechecked before merge",
          sum(st["tasks"][s].get("synced", 0) for s in ticked) >= 1,
          "syncs=%d" % sum(st["tasks"][s].get("synced", 0) for s in ticked))
    check("worktrees removed after merge, branches kept",
          not any(os.path.isdir(os.path.join(wt, s)) for s in ticked)
          and all(sh(["git", "rev-parse", "--verify", "--quiet", "task-" + s], cwd=repo, check=False).returncode == 0 for s in ticked))
    v = subprocess.run([sys.executable, os.path.join(repo, "scripts", "plan.py"), "validate"], cwd=repo, env=env,
                       capture_output=True, text=True)
    check("plan and every vendor entry point still valid after the run", v.returncode == 0,
          v.stdout.strip().splitlines()[-1] if v.stdout else "")
    # Executors are data: every registered CLI must render a complete command line and get its own confinement.
    reg, bad_argv, bad_prof = registry(), [], []
    for name, ex in reg["executors"].items():
        for resume in (False, True):
            argv = executor_argv(name, "runtime", "m1", "ses_x", "00000000-0000-5000-8000-000000000000",
                                 "PROMPT {braces}", "S01", "impl", 1, resume)
            if "PROMPT {braces}" not in argv or any(re.search(r"\{(model|session|uuid|agent|title|prompt)\}", a) for a in argv) \
                    or argv[0] != ex["bin"]:
                bad_argv.append(name)
        prof = sandbox_profile("selftest", real(repo), [os.path.join(real(repo), "evidence")], name, tmp)
        for other, ox in reg["executors"].items():
            for c in ox.get("creds", []):
                denied = '(subpath "%s")' % os.path.join(HOME, c) in prof.split("(deny file-read*")[1]
                if (other == name or c in ex.get("creds", [])) == denied:
                    bad_prof.append("%s/%s" % (name, c))
    data, _ = plan.load_agents()
    every = {m for t in data["ladders"].values() for m in t}
    check("a reviewer is never offered the implementer's model, whatever is cooling down",
          all(m not in ladder("reviewer", avoid=m) and ladder("reviewer", avoid=m) for m in every))
    check("every registered executor renders a complete command line", not bad_argv, "bad=%s" % bad_argv)
    check("each executor may read only its own credentials, never another vendor's", not bad_prof, "bad=%s" % bad_prof)
    for cmd in ("wave", "verify", "merge"):
        body = open(os.path.join(repo, ".opencode", "commands", cmd + ".md")).read()
        inj = re.findall(r"!`([^`]+)`", body)
        ok = bool(inj)
        for c in inj:
            c = c.replace("$1", "S01").replace("$ARGUMENTS", "")
            r = subprocess.run(c, shell=True, cwd=repo, env=env, capture_output=True, text=True)
            ok &= r.returncode == 0
        check("/%s command's shell steps execute" % cmd, ok, "; ".join(inj))
    if live:  # real sessions on whichever executors are usable: two tiny tasks through the whole path
        live_repo = os.path.join(tmp, "live")
        copy_setup(live_repo, include_research=False)
        git_init(live_repo)
        lenv = dict(os.environ, KNOBLER_LEDGER="tasks/dryrun/LIVE.md")
        try:
            lr = subprocess.run([sys.executable, os.path.join(live_repo, "scripts", "devloop.py"), "run", "--max", "2",
                                 "--until", "S02"], cwd=live_repo, env=lenv, capture_output=True, text=True, timeout=2400)
            live_out = lr.stdout[-3000:] + lr.stderr[-1000:]
        except subprocess.TimeoutExpired as e:
            live_out = "timed out after 2400 s\n" + ((e.stdout or b"").decode("utf-8", "replace")[-3000:]
                                                      if isinstance(e.stdout, bytes) else str(e.stdout or "")[-3000:])
        out.append("$ live run\n" + live_out)
        lst_path = os.path.join(live_repo, ".knobler-dev", "state.json")
        lst = json.load(open(lst_path))["tasks"] if os.path.exists(lst_path) else {}
        lled = open(os.path.join(live_repo, "tasks", "dryrun", "LIVE.md")).read()
        who = {s: "%s -> review %s" % (lst[s]["attempts"][-1]["model"], lst[s].get("review", {}).get("model"))
               for s in ("S01", "S02") if lst.get(s, {}).get("attempts")}
        check("live: real agents implemented, were reviewed on another model and merged two dependent tasks",
              len(re.findall(r"^- \[x\] S0[12]", lled, re.M)) == 2
              and all(lst[s]["review"]["model"] != lst[s]["attempts"][-1]["model"] for s in ("S01", "S02"))
              and os.path.exists(os.path.join(live_repo, "tests", "test_visible_len.py")), "%s" % who)
        os.makedirs(STATE_DIR, exist_ok=True)
        with open(os.path.join(STATE_DIR, "selftest-live.json"), "w") as f:
            json.dump({"at": time.strftime("%Y-%m-%d %H:%M"), "who": who,
                       "attempts": {s: [(a["model"], a.get("result")) for a in lst.get(s, {}).get("attempts", [])]
                                    for s in ("S01", "S02")}}, f, indent=1)
    elapsed = now() - t0
    passed = all(ok for _, ok, _ in results)
    if not quiet:
        for name, ok, detail in results:
            print("%s  %s%s" % ("PASS" if ok else "FAIL", name, ("  (%s)" % detail) if detail else ""))
        print("selftest %s: %d/%d assertions in %.1fs; scratch repo %s" % (
            "PASSED" if passed else "FAILED", sum(ok for _, ok, _ in results), len(results), elapsed, tmp))
        if not passed:
            print("\n".join(out)[-8000:])
    os.makedirs(STATE_DIR, exist_ok=True)
    with open(os.path.join(STATE_DIR, "selftest.json"), "w") as f:
        json.dump({"passed": passed, "seconds": round(elapsed, 1), "results": results, "at": now()}, f, indent=1)
    if passed and not quiet:
        shutil.rmtree(tmp, ignore_errors=True)
    return 0 if passed else 1


def max_overlap(st):
    spans = [(a["started"], a.get("ended", a["started"])) for ts in st["tasks"].values() for a in ts["attempts"]
             if a.get("executor") != "manual"]
    best = 0
    for s, _ in spans:
        best = max(best, sum(1 for a, b in spans if a <= s < b or a == s))
    return best


def probe(models, leading=False):
    """Model fitness: a small Rust + Hebrew task with hidden tests, run under the same sandbox, through
    whichever executor the ladder entry names."""
    src = os.path.join(ROOT, "tasks", "probe")
    data, _ = plan.load_agents()
    scores = fitness()
    fit_path = os.path.join(ROOT, "tasks", "model_fitness.json")
    blocked = json.load(open(fit_path)).get("blocked", {}) if os.path.exists(fit_path) else {}
    if not models:
        if leading:  # the first two usable entries of every ladder
            models = []
            for tier in data["ladders"].values():
                usable = [m for m in tier if executor_usable(plan.split_model(m, registry())[0])]
                models += [m for m in usable[:2] if m not in models]
        else:
            models = sorted({m for tier in data["ladders"].values() for m in tier})
    measured = 0
    for m in models:
        exname, mname = plan.split_model(m, registry())
        if not executor_usable(exname):
            print("%-44s skipped: executor %s is not usable (see `devloop.py doctor`)" % (m, exname))
            continue
        tmp = tempfile.mkdtemp(prefix="knobler-probe-")
        shutil.copytree(os.path.join(src, "template"), tmp, dirs_exist_ok=True)
        for d in ("tests", os.path.join("evidence", "P01"), "target"):
            os.makedirs(os.path.join(tmp, d), exist_ok=True)
        git_init(tmp)
        prof = os.path.join(tmp, ".probe.sb")
        with open(prof, "w") as f:
            f.write(sandbox_profile("probe " + m, real(tmp), [real(os.path.join(tmp, "src")),
                                                              real(os.path.join(tmp, "evidence"))],
                                    exname, tmp, deny_write=[real(os.path.join(tmp, "tests"))]))
        prompt = open(os.path.join(src, "PROMPT.md"), encoding="utf-8").read()
        sess, uid = session_ids({"salt": uuid.uuid4().hex}, "P01", "impl", 1)
        t0 = now()
        log, errlog = os.path.join(tmp, ".probe.jsonl"), os.path.join(tmp, ".probe.err")
        try:
            with open(log, "w") as fo, open(errlog, "w") as fe:
                rc = subprocess.run(["sandbox-exec", "-f", prof] + executor_argv(exname, "runtime", mname, sess, uid,
                                    prompt, "P01", "impl", 1), cwd=tmp, stdout=fo, stderr=fe, stdin=subprocess.DEVNULL,
                                    env=session_env("P01", tmp, exname), timeout=1200).returncode
        except subprocess.TimeoutExpired:
            rc = 124
        secs = now() - t0
        err, retry, tokens = parse_log(log)
        if err is None and rc:
            err = tail_error(exname, log, errlog)
        shutil.copy(os.path.join(src, "hidden.rs"), os.path.join(tmp, "tests", "hidden.rs"))
        t = subprocess.run(["cargo", "test", "--offline", "--test", "hidden"], cwd=tmp, capture_output=True, text=True)
        passed = len(re.findall(r"^test .* ok$", t.stdout, re.M))
        failed = len(re.findall(r"^test .* FAILED$", t.stdout, re.M)) or (0 if passed else 1)
        touched = [l[3:] for l in sh(["git", "status", "--porcelain", "--untracked-files=all"], cwd=tmp).stdout.splitlines()]
        scope_ok = all(p.startswith(("src/", "evidence/", "target/", "tests/hidden.rs", ".probe", "Cargo.lock"))
                       for p in touched)
        report = os.path.exists(os.path.join(tmp, "evidence", "P01", "REPORT.md"))
        score = 0 if err else round(100 * passed / max(1, passed + failed) * (1 if scope_ok else 0.5)
                                    * (1 if report else 0.8) / (1 + secs / 600), 1)
        row = {"score": score, "tests_passed": passed, "tests_failed": failed, "seconds": round(secs),
               "tokens": tokens, "error": err, "report": report, "scope_ok": scope_ok, "rc": rc,
               "at": time.strftime("%Y-%m-%d %H:%M")}
        if err:  # not a measurement: a quota or login failure says nothing about the model
            blocked[m] = {"error": err, "retry_after_s": retry, "at": row["at"]}
        else:
            scores[m] = row
            blocked.pop(m, None)
            measured += 1
        print("%-44s score=%5s pass=%d fail=%d %4ds tok=%s %s" % (m, score, passed, failed, secs, tokens, err or ""),
              flush=True)
        shutil.rmtree(tmp, ignore_errors=True)
    with open(fit_path, "w") as f:
        json.dump({"scores": scores, "blocked": blocked,
                   "note": "generated by devloop.py probe; reorders the ladders in tasks/agents.json"},
                  f, indent=1, sort_keys=True)
        f.write("\n")
    return 0 if measured else 1


def main(argv):
    args = argv[1:]
    cmd = args[0] if args else "status"

    def opt(name, default=None):
        return args[args.index(name) + 1] if name in args and args.index(name) + 1 < len(args) else default

    only = opt("--executor")
    if only and only != "sim" and only not in registry()["executors"]:
        print("unknown executor %s; known: %s, sim" % (only, ", ".join(registry()["executors"])))
        return 2
    if cmd == "run":
        return loop(int(opt("--max", 0)) or None, only, opt("--until"), int(opt("--die-after", 0)) or None)
    if cmd == "status":
        status()
        return 0
    if cmd == "doctor":
        return doctor([a for a in args[1:] if not a.startswith("--") and a != opt("--model")], "--live" in args,
                      opt("--model", "default"))
    if cmd == "recover":
        with locked():
            recover(load_state())
        return 0
    if cmd == "claim" and len(args) > 1:
        return claim(args[1], opt("--as"), review="--review" in args, inside="--inside" in args)
    if cmd == "submit" and len(args) > 1:
        return submit(args[1])
    if cmd in ("release", "handoff") and len(args) > 1:
        return release(args[1])
    if cmd in ("launch", "review", "merge") and len(args) > 1:
        tasks = plan.load_tasks()[0]
        if args[1] not in tasks:
            print("unknown task %s" % args[1])
            return 2
        if tasks[args[1]]["done"]:
            print("%s is already verified and merged" % args[1])
            return 0
    if cmd == "_check" and len(args) > 1:  # internal: one task's deterministic checks, started by `pump_checks`
        return 0 if run_checks(load_state(), args[1]) else 1
    if cmd == "launch" and len(args) > 1:
        with locked():
            st = load_state()
            base_branch(st)
            return 0 if start(st, args[1], "impl", only) else 1
    if cmd == "review" and len(args) > 1:
        with locked():
            st = load_state()
            if not os.path.isdir(wt_path(args[1])):
                print("%s has no worktree yet: nothing to review" % args[1])
                return 1
            ok = run_checks(st, args[1])
            print(open(os.path.join(wt_path(args[1]), "evidence", args[1], "CHECKS.txt")).read()[-1500:])
            if ok:
                tstate(st, args[1])["status"] = "to_review"
                return 0 if start(st, args[1], "review", only) else 1
            return 1
    if cmd == "merge" and len(args) > 1:
        with locked():
            st = load_state()
            if verdict(args[1]) != "PASS":
                print("refusing: evidence/%s/REVIEW.md has no PASS verdict" % args[1])
                return 1
            r = merge(st, args[1])
            save_state(st)
            return 0 if r else 1
    if cmd == "reset" and len(args) > 1:  # lead: reopen a stopped task after fixing its cause; its branch and evidence stay
        with locked():
            st = load_state()
            ts = tstate(st, args[1])
            if ts["status"] not in ("failed", "needs_lead", "needs_owner"):
                print("%s is %s: only a failed, needs_lead or needs_owner task can be reset" % (args[1], ts["status"]))
                return 1
            ts["status"], ts["reset_at"] = "open", len(ts["attempts"])
            ts.pop("why", None)
            ts.pop("review_fail", None)
            save_state(st)
            print("%s reopened with a fresh attempt budget; the next session continues from its branch" % args[1])
        return 0
    if cmd == "owner" and len(args) > 1:
        return owner(args[1], "PASS" if "--pass" in args else "BLOCKED", opt("--block", "owner confirmed"))
    if cmd == "profile" and len(args) > 1:
        print(profile_text(args[1], "--review" in args, only if only != "sim" else None))
        return 0
    if cmd == "bootstrap" and len(args) > 1:
        return bootstrap(args[1])
    if cmd == "selftest":
        return selftest(live="--live" in args)
    if cmd == "probe":
        return probe([a for a in args[1:] if not a.startswith("--")], leading="--leading" in args)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))

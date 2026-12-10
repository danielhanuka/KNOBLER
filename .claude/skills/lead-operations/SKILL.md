---
name: lead-operations
description: Operate the KNOBLER development supervisor as lead or owner - run waves, add or check agent executors from any vendor, resolve needs_lead and needs_owner, review, merge, change contracts, edit the ledger. Use when asked to continue, drive or unblock KNOBLER development rather than to implement one task.
---

# Lead operations

The supervisor `scripts/devloop.py` is code: it dispatches, confines, checks, reviews, merges and ticks. The lead handles only what it escalates. Start with `python3 scripts/plan.py orient`.

## Daily loop

```bash
python3 scripts/plan.py validate          # must print 0 errors
python3 scripts/devloop.py doctor         # which executors are installed, enabled and proven
python3 scripts/devloop.py run            # dispatch ready tasks until nothing is runnable (Ctrl-C is safe)
python3 scripts/devloop.py status         # states, attempts, cooldowns, why a task is stuck
```

`run --max N` sets parallel sessions (default in `tasks/agents.json` limits); `run --executor NAME` uses one vendor only; `run --until ID` stops at a task. Real sessions spend the owner's quota under D-01; `--executor sim` spends nothing.

## States and what to do

| State | Meaning | Action |
|---|---|---|
| `running`, `reviewing` | a sandboxed session is alive | wait; it is stopped at the session limit and resumed |
| `claimed`, `review_claimed` | an agent in an IDE holds it | wait, or `devloop.py release ID` if it is abandoned |
| `to_review`, `passed` | waiting for reviewer or merge | the loop does it; by hand: `devloop.py review ID`, `devloop.py merge ID` |
| `quota_wait` | every eligible model is cooling down | wait, or enable another executor |
| `needs_owner` | owner task, device step or BLOCKED verdict | owner acts, then `devloop.py owner ID --pass` or `--block "reason"` |
| `needs_lead` | merge conflict, no usable model, validation failed | read `why` in `status`; fix; `devloop.py merge ID` or relaunch |
| `failed` | attempts exhausted | read `evidence/ID/CHECKS.txt` and `REVIEW.md` on branch `task-ID`; split or reword the task or fix the cause, then `devloop.py reset ID` (also reopens `needs_lead` and `needs_owner`) |

## Executors (any vendor)

- `tasks/executors.json` is the registry: command line, model flag, sandbox allowances, quota and auth patterns. Adding a CLI is a new entry, no code.
- `python3 scripts/devloop.py doctor --live [NAME]` runs one small clean session under the sandbox and records in `tasks/executor_health.json` whether it loaded the project entry point by itself, wrote where allowed and was refused elsewhere. A failing executor is skipped automatically.
- `tasks/agents.json` ladders list `executor:model` per tier. `python3 scripts/devloop.py probe --leading` measures fitness and reorders them. Only plans the owner already pays for (D-01); unknown or metered billing is never added.
- An agent with no headless CLI joins by hand: `devloop.py claim ID --as NAME` → work → `devloop.py submit ID`; review likewise with `--review`.

## Entry points (one source)

`AGENTS.md` is the only hand-written instruction file. `CLAUDE.md` imports it; `.gemini/settings.json` points Gemini CLI at it; skills are written once under `.agents/skills/` and mirrored by `python3 scripts/plan.py gen`, which also writes the OpenCode agent files from `tasks/agents.json`. `validate` fails on any drift. Never edit a generated file.

## Editing the plan

- Ledger row grammar is exact: `- [ ] ID (prereqs) agent | REQ: ids | paths: globs — Work. Accept: observable check.` Optional trailing `Check:` with backticked commands.
- Every task cites a requirement, every requirement has a task, concurrent tasks never share a path, a gate depends on every task of its phase. Run `validate`, then `python3 scripts/plan.py trace`.
- A requirement change goes into `docs/REQUIREMENTS.md` first, then the task. Owner decisions go into `docs/DECISIONS.md` with a date.

## Contract change after `kcp-v0-frozen`

An agent proposes the diff in its `REPORT.md` and stops. The lead opens a `contracts` task. Additive changes merge first and consumers rebase; a breaking change needs a new major version, updated fixtures and a note to every consuming task.

## Never

Tick a box by hand for work that has no PASS review, merge with failing checks, hand-merge a lockfile, delete a worktree or branch that holds unmerged work, or let a session spend beyond D-01.

## Lead session helpers (Claude Code)

- Subagents in `.claude/agents/`, each on the cheapest model that fits: `scout` (haiku, lookups), `log-triage` (sonnet, diagnose a stopped task from log tails), `plan-architect` (opus, contract and ledger change analysis). All read-only; launch independent ones in one message so they run in parallel. They do not replace the cross-model reviewer of `devloop.py`.
- Shared memory: read `.agents/memory/INDEX.md` at the start, add a `LEAD_LOG.md` entry at the end, copy `MEMORY:` lines from merged `REPORT.md` files (rules: `.agents/memory/README.md`).
- Usage: `python3 scripts/dev/usage.py --timeline` (tokens, cache hit rate, 5 min and 1 h writes, estimated cost for this project's Claude Code sessions); `--log FILE` for a supervised session log.
- Cache: keep `AGENTS.md`, skills and agent files unchanged during a wave; an edit rewrites the cached prefix of every later session.

<!-- GENERATED mirror of .agents/skills/lead-operations/SKILL.md by `scripts/plan.py gen`. Edit the source. -->

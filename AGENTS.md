# KNOBLER 3.0 — instructions for every agent

This is the one instruction file of the project. Every tool reaches it through its own official entry point (`CLAUDE.md` imports it, `.gemini/settings.json` names it, Codex, OpenCode, Cursor, Grok and others load `AGENTS.md` natively). Do not copy its content elsewhere.

KNOBLER is a private, local-first platform owned by one person: a Rust daemon that orchestrates AI coding agents under policy, with Hebrew-first Mac, iPhone and web clients, a full IDE, an Academy and a gated self-improvement loop. It is built by many agents from different vendors working in parallel, each on one task, coordinated by a deterministic supervisor.

## First command, always

```bash
python3 scripts/plan.py orient
```

It reads the ledger, git and the supervisor state and prints where the project stands, what is in flight, what is ready and what you should do in the place you are in (seed folder, main checkout or a task worktree). Trust it over any prose, including this file. You need no memory of earlier sessions: everything that matters is in git, `evidence/` and the ledger.

## How work reaches you

1. **A supervisor launched you with a task brief.** The brief is your whole assignment: role, write paths, work, acceptance, requirements, documents to consult. Do it and stop.
2. **You are in an IDE or CLI and want to take a task.** `python3 scripts/devloop.py claim ID --as YOUR-NAME` prints the brief and a worktree; work only there; `python3 scripts/devloop.py submit ID` runs the checks and queues an independent review. Cannot finish? `python3 scripts/devloop.py release ID` keeps your work and checkpoint for the next agent. If your tool cannot write outside the workspace, add `--inside` to `claim`.
3. **You are asked to drive or unblock development** (lead or owner session): follow `.agents/skills/lead-operations/SKILL.md`. `python3 scripts/devloop.py run` dispatches ready tasks to every proven executor; `devloop.py doctor` lists them.
4. **You are asked to audit or improve the plan itself:** you may edit documents, `tasks/` and `scripts/`, then `python3 scripts/plan.py gen && python3 scripts/plan.py validate && python3 scripts/plan.py trace && python3 scripts/devloop.py selftest` must pass. Do not write product code in such a session.

Useful: `python3 scripts/plan.py ready | waves | brief ID | scope ID`, `python3 scripts/devloop.py status | selftest`. Do not invent root build or test commands: each task's `Accept:` and `Check:` are authoritative. Real sessions spend the owner's quota under D-01; `--executor sim` and `selftest` spend nothing.

## Working rules

1. One task per session, in the worktree and branch `task-<ID>` made for it. Write only inside the task's `paths` and `evidence/<ID>/`. Never create a second worktree for a task that has one.
2. Read only what the brief or a contract names. Sessions are token-lean by design; do not bulk-read `docs/` or `research/`.
3. Build against the contract, the mock server (`tools/kcp-mock/`, T25) and the sim provider (`crates/knobler-providers/sim/`, T26). Do not wait for, or reach into, another agent's code. Until T06 lands, `docs/CONTRACTS.md` is normative; after the `kcp-v0-frozen` tag, propose a schema change in `REPORT.md` and stop.
4. Scope is enforced twice. Supervised sessions run in an OS sandbox that denies writes outside the task paths, all `.git` writes and every credential store but the tool's own; `plan.py scope` rechecks the diff. `Operation not permitted` is intended: never work around it; record it under Requests.
5. Leave a trail another agent can resume: update `evidence/<ID>/CHECKPOINT.md` after each acceptance clause, finish with `evidence/<ID>/REPORT.md` (formats in `.agents/skills/task-evidence/SKILL.md`). Give the exact command and verbatim output for every `Accept:` clause and write `unverified` beside anything you did not run. Never invent a measurement.
6. A different agent on a different model reviews: reruns everything and ends `evidence/<ID>/REVIEW.md` with `VERDICT: PASS|FAIL|BLOCKED`. A model's claim of success is not evidence.
7. Implementers and reviewers never commit, merge, push, tick boxes, or edit `IMPLEMENTATION_TODOS.md` or `docs/` (unless the task's paths say so). The supervisor commits, syncs with main, rechecks, merges after PASS, ticks and regenerates traceability. Lockfiles are regenerated at merge, never hand-merged.
8. Need something outside your paths, or a contract change? Write it under Requests in `REPORT.md` and stop. Cannot be completed (device, entitlement, login, provider eligibility)? Report `BLOCKED` with the exact cause. Do not narrow the task to make it pass.
9. Generated files are never hand-edited: OpenCode agent files and skill mirrors (`plan.py gen`), `docs/TRACEABILITY.md` (`plan.py trace`), `tasks/model_fitness.json` (`devloop.py probe`), `tasks/executor_health.json` (`devloop.py doctor --live`). `validate` fails on drift.
10. Spend nothing new. Use only tools already logged in under the owner's own plans; never add an API key, a paid model or a third-party router.

## Where things are

- `IMPLEMENTATION_TODOS.md` — the task ledger for the whole product. Row grammar: `- [ ] ID (prereqs) agent | REQ: ids | paths: globs — Work. Accept: observable check.` Phases are integration gates, not start gates.
- `docs/REQUIREMENTS.md` — what each cited requirement means and how it is accepted. `docs/CONTRACTS.md` — interfaces. `docs/ARCHITECTURE.md` — components, repository layout, architecture decisions.
- `docs/DECISIONS.md` — owner decisions; it wins over every other document. `docs/PARALLEL_EXECUTION.md` — supervisor, executors, review and merge protocol.
- `docs/HEBREW_UX.md`, `docs/LEARNING_SYSTEM.md`, `docs/CONNECTIVITY.md`, `docs/PERFORMANCE_TARGETS.md`, `docs/ORGANIZATION.md` — specifications. `KNOBLER-3-PLAN.md` — approved brief. `KNOBLER-3-UPSTREAM.md` — candidate components and license evidence.
- `tasks/agents.json` — roles, model ladders, limits. `tasks/executors.json` — agent CLIs the supervisor can drive. `.agents/skills/` — on-demand playbooks (evidence, Hebrew check, lead operations).
- The seed folder has no product code and is not a git repository until the owner runs `python3 scripts/devloop.py bootstrap DEST`; the layout in `docs/ARCHITECTURE.md` is scaffolded by T02, so a task's `paths` may not exist yet.

## Product rules that are never traded away

- The daemon owns all state. Clients send commands and render events.
- Only the gate runner sets DONE. A model's claim of success is not evidence.
- Enforcement is code at the execution boundary, checked by an external probe.
- Product runtime spends USD 0: unknown or metered billing blocks dispatch; quota errors are never retried; there is no automatic paid fallback. (Development spend is separate: D-01.)
- Use only official, unmodified provider binaries under the owner's own login. Never read, copy, store or proxy provider tokens or session files.
- Dependencies: MIT, BSD-2/3, ISC, Apache-2.0, CC0 or Zlib only, pinned, with notices. No GPL, AGPL, BSL, FSL or SSPL code. Record tag → commit → digest.
- No telemetry and no mandatory cloud. The core must work offline.
- Preserve user work: never revert or delete an interrupted worktree; never destroy data without an owner decision.
- Product text, help and errors are Hebrew-first and follow `docs/HEBREW_UX.md`. Code, comments, commits and engineering documents are in English.
- Secrets live in the Keychain. None in config, logs, fixtures, evidence or exports.

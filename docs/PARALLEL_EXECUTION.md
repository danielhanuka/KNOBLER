# Parallel execution with agents from any vendor

How KNOBLER is built: many agents, one task each, in isolated worktrees, coordinated by code. The supervisor is `scripts/devloop.py`; plan tooling is `scripts/plan.py`. Both are plain Python 3 with no dependencies, so they run the same under every tool. Everything here is exercised by `python3 scripts/devloop.py selftest` at zero cost.

## Roles

- **Supervisor** (code, not a model): dispatches ready tasks, confines each session, runs deterministic checks, assigns the reviewer, syncs and merges, ticks the ledger. One per repository.
- **Implementer**: one session per task in worktree and branch `task-<ID>`; writes code, `evidence/<ID>/CHECKPOINT.md` and `evidence/<ID>/REPORT.md`.
- **Reviewer**: a fresh session on a different model, from a different model family when one is usable; reruns acceptance and writes `evidence/<ID>/REVIEW.md` ending in `VERDICT: PASS|FAIL|BLOCKED`.
- **Lead**: a person or an agent session that handles what the supervisor escalates (`needs_lead`), contract changes and document tasks. Playbook: `.agents/skills/lead-operations/SKILL.md`.
- **Owner**: decisions, devices, logins (`needs_owner`).

A role (`lead`, `runtime`, `web`, …) is data in `tasks/agents.json`. Its focus is part of every task brief, so any tool can play any role.

## Three ways an agent joins

| Situation | How |
|---|---|
| Headless, driven by the supervisor | `python3 scripts/devloop.py run` launches the task's brief on the next usable `executor:model` of the role's ladder |
| Interactive, inside an IDE or a CLI | `python3 scripts/devloop.py claim ID --as NAME` → work in the printed worktree → `submit ID`; `release ID` hands over; `claim ID --review --as OTHER` reviews |
| No tooling at all | read `AGENTS.md`, run `python3 scripts/plan.py brief ID`, write the evidence files; the owner runs `claim` and `submit` for you |

A cold session never needs the history of another: `python3 scripts/plan.py orient` prints the state and the next step from the ledger, git and `.knobler-dev/state.json`.

## Executors

`tasks/executors.json` describes each agent CLI as data: command line for a new and a resumed session, model flag, the session store it may write, the credential paths only it may read, process-exec allowances, quota and auth signatures. Adding a vendor is a new entry.

- `python3 scripts/devloop.py doctor` lists installed, enabled and proven executors. `doctor --live [NAME] [--model M]` runs one small clean session in a fresh copy of the repository under the sandbox and records in `tasks/executor_health.json` that the tool loaded the project entry point by itself, wrote inside its roots and was refused outside. A failing executor is skipped; a quota result is inconclusive and retried later.
- Ladders in `tasks/agents.json` list `executor:model` per tier (deep, build, review, hebrew, light). `devloop.py probe --leading` measures fitness on `tasks/probe` and reorders them (`tasks/model_fitness.json`).
- Session environments never contain metered API keys (`env_strip`): only the owner's logged-in plans are used (D-01, D-08).
- `--executor NAME` restricts a run to one vendor; `--executor sim` runs the scripted stand-in.

## The loop (`devloop.py run`)

1. Recover: sessions that ended while no supervisor was running are finished from their evidence; partial work is committed to the task branch.
2. Reap finished sessions. A session past the time limit (`limits.session_minutes`) is stopped and the task resumes from its checkpoint.
3. Deterministic checks (`Check:` commands, scope of the diff, presence of `REPORT.md`, and `scripts/ci.sh --fast` once T02 created it) run in the review sandbox. A failure sends the task back without spending reviewer tokens.
4. Review on a different model. PASS → merge queue; FAIL → rework with `REVIEW.md` attached; BLOCKED → owner.
5. Merge: the task branch is first brought up to date with main and its checks rerun there, so two tasks that pass alone cannot break main together; then a no-fast-forward merge, tick, `plan.py trace`, `plan.py validate`. Lockfiles are regenerated, never hand-merged.
6. Dispatch ready tasks up to `--max` (default `limits.max_parallel`), unless free disk is below `limits.min_free_gb`.
7. Quota: a usage-limit error cools that model down and the next ladder entry continues; when every model is cooling the loop sleeps until the first reset.

States: `open → running → to_review → reviewing → passed → merged`, with `claimed` / `review_claimed` for manual work, `quota_wait`, `needs_owner`, `needs_lead`, `failed`. `python3 scripts/devloop.py status` shows each with its reason.

## Confinement

Every supervised session and every check runs under a generated Seatbelt profile (`devloop.py profile ID [--executor NAME]`):

- writes are denied except the task's `paths`, `evidence/<ID>/`, build output directories, tool caches, the session's own temp directory and the executor's own session store;
- all git metadata is read-only, including the worktree's admin directory;
- credential stores are unreadable: SSH, cloud and Git credentials, the Keychain, and every other executor's login files. An executor reads only its own; where a CLI keeps its login in the Keychain (Claude Code), that executor's sessions may reach the Keychain through `/usr/bin/security`, which is the documented residual risk of using it;
- an executor's configuration (rules, hooks, skills in the home directory) is not writable, so a session cannot widen future sessions;
- `open`, `osascript`, `launchctl`, `sudo` cannot be executed.

Manual sessions (`claim`) are not sandboxed by the supervisor; the scope check at `submit` and the independent review are their enforcement. `plan.py scope ID` gives the same answer at any time.

## Continuity and hand-over

- The unit of continuity is the task branch plus `evidence/<ID>/CHECKPOINT.md`, not a vendor's session. Any agent resumes any task.
- An interrupted supervised attempt resumes the same vendor session when the executor supports it and the model is unchanged; otherwise a new session starts from the checkpoint.
- The supervisor can be stopped (Ctrl-C), killed or rebooted at any point; `run` adopts live sessions and finishes dead ones. A second supervisor on the same repository is refused.
- `claim`, `submit`, `release`, `owner` and the loop serialize on a file lock, so manual and supervised work mix safely.

## Resources

- Parallelism: start at 4; raise `--max` while reviews keep up. Each Rust worktree has its own `target/`, removed with the worktree after merge; the free-disk guard pauses new work before the disk fills.
- Tokens: briefs carry what a task needs (median size is recorded in `FABLE_REVIEW.md`); `AGENTS.md` is capped at 9 KB by `validate`; deterministic checks run before any reviewer.
- Attempts: an interrupted session that left new work on the branch is progress, so a long task may take several sessions; `limits.max_attempts` sessions that end with nothing, or failed checks that many times, move a task to `failed` for the lead.

## Contract-change protocol

After `kcp-v0-frozen`, an agent that needs a schema change writes the proposed diff and reason in its `REPORT.md` and stops. The lead opens a `contracts` task for it. Additive changes merge first and consumers rebase; a breaking change needs a new major version, updated fixtures and a note to every consuming task.

## Device and owner time

Tasks that need the physical iPhone, the signing identity or the owner (T01, T38, T39, T03, T19–T23, T36, T53, T61, T70–T74, T77, T78, the gates) cannot be parallelized beyond one device. The lead batches them into owner sessions and keeps the rest of the wave on the mock server and the sim provider.

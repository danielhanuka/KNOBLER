# Contributing to KNOBLER

KNOBLER is built by many agents and people under a deterministic supervisor. The rules below are short because the tooling enforces most of them. The authoritative instructions for any agent are in [`AGENTS.md`](AGENTS.md).

## Start here

```bash
python3 scripts/plan.py orient
```

It reads the ledger, git and the supervisor state and tells you where the project stands and what to do in the place you are in.

## How work flows

1. **The ledger is the plan.** [`IMPLEMENTATION_TODOS.md`](IMPLEMENTATION_TODOS.md) lists every task with its prerequisites, write `paths`, an `Accept:` check and requirement IDs. Phases are integration gates, not start gates. Do not invent root build or test commands: each task's `Accept:` and `Check:` are authoritative.
2. **Claim one task.** `python3 scripts/devloop.py claim ID --as YOUR-NAME` prints the brief and creates the worktree and branch `task-<ID>`. Work only there and write only inside the task's `paths` and `evidence/<ID>/`. Cannot finish? `python3 scripts/devloop.py release ID` keeps your work and checkpoint for the next agent.
3. **Leave evidence.** Update `evidence/<ID>/CHECKPOINT.md` after each acceptance clause and finish with `evidence/<ID>/REPORT.md`. Give the exact command and verbatim output for every `Accept:` clause and write `unverified` beside anything you did not run. Never invent a measurement. Formats are in `.agents/skills/task-evidence/SKILL.md`.
4. **Submit.** `python3 scripts/devloop.py submit ID` runs the deterministic checks and queues review.
5. **Independent review.** A different agent on a different model reruns everything and ends `evidence/<ID>/REVIEW.md` with `VERDICT: PASS`, `FAIL` or `BLOCKED`. A model's claim of success is not evidence.
6. **The supervisor merges.** Implementers and reviewers never commit to main, merge, push, tick boxes or edit the ledger. The supervisor syncs with main, rechecks, merges after PASS, ticks the task and regenerates traceability.

Generated files (`docs/TRACEABILITY.md`, skill mirrors, `tasks/model_fitness.json`, `tasks/executor_health.json`) are never edited by hand; `python3 scripts/plan.py validate` fails on drift.

Zero-cost rehearsal: `python3 scripts/devloop.py selftest` and `--executor sim` spend nothing.

## Languages

- **Code, comments, commits and engineering documents are in English.**
- **Product text, help and error messages are in Hebrew** and follow [`docs/HEBREW_UX.md`](docs/HEBREW_UX.md). Check any surface that renders, edits, copies or searches Hebrew against the fixture corpus.

## Rules that are never traded away

- The daemon owns all state; clients send commands and render events.
- Only the gate runner sets DONE.
- Product runtime spends USD 0; no telemetry; the core works offline.
- Official, unmodified provider binaries only; never read, copy, store or proxy provider tokens.
- Dependencies are MIT, BSD-2/3, ISC, Apache-2.0, CC0 or Zlib, pinned, with notices. No GPL, AGPL, BSL, FSL or SSPL.
- Secrets live in the Keychain, never in config, logs, fixtures, evidence or exports.
- User work is preserved; never delete an interrupted worktree.

## License

KNOBLER is licensed under the [Apache License 2.0](LICENSE) (D-18). Contributions are accepted under the same license (inbound equals outbound): by submitting a change you agree it may be distributed under Apache-2.0. There is no CLA and no DCO sign-off requirement. The license does not grant the KNOBLER name or marks (see [`NOTICE`](NOTICE)).

## Reporting security problems

Privately, as described in [`SECURITY.md`](SECURITY.md).

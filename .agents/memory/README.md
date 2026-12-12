# Shared memory (every agent, every vendor)

Durable knowledge that cannot be derived from git, the ledger, `evidence/` or `docs/`. Owner decisions stay in `docs/DECISIONS.md`; task progress stays in the ledger and `evidence/`. Do not duplicate them here.

- `INDEX.md` — one line per entry: `- YYYY-MM-DD [kind] file.md — hook`. Read it first; open an entry only when its hook is relevant to your task. Cap 4 KB (`plan.py validate` enforces it): merge or delete entries instead of growing it.
- Kinds: `insight` (a gotcha, with its evidence), `practice` (a working method that proved itself), `lead-log` (one file, `LEAD_LOG.md`: what a lead session did and what is next; newest first; keep the last 10).
- An entry is at most 40 lines: the fact, **Why**, **How to apply**, evidence (command and output, or a file path). Mark anything not run `unverified`. No secrets, tokens or personal data.
- Who writes: lead and plan-audit sessions. Task sessions are sandboxed out of this directory: write `MEMORY: <one line>` under Requests in `evidence/<ID>/REPORT.md` and the lead copies it here at merge.
- A wrong or stale entry is fixed or deleted together with its index line.

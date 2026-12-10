# Review T04 — attempt 4 (reviewer: claude-sonnet-5-5; implementer: codex:default)

CHECKS.txt: `CHECKS: PASS`. Scope: `python3 scripts/plan.py scope T04` → `4 files changed, 0 out of scope`.

## Accept clauses (rerun 2026-12-06 03:09 +02:00)
1. **Eligibility table with timestamp and version per candidate** — REPORT.md lists 7 candidates (6 T38 executors + Ollama). Compared against `tasks/executor_health.json`: versions, `at` timestamps (minute precision, the recorder's native precision, stated openly), models and rc all match. `codex --version` = 0.174.0, `claude --version` = 2.1.337, `ollama --version` = 0.40.21 match. PASS.
2. **At least one eligible provider with a completed call (local)** — own call:
   `curl localhost:11434/v1/chat/completions` (qwen2.5-coder:1.5b, "Reply OK") → content `OK`, `HTTP 200`. PASS.
   Adversarial: uninstalled model `nope:1b` → `HTTP 404`, typed `not_found_error`, no fallback to another model/provider.
3. **Cloud `included` only with evidence; else unknown+blocked, owner confirmations under Requests** — no cloud candidate is `included`; Codex/OpenCode/Gemini/Grok/Cursor are `unknown` and blocked; Requests table lists exact per-candidate owner confirmations. PASS.
4. **Metered Claude Code (D-10) blocked** — REPORT marks it `metered`, blocked; matches docs/DECISIONS.md D-10. PASS.
5. **Unknown quota shown as unknown** — yes; OpenCode shown as exhausted at check, current quota unknown. PASS.

## Requirements
- SEC-07: unverified. No tracked product code (`git ls-files Cargo.toml crates/**` empty); depends on T13/T26. Report states this honestly and the eligibility result is consistent with "unknown billing blocks dispatch".
- ORC-02: unverified, same reason (T13/T14). Ineligible candidates are marked blocked in the table for downstream use.

## Defects
- None blocking. Minor: timestamps lack seconds (T38 limitation, disclosed). `codex login status` could not be rerun in my sandbox (config read denied); I relied on the implementer's output and T38 record — unverified by me.
- Note: T13 wants two eligible adapters; only one is eligible now (disclosed in the report's risks).

VERDICT: PASS

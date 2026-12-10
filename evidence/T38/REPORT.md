# T38 REPORT — executors that build KNOBLER

Recorded by the lead under D-09. Source: `tasks/executor_health.json` (written by `python3 scripts/devloop.py doctor --live`).

| Executor | Vendor | Live check | Decision |
|---|---|---|---|
| claude | Anthropic | ok, 2026-12-06 02:12, model haiku, 9 s | used |
| codex | OpenAI | ok, 2026-12-06 01:55, 14 s | used |
| opencode | OpenCode | quota (Go 5-hour window, resets about 04:03) | used once `doctor --live opencode --model opencode-go/glm-5.4` passes |
| gemini, grok, cursor | Google, xAI, Cursor | failed: no login on this Mac | stay registered; the supervisor skips a failing executor; usable after the owner logs in |

Accept: two usable executors from different vendors (claude, codex): met. Logins are not delegated (D-09), so the last row is unverified until the owner signs in.
Requests: none.

# Claude Code sessions: cache behaviour and token tracking (measured 2026-12-06, CLI 2.1.337, haiku)

- Every cache write of `claude -p` and of subagents is a 1-hour write (`ephemeral_1h_input_tokens` > 0, 5-minute = 0). No setting is needed.
- A fresh `claude -p` session reads about 11,950 tokens (tools and system prompt) from a prefix that is already warm and writes about 9,430 tokens that are specific to the session. Two sessions in different directories did not share those 9,430 tokens.
- `--exclude-dynamic-system-prompt-sections` raised the shared read to 13,547 and cut the write to 7,762 (-18%). It is set for the `claude` executor in `tasks/executors.json`.
- `--resume` works and reads the earlier turns from cache (17,812 read, 3,553 written; the session recalled a code word).
- **Why:** per-session content (first user message) cannot be shared, so pre-warming and staggered launches buy nothing here; the shared prefix is warm whenever any Claude Code session ran in the last hour.
- **How to apply:** do not add a pre-warm step. Keep `AGENTS.md`, skills and `.claude/agents/` stable during a wave. Measure with `python3 scripts/dev/usage.py --timeline`; supervised logs with `--log`.
- `devloop.py` recorded `tokens: 0` for Claude sessions (it read only OpenCode events); `parse_log` now sums `modelUsage` of the `result` event. Codex, Gemini, Grok and Cursor logs are still not parsed for tokens: unverified formats.
- Evidence: `/tmp/knobler-prep/*.json` of that day (not kept); rerun the six commands in the lead log to reproduce.

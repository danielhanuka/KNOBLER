# Checkpoint T04 — 2026-12-06 02:30 — Claude Code, claude-sonnet-5-5
## Done
- Read tasks/executor_health.json (T38 live checks), probed versions, probed local OpenAI-compatible endpoint, probed claude auth.
- Wrote REPORT.md with eligibility table; result BLOCKED (see report).
## Next
- Owner: (1) confirm claude/codex login is a subscription plan, not a metered API/Console key; (2) pull one local model and start `ollama serve` outside the sandbox; then rerun T04.
## Decisions
- Billing `included` needs positive evidence; none found, so `unknown` and blocked (SEC-07).
## Open questions / blockers
- claude `auth status` shows authMethod api_key, apiKeySource "/login managed key" (Console/org login) — cannot show it is not metered.
- codex config unreadable in sandbox; billing unknown.
- Ollama 0.40.21 installed, zero models, server not running; sandbox denied write to ~/.ollama/models.
## How to verify what is done
- `claude auth status`; `ollama list`; `curl localhost:11434/v1/models`

## Attempt 2 review
- Eligibility acceptance blocked. Replayed T38 records and independently probed login and loopback. The local completion POST returned curl exit 7. ChatGPT login alone did not establish zero incremental billing.
- Next: check SEC-07 and ORC-02 verification entry points, challenge the evidence with an adversarial input, and record official sources and the verdict.
- SEC-07 unverified. The branch has no tracked Cargo manifest, simulator or product adapters. T38 observed a quota event but cannot establish that a product step pauses and avoids retries.
- ORC-02 unverified. The branch has no product offering or executor-record verification entry point. The ledger places that work downstream of T04.
- Finished REVIEW.md with timestamped candidate evidence, official sources, scope output, local POST result and a malformed-stream HTTP 429 probe. The supplementary supervisor selftest failed under confinement.
- Next: owner supplies a callable offline model and confirms an included cloud billing path with overages excluded, or supplies equivalent evidence for two distinct providers.

## Attempt 2 (implementer) 2026-12-06 02:33
- Local ollama now running with qwen2.5-coder:1.5b; completion call OK at 02:31:47. Local provider eligible. Report updated with terms from REVIEW.md sources.
- Still BLOCKED: only one eligible provider; cloud billing unknown. Next: owner confirms an included-billing cloud login with overages off.

## Attempt 3 review — Codex
- Eligibility rerun returned HTTP 200 with `OK` from the local model. Codex reports a ChatGPT login with unknown effective billing. Claude reports no active login in this session. One distinct provider is independently eligible.
- SEC-07 unverified. The tracked product manifest, adapters and simulator are absent. T13 and T26 remain open.
- ORC-02 unverified. The same inventory has no adapter or manager entry point. T13 and T14 remain open.
- The uninstalled-model probe returned HTTP 404 with a typed `not_found_error`. No fallback occurred for that local request.
- Finished attempt 3 REVIEW.md with `VERDICT: BLOCKED`. Next: establish a second distinct provider's permitted, included billing route with paid continuation excluded. The local endpoint was independently verified.

## Attempt 3 implementation — Codex, 2026-12-06T03:08:14+02:00

- Re-read the current brief. It requires one eligible provider. The earlier review evaluated a two-provider criterion.
- Replayed all six T38 records for versions, timestamps and outcomes. The source records minute precision. The report will retain that precision explicitly.
- Repeated the local completion on the installed Ollama server. HTTP 200 returned `OK` from `qwen2.5-coder:1.5b`.
- Re-read D-10. The documented Claude Code route is metered and blocked. Codex login status establishes ChatGPT login. Cloud plan allowance and paid continuation evidence remain unavailable for the other candidates.
- Next: finish the report with official terms, quota findings and provider-specific owner confirmations. Recheck scope.

### Acceptance results

- Eligibility inventory passed. REPORT.md lists every version, available timestamp precision, observed capability and official source.
- Local call passed. REPORT.md contains the exact command and HTTP 200 response.
- Cloud decisions passed. D-10 is metered and blocked. The five other cloud routes are unknown and blocked, with provider-specific evidence requests. Unknown quota remains unknown.
- SEC-07 and ORC-02 remain unverified until the downstream product entry points exist.
- Scope check returned `4 files changed, 0 out of scope`. `git diff --check` returned no output.
- Next: supervisor can queue independent review against the current brief. The old review remains historical. No owner action is needed for T04's one-provider criterion.

## Attempt 4 review — Claude Sonnet 5.5
- Table, local call, cloud blocking, Requests all re-verified. SEC-07/ORC-02 unverified (no product code). Verdict PASS.

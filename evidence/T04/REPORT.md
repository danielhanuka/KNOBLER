# Report T04

Task T04, attempt 3, branch `task-T04`, starting revision `339cb79`. Implementer is Codex. Environment is Mac15,6, arm64, macOS 27.2.1 (26B131). The current brief and ledger require at least one eligible provider with a completed local call. The earlier review evaluated a two-provider threshold.

## Eligibility table — pass

Evidence timestamps for T38 preserve the recorder's full calendar date and local time to its available minute precision (`scripts/devloop.py` uses `%Y-%m-%d %H:%M`). The recorded local timezone was Asia/Jerusalem (+02:00). Seconds were not captured by T38. The local timestamp identifies the probe batch start. Official terms were checked on 2026-12-06. Documented modes and declared model capabilities are identified separately from successful inference. Cancellation and resume remain unverified for every candidate.

| Provider | Version | Evidence timestamp (UTC+02:00) | Capability and observed result | Billing | Quota | Eligibility and unattended use |
|---|---|---|---|---|---|---|
| Claude Code | 2.1.337 | 2026-12-06T02:12+02:00 | Confined headless Haiku call, rc 0 | metered | unknown | Blocked. The D-10 Console route uses a managed API key and prepaid credits under commercial terms. Anthropic documents headless use under a separate subscription route. Consumer terms restrict automated access to API-key use or explicit permission. [Commercial terms](https://www.anthropic.com/legal/commercial-terms) · [Consumer terms](https://www.anthropic.com/legal/consumer-terms) · [Subscription headless use](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan) |
| Codex CLI | 0.174.0 | 2026-12-06T01:55+02:00 | Confined headless call on default model, rc 0 | unknown | unknown | Blocked. The CLI documents non-interactive scripts and CI. Individual terms restrict programmatic extraction and circumvention of limits. ChatGPT login is verified, with allowance and paid credit continuation unknown. [Terms](https://openai.com/policies/terms-of-use/) · [Non-interactive mode](https://learn.chatgpt.com/docs/non-interactive-mode) · [Usage limits](https://help-lb.openai.com/en/articles/20001625-understanding-chatgpt-and-codex-usage-limits) |
| OpenCode Go | v2.4.5 | 2026-12-06T01:58+02:00 | Confined request on `opencode-go/glm-5.4` reached typed quota error, rc 1 | unknown | Exhausted at check (five-hour window), current quota unknown | Blocked. Go documents coding-agent access subject to its client and usage rules. The recorded quota response offered Extra Usage. Verify terms coverage for the intended unattended workload and that Go is the official service endpoint for the route. [Terms](https://opencode.ai/legal/terms-of-service) · [Go](https://opencode.ai/docs/console/go/) |
| Gemini CLI | 0.72.0 | 2026-12-06T01:58+02:00 | Headless mode documented, confined auth failure, rc 41 | unknown | unknown | Blocked. Headless automation is documented. Applicable service terms depend on the chosen sign-in or API route. [Terms by route](https://geminicli.com/docs/resources/tos-privacy/) · [Headless mode](https://geminicli.com/docs/cli/headless/) |
| Grok | 1.0.104 (c886b8920efa) | 2026-12-06T01:58+02:00 | Headless mode documented, confined auth failure, rc 1 | unknown | unknown | Blocked. Grok Build documents unattended scripting. Consumer terms direct API and developer use to enterprise terms. The effective route remains unverified. [Consumer terms](https://spacexsi.com/legal/terms-of-service) · [Headless scripting](https://docs.grok.com/build/cli/headless-scripting) |
| Cursor Agent | 2026.12.04-3564be9 | 2026-12-06T01:58+02:00 | Headless mode documented, confined auth failure, rc 1 | unknown | unknown | Blocked. Cursor documents agent automation through its CLI. Account terms and plan coverage depend on the effective account. [Terms](https://cursor.com/terms-of-service) · [CLI](https://prod.cursor.com/blog/cli) |
| Ollama, local OpenAI-compatible endpoint | 0.40.21, `qwen2.5-coder:1.5b` (`d7372fd82851`) | 2026-12-06T03:08:14+02:00 | Chat completion observed. Model declares completion, tools and insert, with 32768 context and Q4_K_M quantization | included (local inference on existing hardware) | No vendor quota for local inference | Eligible. MIT runtime and Apache-2.0 model licenses permit unattended local execution. [Runtime license](https://github.com/ollama/ollama/blob/main/LICENSE) · [Model license](https://ollama.com/library/qwen2.5-coder:1.5b-instruct/blobs/832dd9e00a68) |

The source inventory command and verbatim retained fields follow. Error messages are omitted from this projection.

```text
$ jq -r '.executors | to_entries[] | [.key,.value.version,.value.at,.value.model,.value.rc,.value.confined] | @tsv' tasks/executor_health.json
claude	2.1.337 (Claude Code)	2026-12-06 02:12	haiku	0	true
codex	codex-cli 0.174.0	2026-12-06 01:55	default	0	true
cursor	2026.12.04-3564be9	2026-12-06 01:58	default	1	true
gemini	0.72.0	2026-12-06 01:58	default	41	true
grok	grok 1.0.104 (c886b8920efa)	2026-12-06 01:58	default	1	true
opencode	opencode v2.4.5	2026-12-06 01:58	opencode-go/glm-5.4	1	true
```

## Completed local call — pass

```text
$ date +%Y-%m-%dT%H:%M:%S%z
2026-12-06T03:08:14+0200
$ curl --noproxy '*' -sS --max-time 5 http://127.0.0.1:11434/api/version
{"version":"0.40.21"}
$ ollama show qwen2.5-coder:1.5b
```

Deciding model output (excerpt):

```text
    context length      32768
    quantization        Q4_K_M

  Capabilities
    completion
    tools
    insert
```

```text
$ curl --noproxy '*' -sS --max-time 30 -w '\nHTTP %{http_code}\n' http://127.0.0.1:11434/v1/chat/completions -H 'Content-Type: application/json' -d '{"model":"qwen2.5-coder:1.5b","messages":[{"role":"user","content":"Reply with OK only."}],"max_tokens":8,"temperature":0}'
{"id":"chatcmpl-6FRX3K56VWY4YNIABGIXLF7NQQ","object":"chat.completion","created":1796519295,"model":"qwen2.5-coder:1.5b","system_fingerprint":"fp_ollama","choices":[{"index":0,"message":{"role":"assistant","content":"OK"},"finish_reason":"stop"}],"usage":{"prompt_tokens":34,"prompt_tokens_details":{"cached_tokens":0},"completion_tokens":2,"total_tokens":36}}

HTTP 200
```

## Cloud billing and quota — pass

```text
$ codex login status
Logged in using ChatGPT
$ rg -n 'Claude Code \| yes' docs/DECISIONS.md
24:| Claude Code | yes | Console login with a managed API key, prepaid credit, metered (D-10); not a subscription | passed: loaded `CLAUDE.md` → `AGENTS.md` unaided, wrote inside its roots, refused outside |
$ jq -r '.executors.opencode.error' tasks/executor_health.json | cut -d: -f1
provider.quota
```

The only exhausted quota observation is OpenCode Go's historical T38 result. Unknown balances remain unknown. All cloud dispatch candidates are blocked. See Requests for the evidence that would change those decisions.

## Product requirement verification

```text
$ git ls-files 'Cargo.toml' 'crates/**' 'adapters/**' 'tools/kcp-mock/**'
```

The command returned no files.

- **SEC-07 — unverified.** T38 recorded a typed provider quota classification. Verifying a product step pause, zero retries and disabled paid fallback requires the product dispatch and simulation entry points from T13 and T26.
- **ORC-02 — unverified.** Verifying the offered adapters and matching the owner-selected model to the recorded executor requires the product entry points from T13 and T14.

## Fixture hashes and files

No fixtures were created or used as replay inputs. The recorded T38 inventory was read as source evidence.

- `evidence/T04/REPORT.md` — eligibility decisions, command evidence and owner confirmations.
- `evidence/T04/CHECKPOINT.md` — resume state and verification.
- Historical `REVIEW.md` and `CHECKS.txt` remain available as supervisor evidence.

## Requests

No owner action is required for T04's current eligibility acceptance. To reclassify a cloud candidate, provide dated account-level confirmation for the exact machine login, plan, model and official endpoint. A successful call under that route is required when the T38 record used a different login or failed authentication. Record the evidence without credentials or personal account identifiers.

| Candidate | Exact owner confirmation needed |
|---|---|
| Claude Code | Confirm an active Claude subscription sign-in replacing the D-10 Console route for product requests, with documented included headless allowance for the chosen model, Extra Usage or other paid continuation off, and the intended unattended use permitted. The existing D-10 route remains metered. |
| Codex CLI | Confirm the account used by the observed ChatGPT login has included Codex CLI allowance for the chosen model, with credit-funded continuation, auto-recharge and metered API fallback unavailable for that route. |
| OpenCode Go | Confirm the official Go subscription includes the selected model, the route permits this unattended workload, Extra Usage is off, and exhaustion stops requests before any metered provider or paid upgrade is used. |
| Gemini CLI | Confirm an active official sign-in with included headless CLI allowance for the chosen model and a hard stop at exhaustion, with billed API or Vertex fallback unavailable. |
| Grok | Confirm an active official Grok Build login with included allowance for the chosen model, permitted unattended use, and credit-funded usage and paid fallback disabled or unavailable. |
| Cursor Agent | Confirm an active Cursor account with included headless Agent allowance for the selected model and on-demand usage, overages and API-key billing disabled or unavailable. |

## Open risks and next action

A cloud eligibility decision requires new evidence for its exact account route. T13 currently specifies two eligible adapters. The existing evidence supports one, so the lead will need a second eligible route before T13 can meet that condition. Product SEC-07 and ORC-02 checks remain downstream.

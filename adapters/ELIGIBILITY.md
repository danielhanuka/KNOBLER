# Adapter eligibility (AUT-05, SEC-07)

An adapter gets a manifest only when its billing path for the product is known to cost USD 0.
`live` in the manifest says whether the contract suite passed against the real binary on this Mac.
Checked 6 Dec 2026 (task T66; commands and output in `evidence/T66/`).

## Manifests

| id | binary | live | note |
|---|---|---|---|
| `ollama` | `ollama` 0.40.21 | verified | Local model. Cloud tags (`:cloud`, `-cloud`) are blocked. `OLLAMA_HOST` is stripped on the run and on the version probe. |
| `codex` | `codex` 0.174.0 | unverified | From T13. Needs a recording made outside the sandbox. |

## No manifest yet

| Candidate | Why | What would change it |
|---|---|---|
| Apple Foundation Models CLI (`/usr/bin/fm`, macOS 27.2.1) | On-device `system` is included billing, but this Mac has not accepted the license. `fm respond --model system --no-stream` exits 69 with "YOU HAVE NOT AGREED TO THE FOUNDATION MODELS CLI LEGAL NOTICE & TERMS" and tells the operator to run `sudo fm license`. That refusal is a typed `auth_required`, and the contract suite does not pass. There is no recorded successful session. A synthetic fixture does not count. | Owner runs `sudo fm license`. Then `record` and `live` of `fm respond --model system` both SUITE PASS on a real session. The manifest pins `--model system`, `model_allow` is only `system` (so `pcc` is blocked), `auth_signatures` includes `have not agreed`, and `endpoints` stays empty. |
| Codex local mode (`codex exec --oss --local-provider ollama`) | Opened connections to an address of `chatgpt.com` although the model is local; its request (5940 tokens) exceeds the local context of 4096. | A configuration with no non-loopback connection and a model served with enough context. |
| Claude Code | Unattended eligibility unresolved (KNOBLER-3-UPSTREAM.md). | A verified, permitted, zero-incremental-cost mode, decided by the owner. |
| Gemini CLI | No auth method configured (`tasks/executor_health.json`). | Owner login, then billing evidence. |
| Cursor Agent | Not logged in (`tasks/executor_health.json`). | Owner login, then billing evidence. |
| Grok Build | Sessions report a cost and draw on credit (D-11); product billing unknown. | Evidence of an included, zero-cost path. |
| Antigravity (`agy`) | Account billing unknown (KNOBLER-3-UPSTREAM.md). | Billing evidence. |
| OpenCode | A client whose inference provider bills separately (KNOBLER-3-UPSTREAM.md). | Billing evidence for a named provider that is not a third-party router. |
| llama.cpp, MLX | Runtimes not installed on this Mac. | Install a pinned runtime and licensed weights. |

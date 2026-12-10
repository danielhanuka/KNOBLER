# Lead note — 10 Dec 2026 00:30

Review #3 (`REVIEW.md`) is right on both counts; fix them in this attempt:

1. The receipt test builds `outbox_receipt("ollama", …)` itself. Prove the provider ID reaches the receipt that the real dispatch persists: drive `plan.approve` on a daemon with the adapter selected, then read the receipt from the store/events and assert its provider ID.
2. The live scenario must go through the daemon (`plan.approve` → dispatch → receipt), not a worker-level `TestPlain`.

Environment: the reviewer's real-daemon attempt ended `outcome_unknown` because no Ollama server was running on this Mac. The lead started one (`ollama serve`, 0.40.21) at 00:29 on 127.0.0.1:11434; installed model `qwen2.5-coder:1.5b` (986 MB) — use it for the live scenario. If the server is unreachable, the adapter must fail with a typed Hebrew error, never `outcome_unknown` for a request that never left the daemon.

## Lead decision — 10 Dec 2026 05:10

Review #8 finds every in-path clause passing on a real daemon: `plan.approve` → dispatch → persisted receipt with provider `ollama`, 222 connection samples, none non-loopback, and Hebrew refusals for ineligible or unknown adapters. The only remaining item was ledger wording. T23 card step 5 now runs the greeting change on the local model while disconnected, with the T66 connection sample (main `7fe949e`). That card discharges "the fully offline run is part of the T23 card": the disconnected run happens at T23, on the owner's Mac. Accepted.

Follow-ups noted from the review, not blocking:
- an Ollama model that is not installed is accepted at selection time;
- `kn doctor` shows ollama as eligible while its server is down;
- a failed gate is reported as `provider_unavailable`.

# Review T25

Reviewer: Claude Sonnet 5.5 (implementer: codex:default). Worktree `task-T25`, clean before and after (only evidence written).

## Reruns
- `KCP_MOCK_PYTHON="$(command -v python3)" node tools/kcp-mock/check.mjs` ->
  PASS owner scenario (Unix, authenticated WebSocket, reconnect, exact replay, stale revision, STOP);
  PASS shared replay fixture over unix and websocket (stale revision, idempotency, exclusive replay, snapshot_required);
  PASS mock acceptance with an empty server PATH.
- `bash contracts/check.sh` -> 4 Rust tests ok; Swift round-tripped 18 fixtures; TS round-tripped 18 fixtures and validated both scenarios.
- CHECKS.txt: PASS (supervisor).

## Adversarial probes (run by me, server started in a private temp dir)
- Garbage line on Unix socket -> `invalid` (-32602), connection survives.
- Unknown method -> `invalid` with the request id echoed.
- Subscribe with a foreign project id -> rejected (`invalid` from schema validation; `not_authorized` path exists in code).
- WebSocket upgrade with wrong token -> HTTP 401.
- After SIGTERM the socket and token file are removed (runtime dir left holding only my stdout capture).
- Code review: runtime dir must be owner-only 0700, exclusive token file creation, 1 MiB frame limits, WS masking/fragmentation/UTF-8 checks, idempotent retries keep original outcome, stale revision never consumes a scenario step.

## Defects
None blocking. Notes: the mock ignores method-specific params after envelope validation (documented); real Swift/TS client binaries and devices were not exercised (the report states this as unverified).

Scope: only `tools/kcp-mock/**` and `evidence/T25/**`.

VERDICT: PASS

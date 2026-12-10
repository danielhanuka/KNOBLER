# Checkpoint T18 — 2026-12-06 — Grok 4.7 review attempt 6
## Done
- Rebuilt `web` (`npm --prefix web run build`, exit 0) and reran `npm --prefix web run test` (20 pass, 0 fail).
- Accept clause, exact sequence after forced disconnect: pass, including one thrown event and a reload from the persisted cursor (`evidence/T18/review-probe-r6.mjs`).
- Accept clause, second open reuses the running instance: pass against kcp-mock (same client object, one socket, ten events applied once).
- Attempt-5 defect retested: a refused token during reconnect leaves the original client and the ten-event sequence intact. `review-probe-r5.mjs` is 12/12.
- Scope: `16 files changed, 0 out of scope`.
- Wrote `evidence/T18/REVIEW.md` with `VERDICT: PASS`.
## Next
- Supervisor reviews the verdict. No product change is waiting in this worktree.
## Decisions
- Real-browser single-tab check stays with T20 and does not change this verdict.
- Node opening two TCP sockets for one WebSocket object is the runtime, not a second client.
- A cursor past the head that kcp-mock accepts is an open risk already stated in REPORT.md, not a failure of this Accept clause.
## Open questions / blockers
- none
## How to verify what is done
- `npm --prefix web run test` -> 20 pass
- `node evidence/T18/review-probe-r6.mjs` -> `FAILED none`
- `node evidence/T18/review-probe-r5.mjs` -> `FAILED none`, including `stillOriginal=true`

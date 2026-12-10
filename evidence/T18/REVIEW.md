# Review T18 — Grok 4.7 (implementer: manual:claude-api-sonnet)

1. Rebuilt from `task-T18` at `a26909ef6bc532096e94db5ebdfbf5215bc1d1fb` (Darwin arm64, Node v24.23.0, Python 3.12.16). Product sources were not modified.
   - `npm --prefix web run build` -> exit 0. `node --check` on the app modules is silent on success. The surface bundle was written under `.knobler-dev/tmp` because `web/surface/dist` is not writable in this sandbox:
     ```
     Built offline bundle in /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T18/knobler-surface (web/surface/dist is not writable)
     ```
   - `npm --prefix web run test` -> exit 0. Deciding lines:
     ```
     ✔ forced disconnect resumes at the exact sequence (1101.3915ms)
     ✔ origin and session validation (128.464625ms)
     ✔ a second open reuses the running client instance (603.791833ms)
     ✔ a second open hands a new session to a disconnected owner (42.320417ms)
     ✔ a reconnecting owner keeps its token when a handed-over one is refused (42.950167ms)
     ✔ a live owner switches only to a session the daemon accepts (64.3065ms)
     ℹ tests 20
     ℹ pass 20
     ℹ fail 0
     ℹ duration_ms 3146.093
     ```
   - Fixture hashes match REPORT.md: `owner.json` `6e0efc8d30236a4e3c17d3d71fa65b8ee7787a1946b1c084700b264c5c72c851`, `run-replay.json` `f46371e2901f4934775b457566cc7be2472dbd30578b6df082b35f11a5fdc79a`, `messages.json` `dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c`.
   - `sh scripts/ci.sh --fast` was not rerun in this session. Supervisor `evidence/T18/CHECKS.txt` records `ci: PASS in 97s (--fast)` and `CHECKS: PASS`.

2. Each `Accept:` clause rerun by me
   - "against kcp-mock, a headless test resumes at the exact sequence after a forced disconnect": **pass**. The named suite test passed. Independently, `node evidence/T18/review-probe-r6.mjs` applied the ten owner-log events, disconnected while seq 7's handler threw once, and the stored lines matched the fixture through `10|run-1|run.stopped|{"state":"stopped","work_preserved":true}`. A second disconnect, a duplicate frame, a stale seq 4, and a foreign-project seq 100 left that same list. A reload from the persisted cursor subscribed at `from_seq` 5 and then applied seq 6–10 once.
   - "a second open reuses the running client instance": **pass**. The named suite test passed. Against kcp-mock the second `bootClient` returned `reused=true` and `client=null`, the owner's client object was unchanged, and one socket was open (`readyState` 1) before any owner step. After the full log and a forced disconnect the same object was `live` at seq 10, and the persisted projection recorded each event once (`1|project-1|project.opened` through `10|run-1|run.stopped`). The probe's printed `ready=2` is that original socket after `forceDisconnect` (CLOSING); the pass condition recorded it open beforehand.
   - "the real-browser single-tab check is accepted in T20": **unverified** here. No browser was launched.

3. Scope: `python3 scripts/plan.py scope T18` -> `16 files changed, 0 out of scope`

4. Adversarial probe: `node evidence/T18/review-probe-r6.mjs` (exit 0) and the attempt-5 probe `node evidence/T18/review-probe-r5.mjs` (exit 0). The attempt-5 failure was a second open during reconnect committing `bogus-token` and stopping the resume. That case now prints `stillOriginal=true`, `sessions=(none)`, `state=live`, `last=9`. The new probe commits the events while the good socket is down, then requires the original object to apply all ten identities. Deciding lines:
   ```
   CASE refused token during reconnect resumes the exact sequence: PASS
   reused=true same=true sessions=(none) state=live last=10 applied=1,2,3,4,5,6,7,8,9,10 bogusOpen=0
   CASE not_authorized handoff during reconnect keeps the sequence: PASS
   same=true sessions=(none) showedUnauthorized=false applied=1,2,3,4,5,6,7,8,9,10 state=live
   CASE events committed during a same-token handoff are applied once: PASS
   reused=true last=10 applied=1|project-1|project.opened,2|conversation-1|conversation.created,3|conversation-1|conversation.answered,4|plan-1|plan.proposed,5|plan-1|plan.approved,6|run-1|run.started,7|step-1|step.completed,8|step-1|step.completed,9|step-1|step.reviewed,10|run-1|run.stopped
   CASE websocket upgrade carries the token and a foreign origin never connects: PASS
   foreign=threw foreignHit=false clientSockets=1 tcp=2
   GET /kcp?token=upgrade-token HTTP/1.1
   (no Origin header)
   states=connecting,reconnecting,closed
   FAILED none
   ```
   What else I tried:
   - A handed-over project the mock rejects with `not_authorized` (the upgrade itself succeeds) left the original token in place. The page did not show `אין הרשאה לביצוע הפעולה.`
   - A late subscribe success on a probe that a newer handoff had already closed did not commit `bogus`. The owner switched to `fresh` and applied seq 1–10 once.
   - Endpoint bypasses (`example.com`, `127.0.0.1.evil.com`, userinfo, `0.0.0.0`, IPv4-mapped IPv6, `wss`, a dotted name, a foreign page origin) throw. `2130706433` and `127.1` normalize to `127.0.0.1` and are allowed. A foreign page origin throws before any TCP connection.
   - One `createKcpClient` produced one WebSocket object. Node's client opened two TCP connections with the same `Sec-WebSocket-Key` and both sent `Upgrade: websocket` plus the token. A 401 left the client `reconnecting` and it never became `live`. Node sent no `Origin` header; a browser sets that header itself.
   - Twenty rounds of five concurrent `claimWorkspace` calls each elected one owner. The attempt-5 probe's forty rounds did the same (`bad=0/40`).
   - Hebrew, headless only: the reconnecting notice's lines are on the page and `kn web` is inside a `bdi` (attempt-5 probe). Glyph order, clipboard bytes, VoiceOver, keyboard, Dynamic Type, and contrast are unverified (needs a device).

5. Defects

   None. The attempt-5 defect in `web/app/src/host.js` `adoptSession` is fixed: every differing handoff probes, and `switchTo` runs only after `live` or `snapshot_required`. A refused token leaves the in-flight resume on the current client.

   Observed, not counted as a defect: with stored seq 50 against a fresh owner log, kcp-mock accepts the subscribe and the page stays on `run-old` at seq 50 (`state=live from=50 last=50` in the attempt-5 probe). The mock does not answer `snapshot_required` for a cursor past the head. The suite test shows that a real `snapshot_required` drops the cache and resubscribes from 0. REPORT.md already states that a cursor from a replaced data root is not detected.

## Open at requirement level
- WEB-02's real-browser check (one tab, `focus()`, `window.close()`) is accepted in T20.
- WEB-01's daemon `Origin` check on the upgrade lives in the gateway. This client refuses a foreign page origin before connecting. kcp-mock checks the token on the upgrade and does not check `Origin`.
- A retention floor above 0 needs a snapshot the v0 client does not have. At cursor 0 the host shows the Hebrew `snapshot_required` text once.

VERDICT: PASS

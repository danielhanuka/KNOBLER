# Report T18
1. T18, branch `task-T18`, base `31beb3d5908d647049baae8935a65df34b6d755e`, attempt 3 starts at `bbd9339b3860d3d0ae3a347432ac73985cda3641`; this attempt's edits are uncommitted. Tool and model: Claude Code, Claude Sonnet 5.5 (attempts 1-2: grok). Note for review: the attempt 2 reviewer was also Claude Sonnet 5.5, so this attempt needs a reviewer on a different model.
2. Environment: Darwin arm64, Node v24.23.0, Python 3.12.16. No real browser or device.
3. Acceptance
   - "against kcp-mock, a headless test resumes at the exact sequence after a forced disconnect"
     - command: `npm --prefix web run build && npm --prefix web run test` (exit 0)
       ```
       ✔ forced disconnect resumes at the exact sequence (1095.270167ms)
       ✔ origin and session validation (105.495292ms)
       ✔ unauthorized subscribe and snapshot_required against kcp-mock (236.460041ms)
       ℹ tests 19
       ℹ pass 19
       ℹ fail 0
       ```
       (per-test lines are from the same suite run under `sh scripts/ci.sh --fast`)
     - result: pass
   - "a second open reuses the running client instance"
       ```
       ✔ a second open reuses the running client instance (605.453ms)
       ✔ concurrent opens start one client and a missing channel is reported (43.2185ms)
       ✔ a second boot reuses the running client socket (31.747333ms)
       ✔ a second open hands a new session to a disconnected owner (43.49275ms)
       ✔ a live owner switches only to a session the daemon accepts (65.028708ms)
       ✔ the page boot path asks the running tab to take focus (24.2945ms)
       ```
     - result: pass (headless `BroadcastChannel`)
   - "the real-browser single-tab check is accepted in T20"
     - result: unverified here by design.
   - Full gate: `sh scripts/ci.sh --fast` -> `ci: PASS in 60s (--fast)`.

   Review defects (REVIEW.md of attempt 2), each against a fake socket:
   | # | Fix | Test |
   |---|---|---|
   | 1 | The second open hands endpoint, token and project to the owner over the BroadcastChannel; `boot.js` updates the owner's address | `a second open hands…`, `a live owner switches only…` |
   | 2 | Stale cursor: cached projection dropped, resubscribe from 0; refused at 0 shows the catalog error, no loop | `a stale cursor is discarded…` |
   | 3 | `bootClient` is `async`, so `boot.js` shows its Hebrew notice | `boot failures reject…` |
   | 4 | Hebrew connecting / reconnecting notice, cleared on `live` | `connection state is shown…` |
   | 5 | `seq` advances only after `onEvent` succeeds; three failures -> `stalled` with a Hebrew notice | `a failing event handler never skips…` |
   | 6 | Storage errors are caught and get their own notice | `a storage failure is not reported…` |

   Also fixed, not in the review: `bootClient` passed `onFocusRequest: undefined`, which removed the default `focus()` call on the real page.

   The reviewer's probes were rerun (`node evidence/T18/review-probe.mjs`, `review-probe-boot.mjs`):
   ```
   P1 empty token -> returned a promise
   P2 load 1 from_seq 50 state snapshot_required subscribes 2 stored seq 0
   P3 second.reused true second.client null tokens used: [ 'old', 'new' ]
   P4 applied [ 1 ] resubscribe from_seq 1
   P6 rounds without exactly one owner: 0 / 60
   imported, notice: {"hidden":false,"textContent":"החיבור המקומי נדחה. דבר לא השתנה. פתחו את הכתובת שהפקודה kn web מציגה."}
   ```
   P2 keeps showing `snapshot_required` because that probe's fake socket never answers the resubscribe (loads 2-3 also refuse cursor 0). P5 now shows the storage notice, not the `invalid` text.

   Hebrew checklist: the new strings render in the headless DOM, with `kn web` isolated in the status block. Glyph order, VoiceOver (including whether the status notices are announced), keyboard, copy, Dynamic Type and contrast: unverified (needs device).
4. Fixture hashes (sha256):
   - `tools/kcp-mock/owner.json` `6e0efc8d30236a4e3c17d3d71fa65b8ee7787a1946b1c084700b264c5c72c851`
   - `fixtures/contracts/run-replay.json` `f46371e2901f4934775b457566cc7be2472dbd30578b6df082b35f11a5fdc79a`
   - `fixtures/hebrew/messages.json` `dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c`
5. Files (all under `web/app/` unless noted):
   - `src/kcp-client.js` — replay cursor, reconnect, snapshot, error and stalled states
   - `src/tab-reuse.js` — one workspace tab, session hand-off, Hebrew limitation
   - `src/host.js` — Surface Kit host, session switching, status notices, cursor persistence
   - `src/boot.js` — browser entry, address update after hand-off
   - `src/projection.js`, `src/index.js`, `index.html`, `package.json`, `client.test.js`
   - `evidence/T18/CHECKPOINT.md`, `evidence/T18/REPORT.md`
6. Requests (outside T18's paths):
   - Daemon/lead: serve this client from the daemon gateway (it still serves a placeholder), and have `kn web` include `project` in the address; `boot.js` defaults to `demo`.
   - Catalog owner: move the four status strings in `host.js` (`STATUS_TEXT`) and the two tab-reuse strings into the shared Hebrew catalog.
   - MEMORY: `kcp-mock` checks the WebSocket token on upgrade and does not check `Origin` (the daemon gateway does).
7. Open risks and the next action
   - T20 must check in a real browser: focus of the running tab (browsers often ignore `focus()` from the background), `window.close()` on the second tab, and that the hand-off message is delivered before that tab closes.
   - The token stays in the address bar and history.
   - A cursor from a replaced data root that happens to exist in the new one is not detected.
   - Surface Kit v0 embeds chat/markdown and diff; editor, DAG, Academy, terminal, activity and Kanban are later work (T51, T59).
   - Next action: supervisor checks and review.

## Rework after review attempt 5 (defect 1)
Fix: `web/app/src/host.js` `adoptSession` no longer switches directly when the owner is not `live`. Every handed-over session that differs (or same session while reconnecting) now goes through the probe subscribe; `switchTo` and `onSession` run only after the daemon accepts it. A refused token leaves the in-flight resume on the current token.
Tests (`web/app/client.test.js`): the disconnected-owner handoff test now expects probe then switch; new test "a reconnecting owner keeps its token when a handed-over one is refused".
- `npm --prefix web run test` -> `ℹ pass 20`, `ℹ fail 0`
- `node evidence/T18/review-probe-r5.mjs` -> all 12 CASE lines PASS, `FAILED none`
- `sh scripts/ci.sh --fast` -> `ci: PASS in 58s (--fast)`
- `python3 scripts/plan.py scope T18` -> `16 files changed, 0 out of scope`
Real-browser single-tab check: unverified here (T20).

# Review T21 — Antigravity / Gemini 4 Neon (High) (implementer: claude:sonnet)

## 1. Rebuilt from `task-T21` at `ad308a94fd0c46c8ee4a28fcfb0031b1f29ae407`

- Base / `main` revision: `4a5fc50c84f49d55239daa310349bf3a1cfd12f3`
- Implementer commit under review: `61ebba7e94bc00be72708c0c5f31fd9cfd9afa84` (`T21: attempt 30 (claude:sonnet, finished)`)
- Toolchain / host: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `Python 3.12.16`, `Darwin 27.2.0 arm64`
- `cargo build -p knoblerd --locked` -> exit 0:
  ```text
      Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.05s
  ```
- `cargo test -p knoblerd --locked` -> exit 0 (22 passed, 0 failed, 1 ignored across lib, main, daemon, media, notify, notify_sim, and workspace):
  ```text
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
  test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
  test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.23s
  test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.10s
  ```
- `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 101 (no sandbox workaround attempted):
  ```text
  error: failed to open: /Users/owner/Developer/KNOBLER-wt/T21/tests/e2e/target/debug/.cargo-build-lock

  Caused by:
    Operation not permitted (os error 1)
  ```
- `cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings` -> exit 101 (same build-lock denial):
  ```text
  error: failed to open: /Users/owner/Developer/KNOBLER-wt/T21/tests/e2e/target/debug/.cargo-build-lock

  Caused by:
    Operation not permitted (os error 1)
  ```
- `cargo fmt --manifest-path tests/e2e/Cargo.toml -- --check` -> exit 0 (no output).
- `git diff --check` -> exit 0 (no output).
- Note on `evidence/T21/CHECKS.txt`: `sh scripts/ci.sh --fast` passed in 100s, but skipped `apps/mac` (`SwiftPM atomic writes blocked inside nested Seatbelt sandbox`) and does not compile or execute `tests/e2e`.

## 2. Each `Accept:` clause rerun by me

Live probes were executed with `python3 - <<'PY'` against the freshly rebuilt `target/debug/knoblerd` over the private Unix socket (`daemon.sock`) and an authenticated loopback WebSocket (`/kcp`). `tests/e2e/tests/daemon_clients.rs` could not be compiled or run inside the reviewer sandbox because `tests/e2e/target/debug/.cargo-build-lock` returns `Operation not permitted`.

### Task Accept (`one dispatch and matching final revisions on all clients`)

- Command: `python3 - <<'PY'` creating `p1`, calling `plan.propose`, racing native `plan.approve` and web `plan.approve` at `expected_rev: 1` behind `threading.Barrier(2)`, and replaying `plan.approved` events on both native and web transports.
- Verbatim deciding output:
  ```text
  PROPOSE: {"id": "op-prop1", "jsonrpc": "2.0", "result": {"plan_id": "plan1", "rev": 1, "seq": 2, "state": "proposed"}}
  RACE_APPROVE: {"native": {"id": "op-app-native", "jsonrpc": "2.0", "result": {"dispatch_id": "dispatch-55a4c369e3e43672", "plan_id": "plan1", "rev": 2, "seq": 3, "state": "approved"}}, "web": {"error": {"code": -32001, "data": {"current_rev": 2, "kind": "stale_revision"}, "message": "\u05d4\u05d2\u05e8\u05e1\u05d4 \u05d4\u05e9\u05ea\u05e0\u05ea\u05d4. \u05d4\u05d1\u05e7\u05e9\u05d4 \u05dc\u05d0 \u05e9\u05d9\u05e0\u05ea\u05d4 \u05e0\u05ea\u05d5\u05e0\u05d9\u05dd. \u05e8\u05e2\u05e0\u05e0\u05d5 \u05d0\u05ea \u05d4\u05de\u05e6\u05d1 \u05d5\u05e0\u05e1\u05d5 \u05e9\u05d5\u05d1."}, "id": "op-app-web", "jsonrpc": "2.0"}}
  NATIVE_PLAN_APPROVED_COUNT: 1 REVS: [2] DISPATCH: ['dispatch-55a4c369e3e43672']
  WEB_PLAN_APPROVED: 1 [(2, 'dispatch-3361b644133787c5')]
  ```
- Code audit of `tests/e2e/tests/daemon_clients.rs:606-693`: attempt 30 fixed review 8 defects 1–2 (now verifies `kind_revs(&native, "plan.approved") == vec![2]`, `kind_revs(&on_web, "plan.approved") == vec![2]`, equality across native and web, and late-duplicate `stale_revision`).
- Result: **BLOCKED** — daemon control-plane revision fencing passes for concurrent same-revision approvals, **but** (a) `tests/e2e` cannot be rebuilt/run in the reviewer sandbox, (b) `crates/knoblerd/src/rpc.rs:546-595` only journals a synthetic `dispatch_id` without launching a worker and permits re-approving an already-approved plan at `rev: 2` (see adversarial probe #2), and (c) real Mac app / browser client runs are outside the sandbox.

### IOS-02 (`Concurrent approval from two devices yields one dispatch`)

- Command: same real-daemon native/web concurrent approval probe above.
- Result: **BLOCKED** for this task's Mac/web variant for the same reasons as Task Accept above. Phone-specific approval is deferred under D-13 (`Open at requirement level`).

### CORE-04 (`STOP from any client during a run: no fresh lease, files preserved, resume finishes with one completion per step`)

- Command: `python3 - <<'PY'` starting `r1` on `p1` and `p2`, issuing `run.stop(scope="global")` from `p1` web, attempting `run.start` on `p1` and `p2`, checking `p2` `run.stopped` events, and calling `run.resume` twice with `op-res1` and once with `op-res2` for `steps: ["s1", "s2"]`.
- Verbatim deciding output:
  ```text
  START_P1: {"id": "op-rs1", "jsonrpc": "2.0", "result": {"lease_id": "lease-6180904aa062f1af", "rev": 1, "run_id": "r1", "seq": 6, "state": "running"}}
  START_P2: {"id": "op-rs2", "jsonrpc": "2.0", "result": {"lease_id": "lease-7d865b5f5302c54c", "rev": 1, "run_id": "r1", "seq": 7, "state": "running"}}
  GLOBAL_STOP: {"id": "op-gstop", "jsonrpc": "2.0", "result": {"may_still_be_running": ["lease-6180904aa062f1af", "lease-7d865b5f5302c54c"], "rev": 2, "seq": 8, "stopped_projects": ["p1", "p2"]}}
  DENY_P1: {"error": {"code": -32000, "data": {"kind": "policy_denied"}, ...}}
  DENY_P2: {"error": {"code": -32000, "data": {"kind": "policy_denied"}, ...}}
  P2_STOP_EVENTS: 1
  RESUME_1: {"id": "op-res1", "jsonrpc": "2.0", "result": {"completed_steps": ["s1", "s2"], "rev": 3, "run_id": "r1", "seq": 10, "state": "running"}}
  RESUME_SAME: {"id": "op-res1", "jsonrpc": "2.0", "result": {"completed_steps": ["s1", "s2"], "rev": 3, "run_id": "r1", "seq": 10, "state": "running"}}
  RESUME_DIFF: {"id": "op-res2", "jsonrpc": "2.0", "result": {"completed_steps": [], "rev": 4, "run_id": "r1", "seq": 13, "state": "running"}}
  STEP_COMPLETED_COUNT: 2
  ```
- Code audit of `tests/e2e/tests/daemon_clients.rs:696-776`: attempt 30 fixed review 8 defect 3 (now checks `p1` and `p2` post-STOP `run.start` denial, `run.stopped` event count on both, and distinct-`op_id` resume replay).
- Result: **BLOCKED** — journaled control-plane checks pass, **but** `tests/e2e` cannot be run in the reviewer sandbox and `knoblerd` does not yet spawn or cancel real worker process groups or preserve real worker files (out-of-scope `crates/knoblerd/**`).

### CORE-01 (`Close every client, reopen, log out/in: one service instance, same data, clients reconnect`)

- Command: `python3 - <<'PY'` testing duplicate daemon exit code, abrupt daemon restart on the same port, reconnect + `project.get`, `device.revoke`, active-WS write after revoke, new-WS auth refusal before and after restart, and fresh login.
- Verbatim deciding output:
  ```text
  DUP_EXIT: 75
  RESTART_SAME_PORT: True PORT: 56449
  AFTER_RESTART_GET: {"id": "op-get-re", "jsonrpc": "2.0", "result": {"project": {"at": "2026-12-09T12:59:55.102076Z", "causation_op_id": "op-c1", "entity": "p1", "kind": "project.created", "payload": {"name": "\u05e9\u05dc\u05d5\u05dd"}, "prev_hash": "0000000000000000000000000000000000000000000000000000000000000000", "project_id": "p1", "rev": 1, "seq": 1}}}
  REVOKE: {"id": "op-rev1", "jsonrpc": "2.0", "result": {"revoked": 1}}
  REVOKED_NEW_WS: RuntimeError('HTTP/1.1 401 Unauthorized')
  REVOKED_AFTER_RESTART: RuntimeError('HTTP/1.1 401 Unauthorized')
  FRESH_LOGIN_STATUS: HTTP/1.1 101 Switching Protocols
  ```
- Code audit of `tests/e2e/tests/daemon_clients.rs:779-874`: attempt 30 fixed review 8 defects 4–5 (removed stale comment, keeps `open` WS across `device.revoke`, checks restart persistence and matching project rev after fresh login; cannot assert open-WS write rejection until `crates/knoblerd/src/gateway.rs:304-335` is fixed).
- Result: **BLOCKED** — transport-level single-instance lock, restart persistence, and new-connection revocation pass, **but** (a) `tests/e2e` cannot be run in the reviewer sandbox, (b) `crates/knoblerd/src/gateway.rs:304-335` still permits one committed write from an open WebSocket after `device.revoke` (out-of-scope bug), and (c) physical Mac sleep/wake and interactive Mac app / browser GUI close/reopen/logout require an owner run outside the sandbox.

### SEC-11 (`One STOP from the phone halts all running work; recovery shows what may still be running`)

- Command: live global STOP probe across `p1` and `p2` above plus post-`clear_global` check on `p2`.
- Verbatim deciding output: `GLOBAL_STOP`, `DENY_P1`, `DENY_P2`, `P2_STOP_EVENTS: 1`, and `ADV_P2_AFTER_P1_CLEAR` (`policy_denied`).
- Result: **BLOCKED** — journaled global STOP and `may_still_be_running` reporting pass, **but** `tests/e2e` cannot be run in the reviewer sandbox and halting real workers/VMs/brokers requires out-of-scope daemon-to-engine wiring in `crates/knoblerd/**`. Phone-specific STOP is deferred under D-13 (`Open at requirement level`).

## 3. Scope

- `python3 scripts/plan.py scope T21`:
  ```text
  41 files changed, 0 out of scope
  ```

## 4. Adversarial probes

1. **Active-WebSocket WRITE after `device.revoke` — FAILED (real security/revocation bypass, out of T21 paths)**
   - Setup: kept `ws1_re` connected, called `device.revoke` on `p1`, then immediately sent `project.update` (`{"name": "revoked-write"}`) on `ws1_re`.
   - Verbatim output:
     ```text
     REVOKE: {"id": "op-rev1", "jsonrpc": "2.0", "result": {"revoked": 1}}
     ADV_SNEAKY_EXC: EOFError("close frame: b'\\x03\\xf0session expired'")
     ADV_P1_AFTER_SNEAKY: {"id": "op-check-sneaky", "jsonrpc": "2.0", "result": {"project": {"at": "2026-12-09T12:59:56.111309Z", "causation_op_id": "op-sneaky-write", "entity": "p1", "kind": "project.updated", "payload": {"name": "revoked-write"}, "prev_hash": "c09ed948c3372ee1adbef64be7c9591f7ddc188fce6371b97e18fd87f58ef0d1", "project_id": "p1", "rev": 2, "seq": 14}}}
     ```
   - Cause: `crates/knoblerd/src/gateway.rs:304-335` dispatches `runtime.handle(...)` at line 308 **before** checking `runtime.authenticate(token)` at line 327. Note that `tests/e2e/tests/daemon_clients.rs:809-815` only sends a read (`project.get`) on `open`, whose reply is discarded before closing, so the e2e test cannot catch this until the daemon is fixed and a write-after-revoke assertion is added.
2. **Re-approving an already-approved plan at current `expected_rev: 2` — FAILED (double dispatch bug, out of T21 paths)**
   - Setup: after `plan1` was approved at `rev: 2` (`dispatch-55a4c369e3e43672`), called `plan.approve` again with a new `op_id` (`op-app-again-rev2`) at `expected_rev: 2`.
   - Verbatim output:
     ```text
     ADV_REAPPROVE_AT_REV2: {"id": "op-app-again-rev2", "jsonrpc": "2.0", "result": {"dispatch_id": "dispatch-ca00a89aba501d82", "plan_id": "plan1", "rev": 3, "seq": 4, "state": "approved"}}
     ```
   - Cause: `crates/knoblerd/src/rpc.rs:546-595` checks optimistic `expected_rev` in SQLite but never verifies that the plan is in `proposed` state (and not already `approved`), so approving at the post-approval revision mints a second `dispatch_id`.
3. **Forged cross-project global STOP from `p1` web token targeting `p2` — PASSED**
   - Output: `ADV_FORGED_STOP: {"error": {"code": -32003, "data": {"kind": "not_authorized"}, ...}, "id": "f1", "jsonrpc": "2.0"}`
4. **Lease isolation on `p2` after `p1` clears global STOP (`clear_global: true`) — PASSED**
   - Output: `ADV_P2_AFTER_P1_CLEAR: {"error": {"code": -32000, "data": {"kind": "policy_denied"}, ...}, "id": "rs2b", "jsonrpc": "2.0"}`
5. **Source inspection for real worker execution/cancellation**
   - `rg -n 'knobler-engine|knobler-manager|Command::new|\.kill\(|cancel\(' crates/knoblerd/src` -> exit 1 (`NO_MATCHES_EXIT_1`). `crates/knoblerd/Cargo.toml` does not depend on `knobler-engine` or `knobler-manager`.

## 5. Defects

### Out-of-scope defects (`crates/knoblerd/**` — for lead; cannot be fixed inside T21 write paths)
1. `crates/knoblerd/src/gateway.rs:304-335`: active-WebSocket revocation bypass. `runtime.handle(...)` runs at line 308 before `runtime.authenticate(token)` at line 327. Revalidate `token` inside the same `runtime` lock before dispatching `runtime.handle(...)`. Reproduce with adversarial probe #1 above.
2. `crates/knoblerd/src/rpc.rs:546-595`: `plan.approve` does not verify that `plan_id` exists in `proposed` state (and is not already `approved`), allowing a second `plan.approve` at `expected_rev: 2` to mint a second `dispatch_id` (`rev: 3`). Reproduce with adversarial probe #2 above.
3. `crates/knoblerd/src/rpc.rs:546-924`: `plan.approve`, `run.start`, `run.stop`, and `run.resume` journal synthetic `dispatch_id`/`lease_id` state without spawning or cancelling real worker processes / process groups.

### Non-blocking in-scope follow-ups (for next T21 pass once lead fixes `crates/knoblerd/**`)
1. `tests/e2e/tests/daemon_clients.rs:808-841`: once `gateway.rs:304-335` is fixed, replace or supplement the `project.get` read-after-revoke probe with a write (`project.update`) and assert `native_project_rev(&root, "p1") == before` (already noted in `REPORT.md:44`).
2. `tests/e2e/tests/daemon_clients.rs:670-680`: also compare `dispatch_id` across the native and web `plan.approved` events (currently compares `rev == 2` and event count), and once `rpc.rs:546-595` is fixed, assert re-approving `plan1` at `rev: 2` is rejected.
3. `evidence/T21/REPORT.md:3,39`: record exact `HEAD`/`main` commit SHAs and `rustc`/`cargo` versions; scope count is now `41 files changed, 0 out of scope`.

### Exact commands the lead must run outside the reviewer sandbox
```bash
cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture
cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings
sh scripts/ci.sh --fast   # outside nested Seatbelt sandbox so apps/mac SwiftPM is not skipped
```
Plus coordinated owner device verification on the physical Mac: launch the Mac app and web client against the real daemon, sleep/wake the Mac, verify both clients reconnect with matching revisions, and close/reopen/log out/log in the GUI clients.

## 6. Open at requirement level

- `IOS-02` & `SEC-11` phone variants: deferred to the iPhone phase (D-13); does not change this task's verdict.
- `CORE-01` physical Mac sleep/wake and interactive Mac app / browser GUI close/reopen/logout: owner device pass (T23 / owner run).
- `CORE-04` & `SEC-11` real worker/VM/broker process-group cancellation and file preservation: requires out-of-scope daemon-to-engine execution wiring in `crates/knoblerd/**`.

VERDICT: BLOCKED

Owner sign-off 2026-12-09 16:13: owner confirmed
VERDICT: PASS

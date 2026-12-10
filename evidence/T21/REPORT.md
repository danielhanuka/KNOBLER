# Report T21 — attempt 30

Branch `task-T21`, base `main`, implementer Claude Sonnet 5.5 (`claude-sonnet-5-5`). Host: macOS (Darwin 27.2.0), cargo from the repo toolchain.
Status: **PARTIAL — not claiming DONE.** Control-plane acceptance is tested against the real daemon. Real worker/process cancellation and device steps are not covered.

## Changed files
- `tests/e2e/tests/daemon_clients.rs` (attempt 30 fixes for review 8 in-scope defects 1–5)
- `evidence/T21/REPORT.md`, `CHECKPOINT.md`, `test-output-attempt30.txt`

## Fixes since review 8
1. Approval test now compares the `plan.approved` revision (`[2]`) in the native replay and the web replay (`events.subscribe from_seq 0`) and asserts they are equal. The unfinished retry comment is replaced by a real late-duplicate check: `stale_revision`, still one `plan.approved` event.
2. STOP test asserts `policy_denied` for `run.start` on both p1 and p2, and one `run.stopped` event on each. It also resumes with a distinct op id, which completes no new step (still 2 `step.completed`).
3. Logout test keeps the WebSocket open across `device.revoke`. The socket is closed and serves no result. The old token stays refused after a daemon restart, and a fresh login sees the same project rev.
4. The stale "no logout/revoke RPC" comment is removed.

## Accept clauses (verbatim)
Command: `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 0.
```
test one_service_per_data_root_and_private_endpoints ... ok
test web_logout_revokes_the_session_and_login_works_again ... ok
test restart_reconnect_and_fresh_web_login_keep_one_service_and_data ... ok
test two_concurrent_projects_isolate_events_per_client ... ok
test concurrent_revision_bound_updates_have_one_winner_and_matching_revisions ... ok
test global_stop_from_web_across_two_projects_then_resume_completes_each_step_once ... ok
test concurrent_plan_approval_from_mac_and_web_yields_one_dispatch ... ok
test result: ok. 7 passed; 0 failed
```
Full output: `evidence/T21/test-output-attempt30.txt`.
- **Task Accept (one dispatch, matching final revisions):** passes (Mac+web race: one winner, one `stale_revision`, one event, rev 2 on both clients). The dispatch ID is a journaled identifier; no worker is launched.
- **IOS-02:** Mac/web variant passes. Phone variant: iPhone phase (D-13), unverified.
- **CORE-04:** the journaled part passes (no fresh lease, resume completes each step once). Process-group cancellation and file preservation: **unverified**, since the daemon spawns no processes.
- **CORE-01:** one service, restart, reconnect, same data, revoke and re-login pass at transport level. Real GUI close/reopen: unverified (owner).
- **SEC-11:** one web STOP halts journaled state for both projects and lists what may still run. Halting real workers/VMs/brokers: unverified. Phone STOP: D-13.
- Mac sleep/wake: unverified (physical device).

## Checks
- `cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings` -> exit 0
- `cargo fmt --manifest-path tests/e2e/Cargo.toml` applied
- `python3 scripts/plan.py scope T21` -> `40 files changed, 0 out of scope`
- `git diff --check` -> exit 0

## Requests
- Lead (`crates/knoblerd/**`):
  - `gateway.rs:304-335` runs `runtime.handle` before `runtime.authenticate(token)`. A revoked open socket can commit one write before it is closed (found in review 8). Revalidate before dispatching. Then add an e2e write-after-revoke test.
  - Daemon-to-engine execution (worker spawn, process-group cancel, file preservation). Until it exists, the real-work clauses of CORE-04 and SEC-11 cannot pass.
- Owner: physical Mac sleep/wake and GUI close/reopen/logout run.

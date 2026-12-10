# T21 Outside-Sandbox Verification (Lead/Owner)

- Timestamp: 2026-12-09 14:12 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T21` (branch `task-T21`, synced with `main @ 938f664`)

## 1. Out-of-Scope `knoblerd` Fixes Landed on `main` (`938f664`)

Both security/correctness defects raised in `evidence/T21/REVIEW.md` §5 were fixed and unit-tested on `main` (`938f664`) before syncing `task-T21`:
- `crates/knoblerd/src/gateway.rs`: `websocket()` now revalidates `runtime.authenticate(token)` inside the `runtime` lock before calling `runtime.handle(...)`, blocking active-WebSocket writes after `device.revoke`.
- `crates/knoblerd/src/rpc.rs`: `plan.approve` now verifies `store.state(...)` is in `"plan.proposed"` or `"plan.revised"` state before committing, rejecting duplicate approvals on an already-approved plan while preserving `causation_op_id` idempotency.

## 2. Outside-Sandbox `tests/e2e`, `clippy`, Fast CI, and Scope Check

Commands:
```sh
cd /Users/owner/Developer/KNOBLER-wt/T21
cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture
cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings
TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T21/ sh scripts/ci.sh --fast
python3 scripts/plan.py scope T21
```

Verbatim deciding output:
```text
running 7 tests
test one_service_per_data_root_and_private_endpoints ... ok
one dispatch: dispatch-5de6ca2629b4ce75
test web_logout_revokes_the_session_and_login_works_again ... ok
test restart_reconnect_and_fresh_web_login_keep_one_service_and_data ... ok
test two_concurrent_projects_isolate_events_per_client ... ok
test concurrent_revision_bound_updates_have_one_winner_and_matching_revisions ... ok
test global_stop_from_web_across_two_projects_then_resume_completes_each_step_once ... ok
test concurrent_plan_approval_from_mac_and_web_yields_one_dispatch ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.29s
...
✔ Test run with 29 tests in 8 suites passed after 0.980 seconds.
ci: ok   mac test (5s)
100 tasks (77 done), 103 requirements, 17 agents, 0 errors
ci: ok   plan validate (0s)
libintl scan: 234 binaries
ci: ok   libintl scan (REL-06) (7s)
ci: ok   libintl scan selftest (8s)
ci: PASS in 149s (--fast)
41 files changed, 0 out of scope
```

## 3. Deferred Device / Phase Notes

- Physical Mac sleep/wake and interactive Mac app + browser GUI close/reopen verification remain tracked on `T22`/`T23`.
- Phone-specific `IOS-02` and `SEC-11` variants remain tracked in the iPhone phase (`T97`, D-13).

Result: **PASS** (exit 0).

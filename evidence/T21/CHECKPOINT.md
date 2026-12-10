# Checkpoint T21 — 2026-12-09 — OpenCode / Kimi K3.1 Pro (attempt 6)
## Done
- Resumed by reading `CHECKPOINT.md`, `CHECKS.txt`, `REVIEW.md`, the attempt-5 `REPORT.md`, and the evidence skill before changes. Branch/revision: `task-T21` at `5ff1a094bbac366f4939515502193dea902b3191`; original merge base with main: `6db7aa1baa4527c793e8b3c6db6e219f548fc291`.
- Kept all existing test work, supervisor checks, prior output files, and the independent review. No source changes have landed since the FAIL review.
- Rechecked the reported defect at `crates/knoblerd/src/rpc.rs:462-463` on both `HEAD` and `main`: public workflow methods are still returned as `PolicyDenied`. The missing daemon/engine integration is outside T21 write paths.
- Main Accept — fresh real-daemon probe exited 0; `workflow-probe-attempt6.txt` shows native and web `plan.approve: policy_denied`. Concurrent approval, one dispatch, and matching final run revisions cannot be exercised. **Fail / blocked, not PASS.**
- IOS-02 — native/web approval is refused, so the Mac/web variant cannot demonstrate one dispatch. **Fail / blocked; phone variant deferred under D-13.**
- CORE-04 — native/web `run.start`, `run.stop`, and `run.resume` all return `policy_denied`; lease exclusion, process-group cancellation, preserved work, and exactly-once resume have no runnable subject. **Fail / blocked.**
- SEC-11 — fresh output is `web run.stop: policy_denied`; event isolation is not global STOP or recovery evidence. **Fail / blocked; phone variant deferred under D-13.**
- Fresh environment is recorded in `environment-attempt6.txt`; the real-daemon targeted probe completed with exit 0 and is not acceptance evidence.
- CORE-01 — full suite exited 0; `test-output-attempt6.txt` shows `one_service_per_data_root_and_private_endpoints ... ok` and `restart_reconnect_and_fresh_web_login_keep_one_service_and_data ... ok` (5 supporting tests passed). Transport/process restart, reconnect, persisted data and fresh login pass. Actual GUI close/reopen, old-session logout invalidation, and physical sleep/wake remain **unverified**, so the overall clause is not PASS.
- Restart/reconnect work item — abrupt real-daemon restart and native/web reconnect pass at transport level; physical Mac sleep/wake and all-client GUI reconnect remain unverified and were not simulated.
- Deterministic checks: clippy `-D warnings` exit 0; fmt check exit 0 (no formatter diff); `git diff --check` exit 0 (no whitespace errors); `python3 scripts/plan.py scope T21` -> `30 files changed, 0 out of scope` at this checkpoint.
- Adversarial false-success probe (`adversarial-attempt6.txt`) finds only `project.update` in the concurrency test: `plan.approve present: False`, `run dispatch methods present: False`, `T21 approval/STOP DONE count: 0`. The green supporting/blocker suite provides **0 DONE** evidence for T21 approval/STOP acceptance.
- Final attempt-6 `REPORT.md` records every clause, exact commands, verbatim deciding output, fresh environment, file list, requests, and BLOCKED next action. Final scope is `30 files changed, 0 out of scope`.
## Next
- Done; hand to the supervisor as BLOCKED. Land the out-of-scope daemon/engine workflow integration and logout/revocation flow, replace blocker-only coverage with real acceptance scenarios, and coordinate the physical Mac/client run before rerunning T21.
## Decisions
- Do not substitute `project.update`, event isolation, or a green policy-denial probe for concurrent approval, one dispatch, global STOP, or recovery acceptance.
- Do not modify product code, merge newer code, redirect Cargo targets, alter permissions, or otherwise work around scope/sandbox enforcement.
- Physical Mac sleep/wake and actual GUI close/reopen require owner coordination; do not sleep the shared Mac during other supervised work.
## Open questions / blockers
- Required daemon-to-engine approval/execution/global-STOP/resume integration and supported web logout/revocation remain absent at this revision.
- Physical Mac sleep/wake and actual Mac/browser GUI reconnect still require a coordinated owner run.
## How to verify what is done
- `cargo test --manifest-path tests/e2e/Cargo.toml --test daemon_clients workflow_families_are_refused_without_side_effect -- --exact --nocapture` -> exit 0; all six workflow methods print `policy_denied` on both transports. This confirms the blocker, not PASS.
- `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 0; 5 supporting tests passed, 0 failed. This is not approval/STOP acceptance.
- `cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings` -> exit 0.
- `cargo fmt --manifest-path tests/e2e/Cargo.toml -- --check` -> exit 0, no formatter output.
- `git diff --check` -> exit 0, no whitespace-error output.
- `python3 scripts/plan.py scope T21` -> `30 files changed, 0 out of scope`.
- `git show HEAD:crates/knoblerd/src/rpc.rs` and `git show main:crates/knoblerd/src/rpc.rs` -> both contain `method if public_method(method) => return Err((ErrorKind::PolicyDenied, None))` for the workflow family.
- The prior independent `REVIEW.md` ends `VERDICT: FAIL`; its product and test-coverage findings remain applicable until the out-of-scope integration lands.

## Attempt 27 — 2026-12-09 (Claude Sonnet 5.5)
- Rechecked blocker: `crates/knoblerd/src/rpc.rs:463` on both `task-T21` and current `main` (71a4389) still returns `PolicyDenied` for all public workflow methods (`grep -n "public_method(method)"` -> line 463 on both). No daemon/engine integration has landed, so approve/dispatch, STOP and resume have no runnable subject.
- No test or evidence changes made; the attempt-6 REPORT.md (BLOCKED) and REVIEW.md (FAIL) still stand. Re-running would repeat the same result.
- Next: lead must land the out-of-scope workflow integration (or a task that does) before T21 is re-dispatched; further attempts before then waste quota.

## Review Attempt 6 — 2026-12-09 — Antigravity / Gemini 4 Neon (High)
- Reviewed `task-T21` at `0cdf3bc66249b8dccd0d6e8fed6effc4877544ed` (with `main` at `d1529776876235e6291c28c1e15a150a796b9e87`, implementer `claude:sonnet` / prior attempt-6 suite by `opencode-go/kimi-k3.1-pro`).
- Rebuilt `knoblerd` (`cargo build -p knoblerd --locked` -> exit 0) and ran `cargo test -p knoblerd --locked` (exit 0, including `rpc::tests::unwired_families_are_refused_with_policy_denied`).
- Attempted `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` and `cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings`: both exited 101 with `Operation not permitted (os error 1)` opening `tests/e2e/target/debug/.cargo-build-lock`. `cargo fmt --manifest-path tests/e2e/Cargo.toml -- --check` exited 0.
- Ran live adversarial probes against freshly rebuilt `target/debug/knoblerd` over real Unix socket and WebSocket transports:
  - Concurrent `plan.approve` from native + web -> both `policy_denied`, rev remains 1 (0 dispatches).
  - Web `run.stop` on own project `p1` -> `policy_denied`; on other project `p2` -> `not_authorized` (`crates/knoblerd/src/rpc.rs:342-350`).
  - `plan.propose`, `run.start`, `run.stop`, `run.resume`, `approval.answer`, `device.revoke` -> `policy_denied` on both transports.
  - CORE-01 live probe confirmed single-instance lock (exit 75), restart/reconnect data persistence (rev 2), and no session revocation (old web token stays valid after minting a new one).
- Verified `crates/knoblerd/Cargo.toml` does not depend on `knobler-engine` or `knobler-manager`, and `crates/knoblerd/src/rpc.rs:462-463` refuses all public workflow methods on both `HEAD` and `main`.
- Decision: emit `VERDICT: BLOCKED` in `evidence/T21/REVIEW.md` (while recording explicit product-level FAIL on workflow Accept clauses and 0 DONE) because (1) no implementer within `tests/e2e/**` can land the required out-of-scope daemon-to-engine wiring, global web STOP, and session revocation in `crates/knoblerd/**`, (2) `tests/e2e` cannot be built/run in the reviewer sandbox due to the build-lock denial, and (3) physical Mac sleep/wake and interactive GUI close/reopen/logout require an owner run outside the sandbox.
- Next: lead/owner lands out-of-scope daemon workflow integration + logout/revocation, updates `tests/e2e/tests/daemon_clients.rs`, and runs the e2e suite and physical Mac/client pass outside the sandbox.

## Attempt 28 — 2026-12-09 (Claude Sonnet 5.5)
- `main` (4a5fc50, "knoblerd: wire workflow RPCs (plan/run/step/device.revoke) for T21") now implements `plan.approve`, `run.start/stop/resume`, `step.complete`, `device.revoke` (`git show main:crates/knoblerd/src/rpc.rs`, ~1133 lines added). The blocker named in attempt 27 is lifted on main.
- `task-T21` (c30bfff) does NOT contain it: `crates/knoblerd/src/rpc.rs:463` still returns `PolicyDenied`. Syncing with main is the supervisor's job (AGENTS.md rule 7; I must not merge), so I cannot build or run the real acceptance scenarios from this worktree. No tests or code were changed; nothing was run (unverified).
- Next: supervisor merges main into task-T21, then re-dispatch T21. Work then: replace the blocker-only probe in `tests/e2e/tests/daemon_clients.rs` (`workflow_families_are_refused_without_side_effect`) and the `project.update` race with real `plan.approve` concurrency (one dispatch), global STOP across two projects from web, resume (one completion per step), and logout via `device.revoke`. Physical Mac sleep/wake stays an owner run.

## Review Attempt 7 — 2026-12-09 — OpenCode / GPT-6 Luna
- Started from `5bb0a69e625b336826934cbc595eaa9dd4242ff8` on `task-T21`; task branch now includes merged workflow wiring commit `4a5fc50`, so attempt-28's stale "task lacks wiring" blocker no longer applies.
- Rebuilt successfully: `cargo build -p knoblerd --locked` -> exit 0.
- `cargo test -p knoblerd --locked` -> exit 0; 22 passed, 1 ignored. New workflow unit tests pass for concurrent plan approval, dedup dispatch, global STOP / lease blocking / step resume and session revocation.
- Re-ran e2e suite: `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 101, exact cause `tests/e2e/target/debug/.cargo-build-lock: Operation not permitted (os error 1)`. Do not redirect build targets or bypass sandbox.
- Fresh `python3 scripts/plan.py scope T21` -> `39 files changed, 0 out of scope`.
- Next: probe the freshly rebuilt daemon over native socket and web websocket for actual T21 acceptance. Existing `tests/e2e/tests/daemon_clients.rs` remains explicitly blocker-only and does not test the wired commands.
- Open: source indicates web auth is project-scoped before global STOP dispatch and run methods appear to mutate daemon workflow journal; establish actual consequences in live adversarial probes. Physical GUI close/reopen, sleep/wake and logout require a device/owner run.
- Verification so far: `cargo build -p knoblerd --locked`; `cargo test -p knoblerd --locked`; `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture`; `python3 scripts/plan.py scope T21`.
- Main task Accept — fresh real-daemon probe raced native Unix-socket and web WebSocket `plan.approve` at the same `plan1` revision. Native won with revision 2 and a `dispatch_id`; web got `stale_revision` (`current_rev: 2`). The accepting success represents only a persisted `plan.approved` event/synthetic dispatch ID: `rpc.rs:546-595` stores it and does not invoke a worker/engine. No actual dispatch or matching final run revisions across clients observed. **FAIL.**
- IOS-02 Mac/web variant — same fresh concurrent approval probe: one winner and one stale response; no real dispatch was observed. Phone variant remains open under D-13 and is not required for this task verdict. **FAIL for this task's Mac/web scenario; phone open at requirement level.**
- CORE-04 — same real daemon accepted two `run.start` records, then authenticated web `run.stop(scope=global)` returned both projects and lease IDs in `may_still_be_running`; a new p2 `run.start` was denied; retrying `run.resume` with the same `op_id` returned the same completed step list. However, the daemon only journals run/lease state; it spawned no worker/process group, so cancellation and real file preservation are not exercised. **FAIL (the control-state subset works; required real execution/cancellation not demonstrated).**
- Next: verify CORE-01 by direct daemon restart/reconnect if possible; run adversarial global STOP across web project scoping and inspect implementations for process cancellation; then document SEC-11, rebuild/check outputs, and final scope.
- Open: same as above; no physical Mac GUI, sleep/wake or phone interaction performed. E2E Cargo test is blocked by sandbox lock denial; do not workaround.
- CORE-01 — direct live probe against rebuilt daemon: duplicate daemon for same data root exited 75; daemon restarted on same port; native `project.get` returned persisted rev 1; old web token reconnected after restart (HTTP 101); `device.revoke` returned revoked=1; old token then got HTTP 401; fresh token got HTTP 101. This verifies daemon/process persistence and transport-level logout/login, not actual GUI close/reopen or physical Mac sleep/wake. **Partial; clause unverified overall.**
- SEC-11 — direct live probe created projects p1/p2, started journaled runs in both, and sent `run.stop(scope=global)` through authenticated web p1; result listed `stopped_projects=["p1","p2"]` and both lease IDs in `may_still_be_running`; a new p2 run was denied. No actual processes/workers were launched or cancelled, so halt-all-work requirement **FAIL**. Phone stop remains open under D-13.
- Adversarial case — authenticated web token scoped to p1 forged `run.stop(scope=global)` with `project_id=p2`; real daemon returned `not_authorized`. A properly scoped request with `project_id=p1` did cross-project global-stop state as expected.
- Source adversarial evidence: `rg -n 'knobler-engine|knobler-manager|Command::new|\\.kill\\(|cancel\\(' crates/knoblerd/src` returned no matches. The newly wired `plan.approve` creates an `approved` event and derives an ID, while `run.start` creates a lease record; no worker dispatch or process-group cancellation exists in this daemon.
- Next: write final review with exact outputs, disclose every acceptance status and owner/device steps, rerun scope and diff whitespace check, then stop.
- Additional independent validation: `cargo clippy -p knoblerd --all-targets --locked -- -D warnings` -> exit 101 on unrelated `crates/knobler-store/src/snapshot.rs:189` (`clippy::type_complexity`). `cargo fmt --all -- --check` -> exit 1 with format diffs throughout unrelated crates; no formatting files changed. `git diff --check` -> exit 0. `python3 scripts/plan.py scope T21` -> `39 files changed, 0 out of scope`.
- Supervisor `CHECKS.txt` says `sh scripts/ci.sh --fast` exit 0, but it skipped Mac SwiftPM and does not run the Rust e2e scenarios. Its green result is not T21 workflow acceptance evidence.
- Final decision: **FAIL**. Product-level live state-machine checks now work, but approved plans only receive a synthetic dispatch ID and run lease records; there is no actual dispatch, worker/process group, or cancellation. The e2e scenarios remain stale (project-update race / blocker test), and cannot be rebuilt because the e2e Cargo build lock returns `Operation not permitted`.
- Final next: supervisor/owner must implement and test daemon-to-engine execution/cancellation and refresh `tests/e2e/tests/daemon_clients.rs`; separately coordinate physical GUI close/reopen and Mac sleep/wake. No `Operation not permitted` workaround attempted.
- `evidence/T21/REVIEW.md` written; final scope/diff checks rerun after report: `python3 scripts/plan.py scope T21` -> `39 files changed, 0 out of scope`; `git diff --check` -> exit 0.
- Done; hand to supervisor. Final verdict is `FAIL`.

## Attempt 29 — 2026-12-09 (Claude Sonnet 5.5)
- Replaced the stale blocker probe in `tests/e2e/tests/daemon_clients.rs` with real-daemon scenarios against the wired workflow RPCs: `concurrent_plan_approval_from_mac_and_web_yields_one_dispatch` (native + web race, one winner, one `stale_revision`, one `plan.approved` event), `global_stop_from_web_across_two_projects_then_resume_completes_each_step_once`, `web_logout_revokes_the_session_and_login_works_again`.
- `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 0, 7 passed, 0 failed (ran 3x, stable). Output: `evidence/T21/test-output-attempt29.txt`. Clippy `-D warnings` and `cargo fmt` clean. Scope: 39 files, 0 out of scope.
- Still open (outside my paths): the daemon only journals runs/leases; it spawns no worker or process group, so real cancellation and file preservation are not exercised. Physical Mac sleep/wake and GUI close/reopen are owner-run. Phone variants belong to the iPhone phase (D-13).

## Review Attempt 8 — 2026-12-09 — Antigravity / Gemini 4 Neon (High)
- Reviewed `task-T21` at `5dc3255c3485328b4ff2f1c4cbe6dcd00129aec4` (base/main `4a5fc50c84f49d55239daa310349bf3a1cfd12f3`, implementer `claude:sonnet`, attempt 29).
- Rebuild & checks observed:
  - `cargo build -p knoblerd --locked` -> exit 0.
  - `cargo test -p knoblerd --locked` -> exit 0 (22 passed, 0 failed, 1 ignored).
  - `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 101 (`Operation not permitted (os error 1)` opening `tests/e2e/target/debug/.cargo-build-lock`).
  - `cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings` -> exit 101 (same build-lock `Operation not permitted`).
  - `cargo fmt --manifest-path tests/e2e/Cargo.toml -- --check` -> exit 0.
  - `git diff --check` -> exit 0; `python3 scripts/plan.py scope T21` -> `40 files changed, 0 out of scope`.
- Live probes against freshly rebuilt `target/debug/knoblerd`:
  - Concurrent native + web `plan.approve`: 1 winner (`rev: 2`, `dispatch-72b55749817a7453`), 1 `stale_revision` (`current_rev: 2`), idempotent winner retry returns same dispatch.
  - Global STOP from web (`p1`) across active runs in `p1` and `p2`: returns `stopped_projects: ["p1", "p2"]` and both lease IDs in `may_still_be_running`, denies new `run.start` on both `p1` and `p2`, appends `run.stopped` for `p2`, and `run.resume` completes `s1`/`s2` once across both identical-`op_id` retry and distinct-`op_id` retry (`STEP_COMPLETED_COUNT: 2`).
  - Adversarial revocation probe: **FOUND REAL SECURITY BUG** in `crates/knoblerd/src/gateway.rs:304-335` — after `device.revoke` (`revoked: 1`), an already-open WebSocket sent `project.update` (`{"name": "revoked-write"}`), which committed (`rev: 2, seq: 13`) BEFORE line 327 revalidated the token and closed the socket.
- In-scope defects found in `tests/e2e/tests/daemon_clients.rs` and `evidence/T21/REPORT.md`:
  - `daemon_clients.rs:629-640` never checks matching final plan revision (`rev == 2`) or `dispatch_id` across both clients (`project.get` returns project rev 1 and only checks `contains_key("result")`; `count_kind` only substring-matches).
  - `daemon_clients.rs:642-643` leaves an unimplemented comment (`// A retry of the winning op is idempotent...`) followed immediately by `drop(daemon);`.
  - `daemon_clients.rs:646-707` omits `p1` post-STOP `run.start` denial, `p2` `run.stopped` event check, and distinct-`op_id` resume idempotency check.
  - `daemon_clients.rs:470-471` has a stale comment claiming no logout/revoke RPC exists.
  - `daemon_clients.rs:710-740` drops the WS before `device.revoke` and never checks persistence across restart or data equality after fresh login.
  - `evidence/T21/REPORT.md` self-declares `PARTIAL — not claiming DONE` and omits required `task-evidence` sections (revision/tool/model, environment, verbatim outputs, file list).
- Decision: `VERDICT: FAIL` (fixable in-scope test/report defects plus real daemon revocation bypass bug; exact lead commands and `Open at requirement level` items documented in `REVIEW.md`).

## Attempt 30 — 2026-12-09 (Claude Sonnet 5.5)
- Fixed review 8 in-scope defects 1–5 in `tests/e2e/tests/daemon_clients.rs`; rewrote REPORT.md in the task-evidence format. 7/7 e2e pass (`test-output-attempt30.txt`), clippy and fmt clean, scope 40 files 0 out of scope.
- Open (outside paths): revoked-socket write bypass in `gateway.rs`, no real worker execution/cancel, device steps. Listed under Requests.

## Review Attempt 9 — 2026-12-09 — Antigravity / Gemini 4 Neon (High)
- Reviewed `task-T21` at `ad308a94fd0c46c8ee4a28fcfb0031b1f29ae407` (base/main `4a5fc50c84f49d55239daa310349bf3a1cfd12f3`, implementer `claude:sonnet`, attempt 30 commit `61ebba7`).
- Attempt 30 resolved the 5 fixable in-scope test defects in `tests/e2e/tests/daemon_clients.rs` from review 8 and rewrote `evidence/T21/REPORT.md` honestly with verbatim test output and explicit Lead/Owner requests.
- Rebuild & checks rerun by reviewer:
  - `cargo build -p knoblerd --locked` -> exit 0 (`Finished dev profile in 0.05s`).
  - `cargo test -p knoblerd --locked` -> exit 0 (22 passed, 0 failed, 1 ignored).
  - `cargo test --manifest-path tests/e2e/Cargo.toml -- --nocapture` -> exit 101 (`Operation not permitted (os error 1)` opening `tests/e2e/target/debug/.cargo-build-lock`).
  - `cargo clippy --manifest-path tests/e2e/Cargo.toml --all-targets -- -D warnings` -> exit 101 (same build-lock `Operation not permitted`).
  - `cargo fmt --manifest-path tests/e2e/Cargo.toml -- --check` -> exit 0; `git diff --check` -> exit 0; `python3 scripts/plan.py scope T21` -> `41 files changed, 0 out of scope`.
- Live probes against freshly rebuilt `target/debug/knoblerd` over Unix socket + WebSocket:
  - Concurrent native + web `plan.approve`: 1 winner (`rev: 2`, `dispatch-55a4c369e3e43672`), 1 `stale_revision` (`current_rev: 2`), 1 `plan.approved` event visible on both native and web replays.
  - Global STOP from web (`p1`) across active runs on `p1` and `p2`: stops both (`["p1", "p2"]`), returns both lease IDs in `may_still_be_running`, denies fresh `run.start` on `p1` and `p2` (`policy_denied`), delivers `run.stopped` to `p2`, and `run.resume` completes `["s1", "s2"]` once across identical and distinct `op_id`s (`STEP_COMPLETED_COUNT: 2`).
  - CORE-01 transport checks: duplicate daemon exit 75, abrupt restart on same port preserves data (`rev: 1`), `device.revoke` rejects new WS (`HTTP/1.1 401 Unauthorized`) including after restart, fresh login succeeds (`HTTP/1.1 101`).
- Adversarial probes:
  - Active-WebSocket WRITE after `device.revoke` (`project.update` on open socket): STILL FAILS — `crates/knoblerd/src/gateway.rs:304-335` commits `rev: 2, seq: 14` (`"name": "revoked-write"`) before closing the socket at line 327.
  - Re-approving an already-approved plan at `expected_rev: 2` (`plan.approve` with fresh `op_id`): STILL FAILS — `crates/knoblerd/src/rpc.rs:546-595` mints a second `dispatch_id` (`dispatch-ca00a89aba501d82`, `rev: 3, seq: 4`) without checking that the plan is in `proposed` state.
  - Forged cross-project global STOP (`p1` token targeting `p2`): PASSED (`not_authorized`).
  - Lease isolation on `p2` after `p1` `clear_global: true`: PASSED (`policy_denied`).
  - Source audit: `rg -n 'knobler-engine|knobler-manager|Command::new|\.kill\(|cancel\(' crates/knoblerd/src` -> 0 matches (exit 1); `crates/knoblerd/Cargo.toml` does not depend on `knobler-engine` or `knobler-manager`.
- Decision: `VERDICT: BLOCKED` in `evidence/T21/REVIEW.md`. All fixable in-scope test defects from review 8 are addressed, and every remaining blocker is outside T21 implementer scope and/or impossible inside the reviewer sandbox: (1) reviewer sandbox denies `tests/e2e/target/debug/.cargo-build-lock` (`Operation not permitted`) while `scripts/ci.sh --fast` neither runs `tests/e2e` nor builds `apps/mac`, (2) out-of-scope daemon bugs in `crates/knoblerd/src/gateway.rs:304-335` and `crates/knoblerd/src/rpc.rs:546-924` (revocation write bypass, re-approval double-dispatch, and lack of real worker/process-group execution/cancellation), and (3) physical Mac sleep/wake and interactive GUI close/reopen/logout require an owner run.
- Next: hand to lead/owner to run the out-of-sandbox e2e verification commands, land the `crates/knoblerd/**` fixes, and coordinate the physical Mac/GUI pass before re-running T21.

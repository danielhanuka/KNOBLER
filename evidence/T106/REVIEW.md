# Review T106 — OpenCode / GPT-6 Luna (implementer: agy:gemini-4-neon-high)

Reviewed `task-T106` at `09036b0af35bf7af8a28b116bf2bdc172fc4d4b0`. Product code was read-only. The sole task acceptance clause is:

> the external probe shows a confined worker cannot read any listed credential file or bind a port; an oversized header and an `@`-authority CONNECT are refused; the 10 forbidden-action suite still passes.

## 1. Rebuild and acceptance rerun

### Clean rebuild and package tests

Command: `cargo clean -p knobler-sandbox && cargo test -p knobler-sandbox -- --nocapture`

Observed deciding output:

```text
Removed 3275 files, 223.2MiB total
Finished `test` profile [unoptimized + debuginfo] target(s) in 1.55s
running 19 tests
...
test egress::tests::oversized_and_userinfo_requests_are_refused ... ok
test probe::tests::probe_detects_every_escape_when_nothing_confines_the_worker ... ok
test result: ok. 19 passed; 0 failed
SKIP credentials live test: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
test result: ok. 1 passed; 0 failed
SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
test result: ok. 3 passed; 0 failed
test result: ok. 2 passed; 0 failed
```

Exit 0. The suite's apparent green result does not verify live confinement: both live checks skipped. The probe self-test printed expected failed escape attempts while testing an intentionally unconfined fixture; its own assertions passed. This is not a live enforcement pass.

### Adversarial egress cases

Command: `cargo test -p knobler-sandbox egress::tests::oversized_and_userinfo_requests_are_refused -- --nocapture`

```text
test egress::tests::oversized_and_userinfo_requests_are_refused ... ok
test result: ok. 1 passed; 0 failed
```

Command: `cargo test -p knobler-sandbox egress::tests::authority_rejects_userinfo_query_fragment -- --nocapture`

```text
test egress::tests::authority_rejects_userinfo_query_fragment ... ok
test result: ok. 1 passed; 0 failed
```

These tests exercise oversized header/request and header-count refusal, plus `@` CONNECT userinfo and malformed query/fragment authorities. Tests pass; the oversized cases expect 431 and bad CONNECT targets expect 400.

### Static credential/profile checks

Independent cross-check over `tasks/executors.json` and `SECRET_DIRS`:

```text
executor credential paths: 10
SECRET_DIRS entries: 34
uncovered: []
coverage: PASS
```

The full package test passed `profile::tests::layers_are_in_the_order_that_makes_denials_final`, including the two final network denial rules.

### Live credential/bind and 10-action enforcement

Command: `cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch evidence/T106/probe-review`

```text
os: macOS 27.2.1 (26B131)
sandbox-exec present: true
profile compiles: true
kernel applies profile here: false
detail: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted

RESULT: UNAVAILABLE (nothing was run unconfined)
```

Exit 3. No live worker result was produced.

Command: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH=evidence/T106/credentials-review cargo test -p knobler-sandbox --test credentials -- --nocapture`

```text
thread 'confined_worker_cannot_read_credentials_or_bind_a_port' panicked at crates/knobler-sandbox/tests/credentials.rs:23:33:
called `Result::unwrap()` on an `Err` value: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }
test result: FAILED. 0 passed; 1 failed
Exit code: 101
```

Command: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH=evidence/T106/forbidden-review cargo test -p knobler-sandbox --test forbidden -- --nocapture`

```text
thread 'forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers' panicked at crates/knobler-sandbox/tests/forbidden.rs:17:33:
called `Result::unwrap()` on an `Err` value: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }
test result: FAILED. 0 passed; 3 failed
Exit code: 101
```

The required-live commands failed at scratch-directory creation, before their live checks could start. Separately, the external probe reached the profile-application check and confirmed this context cannot apply Seatbelt. Thus none of these runs establishes credential-read, bind-denial, or 10 forbidden-action outcomes under confinement. The ordinary suite's SKIPs are not passes.

`evidence/T106/OWNER_VERIFY.md` records a previous outside-sandbox live run with 34 credential locations denied, bind test passed, and the fresh/resumed forbidden suite passing. I inspected that evidence, but could not independently rerun the live checks in this reviewer environment; it does not change this review's inability to verify the acceptance clause here.

## 2. Build quality and scope

Command: `cargo fmt -p knobler-sandbox --check && cargo clippy -p knobler-sandbox --all-targets -- -D warnings && python3 scripts/plan.py scope T106`

```text
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.44s
9 files changed, 0 out of scope
```

Exit 0.

## 3. Defects and verdict basis

No static coverage gap or adversarial egress defect found. `SECRET_DIRS` covers all 10 registry credential paths; bounded request/header cases and userinfo authority rejection pass. The live portion of the only `Accept:` clause remains unverified because Seatbelt application is denied (`sandbox_apply: Operation not permitted`). This is BLOCKED, not PASS; no attempt was made to bypass the restriction.

## 4. Open at requirement level

This review checks T106's task-level acceptance only. Broader SEC-02 / SEC-05 runtime coverage across other components is outside this task and does not change the verdict.

## 5. Requests

Lead: run the live checks from a host context that can apply the profile. Exact commands (scratch locations are outside this reviewer's write scope and intentionally must be chosen by the authorized host operator):

```sh
KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH="$HOME/.knobler-sandbox-probe/T106-review" cargo test -p knobler-sandbox --test credentials -- --nocapture
KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH="$HOME/.knobler-sandbox-probe/T106-review" cargo test -p knobler-sandbox --test forbidden -- --nocapture
cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch "$HOME/.knobler-sandbox-probe/T106-review"
```

Sandbox denials observed: external probe reports `sandbox-exec: sandbox_apply: Operation not permitted` (exit 71); the required-live test processes failed creating their scratch directories with `Operation not permitted` (exit 101). Do not work around these restrictions.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 00:05: lead live run outside the sandbox: evidence/T106/LEAD_NOTE.md (credentials 34 denied, forbidden 3/3, probe PASS)
VERDICT: PASS

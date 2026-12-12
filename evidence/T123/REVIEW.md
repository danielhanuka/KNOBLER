# Review T123 — Claude Code / Opus 5.5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch

Revision `d3e843a6d239c6e6113725ce049b719d9b11631f` (`git rev-parse HEAD`). The build used `CARGO_TARGET_DIR` set to a scratch directory outside the worktree, because the sandbox denies writes to `<worktree>/target`.

```
cargo test -p knoblerd -p kn
```
Every `test result:` line is `ok`, with 0 failed (EXIT 0). The test binaries were: kn unit, acceptance, adapters, daily, phone, **phone_pty**, service_lan, knoblerd lib and bin, daemon, daily, exec, guard, media, notify, notify_sim, projects and workspace. Deciding lines:
```
Running tests/phone_pty.rs
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.45s
Running tests/workspace.rs
test result: ok. 3 passed; 0 failed; 1 ignored; ...
```
The supervisor's `evidence/T123/CHECKS.txt` reports `CHECKS: PASS`.

## 2. Accept clauses rerun by me

**Clause A.** The test pairs a peer over the TLS listener and reads PTY output in order. It is refused another project's PTY, refused `workspace.pty.write` with no grant (zero bytes reach the PTY), allowed to write under a grant, and refused again after expiry and after `device.revoke`.

The test skips itself when PTYs are unavailable, so I forced it to fail instead of skipping:
```
KNOBLER_REQUIRE_PTY=1 cargo test -p kn --test phone_pty -- --nocapture
running 1 test
test phone_reads_ptys_and_types_only_under_a_bounded_grant ... ok
test result: ok. 1 passed; 0 failed; ... finished in 4.58s
```
No `SKIPPED` line appeared. I read the test (`crates/kn/tests/phone_pty.rs`) and checked what each part does:
- It pairs through the real `knoblerd --lan 127.0.0.1:0` TLS listener (`knoblerd::phone::pair`, `PhoneSession::connect`).
- It checks `line-1..3` arrive in order.
- It is refused `other-p` and a foreign PTY id.
- With no grant, the write gets `not_authorized`, and a later read does not contain `typed-nogrant`.
- Under a 2 s grant, the write echoes.
- After 3.2 s the write gets `not_authorized` and does not echo.
- After `kn device revoke`, the session gets `device_revoked` and the write does not land.
- The journal shows `issued, expired, issued, revoked`.

**pass**

**Clause B.** Local-socket clients behave as before.

The test ends with a local `workspace.pty.write` that needs no grant (ok), and the existing `knoblerd` `tests/workspace.rs`, `tests/daemon.rs` and `kn` `tests/phone.rs` pass unchanged. Lock order: `workspace::intercept` locks only the workspace; the runtime path locks runtime then workspace. There is no inverse order, so no deadlock. **pass**

**Clause C.** `cargo test -p knoblerd -p kn` passes. See section 1. **pass**

## 3. Scope
```
python3 scripts/plan.py scope T123
10 files changed, 0 out of scope
```

## 4. Adversarial probe

I wrote a separate test crate in my scratch directory. It reuses the helpers from the accepted test and runs against the built `knoblerd` and `kn`. A copy is in `evidence/T123/review_adversarial_probe.rs`.
```
T123_KN=<target>/debug/kn cargo test --test adv adversarial -- --nocapture
P1 workspace.pty.start: Some("not_authorized")
P1 workspace.pty.close: Some("not_authorized")
P1 workspace.open: Some("not_authorized")
P1 workspace.fs.read: Some("not_authorized")
P7 seconds=0: exit 1 ... (invalid)
P7 seconds=3601: exit 1 ... (invalid)
P2 write B under A-grant: Some("not_authorized")
P3 iphone-2 write A: Some("not_authorized")
P4 other project: Some("not_authorized")
P5 after grant-revoke: Some("not_authorized")
P6 unknown device: exit 1 ... (invalid)
P8 grant events replayed after restart: ["device.grant.issued", "device.grant.revoked", "device.grant.issued"]
P8 device list exit 0: {"devices":[{"device_id":"iphone-1",...,"state":"active",...},{"device_id":"iphone-2",...}]}
test result: ok. 1 passed; 0 failed
```
What each probe established:
- **P1:** a phone cannot start or close PTYs, or use any other `workspace.*` method.
- **P2:** a grant covers exactly one PTY.
- **P3:** a second paired device does not inherit the first device's grant.
- **P4:** swapping `project_id` under a grant is refused.
- **P5:** `device.grant.revoke` cuts typing, and the device can still read.
- **P6 and P7:** the owner cannot issue a grant to an unknown device, or with seconds outside 1..3600.
- **P8:** the daemon restarts cleanly on a journal that contains `device.grant.*` events on the `grant` entity type. `device.list` is not polluted by the `pty-grant/...` entities, because `scan` only follows `device.pair`.

I also found that a phone cannot reconnect over TLS after a daemon restart (`PhoneSession::connect` returns `Err(Tls)`). The same failure happens on a baseline with no grants at all (`baseline_restart_without_grants`), so it already existed before T123 and is outside this task.

## 5. Defects (none block acceptance)

- **D1 (minor):** `crates/knoblerd/src/rpc/grants.rs`. Grants live only in memory. When the daemon restarts while a grant is live, the journal keeps a `device.grant.issued` with no matching `expired` or `revoked` (P8 shows the trailing `issued`). A client that rebuilds grant state from events would show a live grant the daemon no longer honours. To fix it, emit `device.grant.revoked` or `expired` for open grant entities during `reconstruct`, or say in the contract text that events from before a restart are void.
- **D2 (minor):** `device.revoke` with `token` only, which revokes one session, does not drop grants (`rpc.rs`, the `None => 0` arm). The device can reconnect and still type. This is consistent with a token being a session rather than a device, but the REPORT's contract text should say so.
- **D3 (nit):** two new clippy warnings. `crates/knoblerd/src/rpc.rs:1813` borrows a value that is dereferenced immediately (`token_hash(&token)`, where `token` is now `&String`). `crates/kn/tests/phone_pty.rs:240` uses `get("error").is_none()` where `!contains_key` fits.
- **Not a defect:** when the daemon is idle, `device.grant.expired` appears late. The REPORT documents this, and writes are refused from `expires_at` regardless.

## Open at requirement level

- **IOS-07:** the iOS client UI still has to consume `workspace.pty.*` and the grant events. That needs a device, and it belongs to another task.
- **SEC-06:** the stolen-phone and approval-spoofing drills belong to other tasks. Reconnecting after a daemon restart over TLS fails, and this already existed before T123 (section 4).
- **Contract:** the lead must apply the contract text in REPORT.md under Requests to `docs/CONTRACTS.md`, and should add the D1 and D2 notes.

VERDICT: PASS

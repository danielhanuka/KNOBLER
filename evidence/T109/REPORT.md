# Report T109
1. Task T109, branch `task-T109`, base 91fbadc, Claude Code (claude-sonnet-5-5).
2. Environment: macOS (Darwin 27.2.0), rustc 1.100.1 (20ddd0171 2026-11-25); build used `CARGO_TARGET_DIR=$TMPDIR/target` because the sandbox denies creating `target/` in the worktree root.
3. Acceptance
   - Clause: a test peer pairs over the TLS listener, reads the same plan revision and status as a local client, sends a revision-bound approve and a STOP, and after `device.revoke` the peer's next request is refused and its socket closed.
     Command: `cargo test --offline -p kn --test phone`
     Output:
```
running 5 tests
test pairing_is_refused_without_a_listener_or_an_announced_key ... ok
test an_unannounced_phone_cannot_complete_tls_pairing ... ok
test the_listener_never_binds_a_non_approved_address ... ok
test two_devices_approving_one_revision_yield_one_dispatch ... ok
test phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.96s
```
     Test `phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke` does: `kn device pair` -> pairing over TLS -> events.subscribe summary equals the local client's (plan.proposed, rev 1, state proposed) -> stale approve refused (stale_revision) -> approve at rev 1 lands -> run.stop lands -> `kn device revoke --device` -> next request on the open socket gets `device_revoked` and the socket is closed; a reconnect with the revoked key is refused. Result: pass.
   - Clause: a replayed sequence number is refused. Same test: seq 1 re-sent on a new connection -> `replayed` with next_seq hint, socket closed. Result: pass.
   - Clause: the listener does not accept on a non-approved interface. `the_listener_never_binds_a_non_approved_address`: `--lan` 0.0.0.0, 8.8.8.8, 100.64.0.1 and 2001:db8::1 each exit 77 with no ready line and no socket. Result: pass for bind refusal. A connection arriving from a non-approved peer address is refused by `accept_mutual`/`accept_message` (T28 code, covered by T28 tests); I could not originate such a connection here: unverified end to end.
   - IOS-02 concurrent approval: `two_devices_approving_one_revision_yield_one_dispatch`: two paired devices approve rev 1 together; one success, one stale_revision, one `plan.approved` event. Result: pass.
   - SEC-06 drills: unannounced key holding a valid code is refused at TLS and the code is single use (`an_unannounced_phone_cannot_complete_tls_pairing`); phone cannot call device.*, local.*, run.start (not_authorized). Result: pass.
   Regression: `cargo test --offline -p knoblerd -p kn` all suites pass (existing device.revoke web-session test included).
4. Fixtures: none.
5. Files
   - crates/knoblerd/src/lan.rs (new): TLS listener loop and per-connection handling
   - crates/knoblerd/src/phone.rs (new): frame codec, refusals in Hebrew, test/native peer client
   - crates/knoblerd/src/rpc/phone.rs (new): pairing offers, device table from the journal, signed-message handling
   - crates/knoblerd/src/rpc.rs: phone state, Session.device, device.pair/list, device.revoke revokes devices
   - crates/knoblerd/src/main.rs, lib.rs, Cargo.toml: `--lan`, ready line `lan`, rustix `event` feature
   - crates/kn/src/main.rs: `kn device pair|list|revoke`, `--device`, `--device-public`
   - crates/kn/Cargo.toml, crates/kn/tests/phone.rs: dev dependency and acceptance test
6. Requests
   - Cargo.lock gains one edge (kn -> knobler-policy); regenerate at merge.
   - knobler-policy: add `DeviceKey::from_pkcs8` (and a Keychain-backed `DaemonIdentity` constructor). Today the Mac key is generated per daemon start, so paired phones must re-pair after a restart (journal records survive, the Mac key does not).
   - knobler-policy: let `accept_mutual` admit an unpinned client for a pairing-only connection. Until then the phone announces its key to the Mac first (`kn device pair --device-public`).
   - No SE approval proof is required on `plan.approve` from the phone yet (revision, digest and expiry bind via the existing plan checks only); wire `PairingRegistry::verify_approval` once the iPhone task defines the plan digest encoding.
   - MEMORY: agent sandboxes cannot create `target/` in the worktree root; use `CARGO_TARGET_DIR=$TMPDIR/target`.
7. Open risks
   - `accept_mutual` handshakes serially (5 s socket timeout), so one slow LAN host can delay others; idle session sockets drop after 5 s (client reconnects, sequence persists in the journal).
   - `device.revoke` with no `--device` revokes every web session and every device of the project; with `--device` it revokes only that device.
   - Live-socket revocation is lazy by design: effective at the next request, plus TLS refusal for new connections.

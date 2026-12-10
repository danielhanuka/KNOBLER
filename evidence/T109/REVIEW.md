# Review T109 — Claude Code, Opus 5.5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch at 03ea0784f7897bf83e8747e39739d6660e60b635
- `CARGO_TARGET_DIR=$TMPDIR/t109r cargo build --offline -p knoblerd -p kn --tests` -> `Finished dev profile ... ; exit 0`
- Regression: `CARGO_TARGET_DIR=$TMPDIR/t109r cargo test --offline -p knoblerd -p kn -p knobler-policy` -> exit 0, 24 `test result: ok` lines, none with failures (2 tests ignored by design in existing suites).
- `cargo clippy --offline -p knoblerd -p kn --all-targets`: there are warnings only at lines this diff does not touch (rpc.rs:865/1603/2324/2392, knobler-policy, knobler-projects, knobler-store), so they are pre-existing. None are in lan.rs, phone.rs, rpc/phone.rs or kn.
- Supervisor CHECKS.txt: `CHECKS: PASS` (ci --fast exit 0).

## 2. Accept clauses, rerun by me
Command: `CARGO_TARGET_DIR=$TMPDIR/t109r cargo test --offline -p kn --test phone`. I ran it 4 times with the same result:
```
test pairing_is_refused_without_a_listener_or_an_announced_key ... ok
test an_unannounced_phone_cannot_complete_tls_pairing ... ok
test the_listener_never_binds_a_non_approved_address ... ok
test two_devices_approving_one_revision_yield_one_dispatch ... ok
test phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.99s
```
I read the test source (crates/kn/tests/phone.rs) to confirm what each clause checks:
- **Pairs a test peer over the TLS listener**: `kn device pair` issues the code, then `pair()` runs over `connect_mutual` (rustls, TLS 1.3 only, pinned keys in both directions) against the daemon started with `--lan 127.0.0.1:0`. **pass**
- **Reads the same plan revision and status as a local client**: the `events.subscribe` summary from the phone (kind, entity, rev, state) is `assert_eq!` to the local Unix-socket client's summary, and that summary must contain `plan.proposed` at rev 1 with state `proposed`. **pass**
- **Revision-bound approve and a STOP**: an approve at rev 7 gets `stale_revision`, an approve at rev 1 succeeds, `run.stop` succeeds, and the local view then shows `plan.approved` and `run.stopped`. **pass**
- **After `device.revoke` the peer's next request is refused and its socket closed**: `kn device revoke --device iphone-1` returns `devices_revoked: 1`. The next message on the *already open* session gets `refused device_revoked`, then `session.read().is_err()` shows the socket is closed. A reconnect with the revoked key is refused. **pass**
- **A replayed sequence number is refused**: seq 1 is re-signed and sent on a new connection. The answer is `replayed` with `next_seq`, and then the socket is closed. **pass**
- **The listener does not accept on a non-approved interface**: for `--lan` 0.0.0.0, 8.8.8.8, 100.64.0.1 and 2001:db8::1 the daemon exits 77 with the Hebrew "רשת מקומית מאושרת" message, prints no ready line and creates no socket. `bind_approved_lan` checks `is_approved_lan` before binding. As defence in depth, `accept_mutual`/`admit` also refuse a peer address that is not approved (T28 code). **pass**
- I also checked that the IOS-02 concurrency extra works: two paired devices approve rev 1 together, which yields one success, one `stale_revision` and one `plan.approved`.

## 3. Scope
`python3 scripts/plan.py scope T109` -> `14 files changed, 0 out of scope`

## 4. Adversarial probes
I used a scratch crate outside the repo ($TMPDIR/t109adv) with path dependencies on this branch. It copies the test helpers from phone.rs.
- TLS version: `openssl s_client -tls1_2 -connect 127.0.0.1:<lan>` -> `tlsv1 alert protocol version ... SSL alert number 70`. With `-tls1_3` the handshake runs, but no client cert means no admission. Only TLS 1.3 is served.
- A phone naming another project (`project.get` on `other-project`) -> `not_authorized`. A phone calling `device.revoke` -> `not_authorized`. A garbage KCP payload inside a valid signed message -> `invalid`, and the daemon keeps running.
- A sequence that jumps ahead (seq+10) -> refused as `replayed` and the socket is closed. The T28 registry requires contiguous sequence numbers, which is stricter than "monotonic". Acceptable, but the label is misleading (see defects).
- `kn device revoke --project P` with no `--device` (revoke-all) -> `{"devices_revoked":1,"revoked":0}`. The open phone socket's next request gets `refused device_revoked`.
- Restarting the daemon after a revoke: `device list` still shows `revoked` (the journal persists). The phone's old Mac pin no longer connects, because the Mac key is regenerated per process (this was already disclosed in REPORT Requests).
- Idle TCP connection held open to the LAN port: a legitimate phone session was served only after **4.70 s**. The accept loop performs the TLS handshake serially with a 5 s timeout.

## 5. Defects (none block the Accept clause)
- crates/knoblerd/src/lan.rs:39-45 — `accept_mutual`, which includes the TLS handshake, runs on the single accept thread. Any LAN host can stall every phone connection for about 5 s per idle socket. To reproduce: hold `TcpStream::connect(lan)` open, then connect a paired phone (observed 4.70 s). Fix: accept the TCP connection, then do the handshake in the per-connection thread (this needs a split accept/handshake API in knobler-policy). The implementer disclosed it under Open risks.
- crates/knoblerd/src/rpc.rs (device.revoke): a retried op_id returns the cached `revoked` count but leaves out `devices_revoked`, so the response shape differs on retry. Cosmetic.
- A sequence gap is reported to the phone as `replayed` ("ההודעה כבר התקבלה") even though the message is new. The behaviour comes from the T28 registry; the label is misleading for a client trying to resync. `next_seq` is included, so a client can recover.
- The Mac identity is per process, so every daemon restart requires re-pairing. This was disclosed, and a Keychain-backed key is requested in REPORT. It matters for IOS-01 usability, not for this Accept clause.

## Open at requirement level
- SEC-06 stolen-phone and approval-spoofing drills on a real device, Secure Enclave approval proof on `plan.approve` (REPORT Requests: `verify_approval` not wired), and explicit off-LAN owner decision flow.
- IOS-01 physical iPhone app showing plan/diff/status at the same revision (this task proves only protocol parity with a test peer); IOS-02 from the real app.
- Pairing a phone whose key was not pre-announced (`accept_mutual` cannot admit unpinned keys; requested in REPORT).

VERDICT: PASS

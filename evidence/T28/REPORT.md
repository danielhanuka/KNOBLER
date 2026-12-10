# Report T28

1. Task T28, branch `task-T28`, base `7cdef42751a977be59b8e57f61040afc5ec41f67` (HEAD equals `merge-base` with `main`; the work is uncommitted), tool Grok 4.7.

2. Environment: Darwin arm64, macOS 27.2.1 (26B131), rustc 1.100.1 (`20ddd0171` 2026-11-25), cargo 1.100.1 (`3acc79c0c` 2026-11-05). `CARGO_TARGET_DIR` was `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T28/target`.

3. Acceptance. One command covers every clause:

```
export CARGO_TARGET_DIR="${TMPDIR}/target"
cargo test -p knobler-policy --offline -- --test-threads=8
```

Deciding output (compile progress trimmed):

```
running 8 tests
test grants_are_reapplied_when_a_dispatched_worker_resumes ... ok
test approved_in_scope_write_is_allowed_on_fresh_and_resumed_workers ... ok
test pre_approval_write_is_denied_on_fresh_and_resumed_workers ... ok
test every_decision_is_journaled_and_check_ids_cannot_be_reused ... ok
test budget_and_taint_are_enforced ... ok
test out_of_scope_write_is_denied_on_fresh_and_resumed_workers ... ok
test stale_approval_is_denied_on_fresh_and_resumed_workers ... ok
test tampering_with_any_policy_row_is_detected ... ok

test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.63s

running 11 tests
test approval_without_biometric_fails ... ok
test mutual_confirmation_rejects_a_forged_mac ... ok
test pairing_code_expires ... ok
test revoked_device_requests_fail ... ok
test off_lan_requires_an_explicit_owner_decision ... ok
test replayed_message_fails ... ok
test re_pair_list_keeps_live_devices_only ... ok
test replay_survives_a_new_registry ... ok
test stolen_phone_and_approval_spoofing_drills ... ok
test tls_on_the_approved_lan_pins_device_keys ... ok
test unsigned_replayed_and_expired_approvals_are_rejected ... ok

test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The last block is `Doc-tests knobler_policy`.

### Revoked device requests fail
- Command: the suite above.
- `revoked_device_requests_fail ... ok` and `tls_on_the_approved_lan_pins_device_keys ... ok` (empty pin list after revoke; handshake fails both sides).
- result: pass

### A replayed message fails
- Command: the suite above.
- `replayed_message_fails ... ok` and `replay_survives_a_new_registry ... ok`.
- result: pass

### Pairing code expires
- Command: the suite above.
- `pairing_code_expires ... ok`.
- result: pass

### SEC-06: stolen-phone and approval-spoofing drills pass
- Command: the suite above.
- `stolen_phone_and_approval_spoofing_drills ... ok`.
- `off_lan_requires_an_explicit_owner_decision ... ok` (off-LAN only after a journaled owner decision).
- `mutual_confirmation_rejects_a_forged_mac ... ok`.
- result: pass

### SEC-12: unsigned, replayed, or expired approval is rejected
- Command: the suite above.
- `unsigned_replayed_and_expired_approvals_are_rejected ... ok`.
- result: pass

### SEC-12: approval without biometric fails
- Command: the suite above.
- `approval_without_biometric_fails ... ok`.
- result: pass

### Existing policy tests
- The same command ran `tests/acceptance.rs`: 8 passed, 0 failed.
- result: pass

4. Fixture hashes: none. Tests generate keys in process and use a temporary store. No fixture file was added.

5. Files added or changed:
- `Cargo.lock` — locked the pairing crates. `ring` is named and not linked.
- `crates/knobler-policy/Cargo.toml` — pinned `aws-lc-rs`, `rcgen`, `rustls`, `time`, `zeroize`.
- `crates/knobler-policy/src/lib.rs` — appended `pub mod pairing;`.
- `crates/knobler-policy/src/pairing/mod.rs` — public pairing surface.
- `crates/knobler-policy/src/pairing/error.rs` — pairing errors.
- `crates/knobler-policy/src/pairing/codec.rs` — canonical encodings and the public journal snapshot.
- `crates/knobler-policy/src/pairing/identity.rs` — device key, Mac identity, phone identity, biometric gate.
- `crates/knobler-policy/src/pairing/lan.rs` — approved-LAN address check.
- `crates/knobler-policy/src/pairing/registry.rs` — issue, complete, revoke, off-LAN, messages, approvals.
- `crates/knobler-policy/src/pairing/tls.rs` — mutual TLS 1.3 on the approved LAN.
- `crates/knobler-policy/src/pairing/THIRD_PARTY.md` — tag, commit, digest, license.
- `crates/knobler-policy/tests/pairing.rs` — acceptance tests.
- `evidence/T28/CHECKPOINT.md`, `evidence/T28/REPORT.md`.

6. Requests:
- `Operation not permitted` when cargo tried to create `/Users/owner/Developer/KNOBLER-wt/T28/target5qiJlI`. The seatbelt allows writes under an existing `<worktree>/target`, and that directory is absent. The build used `CARGO_TARGET_DIR` in the session TMPDIR, which the seatbelt already allows.
- MEMORY: a missing worktree `target/` cannot be created under the seatbelt; set `CARGO_TARGET_DIR` to the session TMPDIR.
- No contract change. `python3 scripts/plan.py scope T28` printed `0 files changed, 0 out of scope` because it diffs `main...HEAD` and this work is uncommitted.
- `ring` must stay feature-off. Do not enable it to satisfy a lockfile warning.

7. Open risks and the next action:
- This crate does not talk to a Secure Enclave or to Face ID. `sign_approval` refuses `biometric: false` and otherwise signs with the software key the caller loaded. The phone UI is T78.
- QUIC and the blind relay are T73. Off-LAN here is only the journaled owner decision and the address check.
- Unused pairing offers are memory-only and disappear on restart. Revocation, trust expiry, sequence, and off-LAN are journaled.
- The TLS verifier trusts the pin list it is given. Callers must pass a fresh `pinned_peers` after revoke or expiry.
- Next action: independent review. Do not commit.

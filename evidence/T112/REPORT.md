# Report T112

**Attempt 31 (Claude Code, claude-sonnet-5-5): ready for checks and review. The scope block of attempts 2-6 is resolved: `main` (`3f96b1e`) adds `src/remote/**` and `tests/**` to the T112 paths.**

## 0. Attempt 31 (2026-12-10)

- No code change. `CARGO_TARGET_DIR="${TMPDIR}target"`.
- `cargo test -p knobler-policy --offline` exit 0; `cargo test -p knoblerd --offline` exit 0.
- Every file changed in `git diff --stat main...HEAD` is under `src/pairing/**`, `src/remote/**`, `tests/**` or `evidence/T112/`, all allowed by the row on `main`.
- `python3 scripts/plan.py scope T112` in this worktree still prints the 3 `src/remote/` files, because the branch has not synced `main`'s ledger yet. The supervisor's sync does that; scope is unverified after the sync.
- `src/remote/` is needed because it signs, verifies and issues certificates with the `pairing::DeviceKey` that D-17 moves to P-256: with those files as on `main` the crate does not compile (checked in attempt 2).

Sections 1-7 below are from attempt 1.

## 1. Task
T112, branch `task-T112`, base `210eb62`. Claude Code, claude-sonnet-5-5.

## 2. Environment
macOS 27.2.1, arm64, rustc 1.100.1. `CARGO_TARGET_DIR="${TMPDIR}target"`.

## 3. Acceptance

### 3.1 `cargo test -p knobler-policy` passes; P-256 client completes mutual TLS with the listener; Ed25519 client refused
Command: `cargo test -p knobler-policy` (exit 0). Deciding lines:
```
test pairing::p256::tests::a_key_planted_in_the_subject_is_not_the_device_key ... ok
test remote::pipe::tests::relay_refuses_an_ed25519_client ... ok
test ed25519_server_is_refused_with_a_typed_error ... ok
test unpinned_p256_client_is_still_refused ... ok
test ed25519_client_is_refused_with_a_typed_error ... ok
test p256_client_certificate_completes_mutual_tls ... ok
```
All `test result:` lines of that run:
```
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.91s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.15s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
Result: pass.

### 3.2 Replay and revoke refusals unchanged
`git diff HEAD --quiet -- crates/knobler-policy/tests/pairing.rs crates/knobler-policy/tests/remote.rs` succeeds (both files untouched), and in the same run:
```
test revoked_device_requests_fail ... ok
test replayed_message_fails ... ok
test replay_survives_a_new_registry ... ok
test tls_on_the_approved_lan_pins_device_keys ... ok
test unsigned_replayed_and_expired_approvals_are_rejected ... ok
test replayed_message_and_ciphertext_fail ... ok
test stolen_phone_revoke_fails_closed ... ok
```
Result: pass.

### 3.3 `cargo test -p knoblerd` still passes against the new keys
Command: `cargo test -p knoblerd` (exit 0):
```
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 21 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 2.47s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test results_that_pass_alone_but_break_together_are_caught_by_the_queue ... ok
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.18s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 13.31s
test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.33s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
The two ignored tests carry `ignore` in files this task did not change.
The end-to-end phone tests against the real daemon live in `kn`: `cargo test -p kn --test phone`:
```
test pairing_is_refused_without_a_listener_or_an_announced_key ... ok
test an_unannounced_phone_cannot_complete_tls_pairing ... ok
test the_listener_never_binds_a_non_approved_address ... ok
test two_devices_approving_one_revision_yield_one_dispatch ... ok
test phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.02s
```
Result: pass.

Not run: a physical iPhone or Secure Enclave key (unverified; T19). The test peers are rustls/rcgen, not Apple's TLS stack.

## 4. Fixtures
None used or added.

## 5. Files (all under `crates/knobler-policy/`)
- `src/pairing/p256.rs` (new): certificate key parser, signature verify, offered schemes, typed handshake refusal.
- `src/pairing/identity.rs`: P-256 key generation and signing.
- `src/pairing/tls.rs`: P-256 certificates and verifiers. The old byte-window key scan, which would read a key planted in the subject name, is replaced by the strict SubjectPublicKeyInfo parser.
- `src/pairing/mod.rs`, `src/pairing/error.rs`: module and docs; `PairError::UnsupportedKey`.
- `src/remote/pipe.rs`: relay server on P-256 with the shared parser; its parser tests moved to `p256.rs`.
- `src/remote/e2e.rs`: hello signatures on P-256.
- `src/remote/error.rs`: wire code 17 for `UnsupportedKey`.
- `tests/p256.rs` (new).
No dependency changes.

## 6. Requests
- T19 (phone side) must use this format. `device_public`, `se_public`, `mac_public`: the 32-byte x-coordinate (CryptoKit `compactRepresentation`; bytes 1..33 of `SecKeyCopyExternalRepresentation`). Signatures: raw 64-byte `r || s` (`rawRepresentation`), not DER. To verify the Mac's signature, try both `02 || x` and `03 || x`; to pin the Mac certificate, compare x.
- `apps/mac/Features/Notify/ApprovalBinding.swift` still says the enclave key travels as a separate `se_p256_signature` because policy uses Ed25519. That is now out of date; for the lead to schedule.
- `knoblerd` `describe()` (`crates/knoblerd/src/phone.rs`) has no arm for `UnsupportedKey`, so it would get the generic Hebrew "invalid request" text. A handshake refusal sends no frame today. Add a "pair the device again" message if it should reach the user.
- `Operation not permitted`: `cargo` creating `./target` in the worktree root (used `$TMPDIR` instead); `git checkout --` on `index.lock` (while undoing formatting that `cargo fmt -p` applied to three untouched `redact` files; restored with `git show HEAD:path`, and `git status` shows them clean).
- `cargo clippy --all-targets -- -D warnings` fails on code this task did not change: `knobler-store/src/snapshot.rs:189`, `pairing/registry.rs:207` and `:570`, `pairing/tls.rs` (`&got != MARK`).

## 7. Open risks and next action
- Journal rows of devices paired with Ed25519 keep their 32 bytes and show as active until revoked, expired or re-paired. They cannot authenticate. Re-pairing the same id replaces the row (D-17).
- An Ed25519 `e2e` hello or message carries no key type, so by itself it fails as `BadSignature`; the TLS layer in front returns `UnsupportedKey` first.
- Next: supervisor checks and review.

## Attempt 32: review defect D1 fixed
- `crates/knobler-policy/src/pairing/registry.rs`: `verify_approval` journals the approval under `se:<sha256(approval message)>` instead of the signature hash, so a malleated (`s -> n-s`) or re-randomized ECDSA signature of the same approval is `Replayed`.
- New test `tests/approval_malleability.rs`. Command: `cargo test --offline -p knobler-policy` -> all ok (incl. `malleated_approval_signature_is_a_replay ... ok`); `cargo test --offline -p knoblerd` -> ok.
- Physical iPhone / Secure Enclave check: unverified (T19).

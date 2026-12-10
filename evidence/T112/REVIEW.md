# Review T112 (review attempt 2) — Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

Review attempt 1 failed on D1 (ECDSA signature malleability bypassed approval replay). This review checks the attempt-32 fix and reruns every Accept clause.

## 1. Rebuilt from the task branch at `2e0f0fad82f7c50e6cd913ce35c702ebc08da00b`
`CARGO_TARGET_DIR="${TMPDIR}t112rev2"`: a fresh target dir, not the implementer's or my attempt-1 dir. The clean build succeeded.

## 2. Each `Accept:` clause rerun by me

### 2.1 `cargo test -p knobler-policy` passes, with P-256 mTLS, Ed25519 refusal, and replay and revoke refusals unchanged
`cargo test -p knobler-policy --offline` -> `EXIT 0`. Deciding lines:
```
test pairing::p256::tests::a_key_planted_in_the_subject_is_not_the_device_key ... ok
test remote::pipe::tests::relay_refuses_an_ed25519_client ... ok
test malleated_approval_signature_is_a_replay ... ok
test ed25519_server_is_refused_with_a_typed_error ... ok
test unpinned_p256_client_is_still_refused ... ok
test ed25519_client_is_refused_with_a_typed_error ... ok
test p256_client_certificate_completes_mutual_tls ... ok
test revoked_device_requests_fail ... ok
test replayed_message_fails ... ok
test unsigned_replayed_and_expired_approvals_are_rejected ... ok
test replay_survives_a_new_registry ... ok
test replayed_message_and_ciphertext_fail ... ok
test stolen_phone_revoke_fails_closed ... ok
```
Every `test result:` line was `ok` (3, 0, 8, 1, 2, 4, 11, 6, 11, 3, 4, 0 passed; 0 failed).
`git diff --quiet main -- crates/knobler-policy/tests/pairing.rs crates/knobler-policy/tests/remote.rs` succeeds. The pre-existing replay and revoke tests were not changed, and they pass against P-256 keys.
The D1 fix (`src/pairing/registry.rs:464-465`) now keys the approval journal entity on `sha256(approval_bytes(digest, revision, expires_at, device_id))` instead of `sha256(signature)`. This is the robust fix that review 1 recommended. The message includes `device_id`, so two devices that approve the same revision still record separately (`kn` `two_devices_approving_one_revision_yield_one_dispatch` passes, see 2.2).
Result: pass.

### 2.2 `cargo test -p knoblerd` still passes against the new keys
`cargo test -p knoblerd --offline` -> `EXIT 0`:
```
test result: ok. 2 passed; 0 failed; 0 ignored; ...
test result: ok. 21 passed; 0 failed; 1 ignored; ...
test result: ok. 2 passed; 0 failed; 0 ignored; ...
test result: ok. 3 passed; 0 failed; 0 ignored; ...
test result: ok. 15 passed; 0 failed; 0 ignored; ...
test result: ok. 4 passed; 0 failed; 0 ignored; ...
test result: ok. 3 passed; 0 failed; 0 ignored; ...
test result: ok. 2 passed; 0 failed; 0 ignored; ...
test result: ok. 3 passed; 0 failed; 1 ignored; ...
test result: ok. 0 passed; 0 failed; 0 ignored; ...
```
Extra check: `cargo test -p kn --test phone --offline` -> `test result: ok. 5 passed; 0 failed` (`EXIT 0`). This includes `phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke` and `two_devices_approving_one_revision_yield_one_dispatch`.
Result: pass.

## 3. Scope
`python3 scripts/plan.py scope T112` -> `17 files changed, 0 out of scope`. CHECKS.txt ends with `CHECKS: PASS`.

## 4. Adversarial probes
- **Re-run of the review-1 malleability probe:** it is now the in-tree test `tests/approval_malleability.rs`, which is byte-identical in logic to `evidence/T112/review-probe/malleable.rs`. It passes, so the `s -> n-s` twin returns `Replayed`.
- **New probe** (`evidence/T112/review-probe/adversarial_attempt2.rs`): a scratch crate outside the repo, `${TMPDIR}t112probe2`, that depends on `knobler-policy` by path. Run: `cargo test --offline --test adv -- --nocapture`:
```
fresh-nonce signatures differ: true
first: Ok(())
re-signed same approval: Err(Replayed)
bit-flipped sig: Err(BadSignature)
zero sig: Err(BadSignature)
new revision: Ok(())
foreign key same device id: Err(BadSignature)
test result: ok. 1 passed; 0 failed; ...
```
  The results:
  - A second, re-randomized ECDSA signature of the same approval is a replay.
  - A tampered signature, an all-zero `(r, s)` signature and a different key that claims the same device id are all refused.
  - A genuinely new revision is still accepted once.
- **By reading:**
  - No other replay key in `crates/knobler-policy/src` or `crates/knoblerd/src` hashes signature bytes. The grep found only hex encoding for the wire.
  - Device-message replay stays keyed on `seq`.

## 5. Defects
- D1 (review 1): **fixed**, verified above.
- D2 (minor, not blocking, outside paths): `knoblerd` `describe()` has no Hebrew text for `UnsupportedKey`. It is already filed under Requests in REPORT.md.
- Note (not blocking): Ed25519-era approval journal rows were keyed on the signature hash. They cannot collide with the new message-hash keys, and Ed25519 devices can no longer produce valid signatures, so old rows cannot be replayed.

## Open at requirement level
- SEC-06 / IOS-01: no physical iPhone, Secure Enclave key or Apple TLS stack was exercised (T19). The tests use rustls/rcgen peers.

VERDICT: PASS

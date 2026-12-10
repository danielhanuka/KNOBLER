# Review T28 (attempt 5)

Reviewer: Sonnet 5.5 (implementer: grok:default).

## Commands and observed output
- `python3 scripts/plan.py scope T28` -> `15 files changed, 0 out of scope`.
- `evidence/T28/CHECKS.txt`: `ci: ok cargo test`, web build ok, exit 0.
- `cargo test -p knobler-policy --test pairing` -> `running 11 tests ... test result: ok. 11 passed; 0 failed`.
  Includes revoked_device_requests_fail, replayed_message_fails, replay_survives_a_new_registry, pairing_code_expires,
  approval_without_biometric_fails, unsigned_replayed_and_expired_approvals_are_rejected,
  stolen_phone_and_approval_spoofing_drills, tls_on_the_approved_lan_pins_device_keys, off_lan_requires_an_explicit_owner_decision.

## Accept clauses
- Revoked device requests fail: PASS (accept_message and verify_approval check `record.revoked` first; test passes).
- Replayed message fails: PASS (strict `seq == next_seq`, persisted in the store; survives a new registry).
- Pairing code expires: PASS.
- SEC-12 unsigned/replayed/expired/no-biometric rejected: PASS.

## Adversarial inspection
Read `registry.rs` accept_message/verify_approval. Signature is bound to device id, digest, revision and expiry and checked
against the stored SE public key; replay keyed on signature hash in the store; off-LAN peers denied without owner decision.
Tests cover forged, bit-flipped, transplanted-to-another-device, changed digest/revision, stale, boundary expiry, and
stolen-phone (post-revoke) cases.

## Defects / notes (non-blocking)
- `biometric` is an unsigned boolean in `ApprovalProof`; real biometric binding depends on the Secure Enclave key policy (T78). The implementer disclosed this.
- Unused pairing offers are memory-only; TLS verifier trusts the caller-supplied pin list. Both disclosed.
- Real Secure Enclave and QUIC are out of scope (T78/T73).

VERDICT: PASS

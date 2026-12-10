# Review T73 — claude-api-sonnet (Claude Sonnet 5.5) (implementer: Grok 4.7)

1. Rebuilt from task branch `task-T73` at b200ea7: `CARGO_TARGET_DIR=/tmp/t73r-target cargo test -p knobler-policy --offline` exit 0. Suites: lib 3, acceptance 8, injection 2, pairing 11, redact 6, review_fixes 3, triage 4, remote 11, all ok. `evidence/T73/CHECKS.txt` ends `CHECKS: PASS`.

2. Accept clause, rerun by me (same command). Verbatim deciding lines:
```
test direct_listener_refuses_unauthenticated_public_bind ... ok
test expired_trust_fails_closed ... ok
test replayed_message_and_ciphertext_fail ... ok
test direct_path_is_chosen_when_both_are_configured ... ok
test approval_spoofing_fails ... ok
test relay_carries_approval_and_stop_as_ciphertext ... ok
test relay_drops_unauthenticated_bytes ... ok
test stolen_phone_revoke_fails_closed ... ok
test relay_rejects_a_role_claimed_by_the_wrong_device ... ok
test two_processes_approve_and_stop_over_the_relay ... ok
test off_lan_requires_an_owner_decision ... ok
test result: ok. 11 passed; 0 failed
```
I read the tests I rely on. They exercise the clause: approval and STOP complete over the relay after the direct socket is closed (the stand-in for off-LAN, two local processes per the Accept text); the relay capture contains the phone key but not the plaintext marker; revoke closes a live session before the approval is dispatched and a later hello fails Revoked; replayed plaintext returns Replayed, replayed ciphertext returns Rejected; spoofed approvals (no biometric, device-key signature, wrong digest, unsigned, reuse) all fail with distinct errors while a good approval and STOP still work. Result: pass for the two-local-process stand-in. Real cellular: unverified, accepted at T24 per the task text.

Crypto review (read e2e.rs, record.rs, relay.rs, session.rs): only aws-lc-rs (X25519, Ed25519 verify, HKDF-SHA256, AES-256-GCM), sha2, rustls, rcgen, zeroize, all already noticed in the pairing stack; no new crate, Cargo.toml and Cargo.lock untouched. Nonce is a strictly increasing 64-bit counter (never zero, overflow refused), with a separate key per direction derived from fresh ephemerals bound to both identities and both ephemeral keys, so a nonce is never reused under a key. The receiver demands counter == last+1 and advances only after the tag verifies, so replay, reorder and tampering are all rejected (AAD is the nonce). Hello signatures cover both static keys and the ephemeral. Pinned-key compare is constant time. Journal screen (revoked, expired, off-LAN) runs before the hello is parsed and before every message. The relay terminates mutual TLS against pinned keys and binds each role slot to the key that owns it. Private keys are held in memory only: `main.rs` publishes only public keys, offers and results; no print of key material; evidence files contain none.

3. Scope: `python3 scripts/plan.py scope T73` -> `14 files changed, 0 out of scope`.

4. Adversarial probes I wrote (temporary file `tests/zz_probe_review.rs`, removed afterwards; both passed):
 - Forged Mac: relay allow-list holds an attacker key in the Mac role; the attacker answers the phone's hello with a forged `KH1M` frame; the phone pins the real Mac key. `open_relay` returned Err, no session.
 - Wrong relay pin on the phone, and a stranger device with a non-pinned key connecting to the relay: both fail the TLS handshake and `relay.forwarded()` stays empty.
 Tampered ciphertext was not probed end to end (the Crypter is private and I may not edit product code); I verified by reading that `open_with` returns Rejected on any tag failure and the counter does not advance. It is the AES-GCM tag path of the replay test, not a separate test: noted as a coverage gap, not a defect.

5. Defects: none.

## Open at requirement level
- Real cellular, CGNAT and a second network, QUIC hole punching and battery (T36 procedures A-D) are unverified; iroh is not linked because of the Unicode-3.0 and CDLA-Permissive-2.0 licences. The owner must run the T36 procedure on a real iPhone at T24 or G6.
- The relay allow-list drops a revoked key only through `revoke_peer`; the Mac's journal is the authority, so a stolen phone is still rejected by the Mac.
- The relay hello is not bound to a Mac-chosen nonce, so a replayed hello yields only a session the attacker cannot key; harmless but worth noting.
- No limit on handshake rate or connection count at the relay (denial of service); not in the Accept text.

VERDICT: PASS

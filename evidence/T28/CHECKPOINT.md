# Checkpoint T28 — 2026-12-06 04:13 IST — Grok 4.7

## Done
- Revoked device requests fail: `PairingRegistry::revoke` journals `device.revoke`. Later `accept_message` and `verify_approval` return `Revoked`. `pinned_peers` omits the device, and a new mutual TLS handshake fails. `crates/knobler-policy/tests/pairing.rs` (`revoked_device_requests_fail`, `tls_on_the_approved_lan_pins_device_keys`).
- Replayed message fails: a new `op_id` with an already accepted sequence returns `Replayed`, including after the store is reopened. The same `op_id` and the same bytes return `Ok`. (`replayed_message_fails`, `replay_survives_a_new_registry`).
- Pairing code expires: a code TTL above 180 seconds is rejected; `complete` at `code_expires_at` returns `CodeExpired` and the code cannot be reused. (`pairing_code_expires`).
- SEC-06 stolen-phone and approval-spoofing: a device-key signature over the approval bytes, a bit flip, a transplanted signature, and a mutated digest or revision are `BadSignature`. A signature over an old revision is `Stale`. After revoke, the message and the approval are `Revoked`. (`stolen_phone_and_approval_spoofing_drills`).
- SEC-06 off-LAN: pairing and later messages off the approved LAN return `OffLanDenied` until `allow_off_lan`. (`off_lan_requires_an_explicit_owner_decision`).
- SEC-12 unsigned, replayed, or expired approval: `Unsigned`, `Replayed` (including after reopen), and `Expired` at the exclusive boundary. (`unsigned_replayed_and_expired_approvals_are_rejected`).
- SEC-12 approval without biometric: `sign_approval(..., false)` returns `BiometricRequired` and no signature. A real signature presented with `biometric: false` is rejected. (`approval_without_biometric_fails`).
- Mutual confirmation rejects a forged Mac. Re-pair inventory keeps `device:iphone` and drops `device:old-mac`. Existing `tests/acceptance.rs` still passes.
- Notices: `crates/knobler-policy/src/pairing/THIRD_PARTY.md`.

## Next
- Independent review. Do not commit, merge, or push.

## Decisions
- Device key and Secure Enclave approval key are distinct Ed25519 keys (`aws-lc-rs`). Private PKCS#8 stays in memory and is zeroized on drop. The journal stores only the public snapshot.
- Pairing code is 16 CSPRNG bytes, stored only as SHA-256 under `KNOBLER pairing-code v1`, single-use, TTL at most 180 seconds. Three hash mismatches burn the offer. Offers are in memory.
- Messages use a strict sequence starting at 1. `sent_at` older than 120 seconds or more than 30 seconds ahead is rejected. Same `op_id` plus the same canonical hash is idempotent after the signature check.
- Approved LAN is loopback, RFC1918, link-local, and IPv6 ULA. CGNAT `100.64.0.0/10` is not LAN. Off-LAN messages require a journaled `device.off_lan` decision. QUIC and the blind relay are T73.
- TLS is rustls 0.23.48 with `aws_lc_rs`, TLS 1.3 only, self-signed Ed25519 certificates from rcgen, no CA. The verifier pins the 32-byte key. After the handshake both sides exchange `KOK1`, because the client can finish locally before the server accepts the client certificate.
- High-risk approvals are signed under `KNOBLER se-approval v1` over plan digest, revision, expiry, and device id. `biometric: false` produces no signature. Replay identity is `se:<sha256(signature)>` on `PolicyDecision`.
- `lib.rs` and `Cargo.toml` are append-only. No `main.rs`. Crate-root `THIRD_PARTY.md` was not edited.

## Open questions / blockers
- none

## How to verify what is done
- `export CARGO_TARGET_DIR="${TMPDIR}/target"` then `cargo test -p knobler-policy --offline -- --test-threads=8` → acceptance 8 passed, pairing 11 passed, doc-tests 0 passed. The session TMPDIR was `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T28`. Creating `<worktree>/target` is denied by the seatbelt.
review done: PASS

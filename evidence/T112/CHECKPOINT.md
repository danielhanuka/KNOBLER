# Checkpoint T112 — 2026-12-10 — Claude Code, claude-sonnet-5-5
## Done
- Keys moved to ECDSA P-256 / SHA-256: `pairing/{p256,identity,tls,mod,error}.rs`, `remote/{pipe,e2e,error}.rs`.
- Accept (P-256 mTLS, Ed25519 refused, replay/revoke unchanged): `tests/p256.rs`; `cargo test -p knobler-policy` exit 0.
- Accept (`cargo test -p knoblerd`): exit 0, no edits to knoblerd.
- REPORT.md written.
## Next
- Supervisor: sync `main` (widened T112 paths), checks, review.
## Decisions
- Public key stays 32 bytes (the P-256 x-coordinate), both parities verified: knoblerd stores `[u8; 32]` and is outside the write paths.
- Ed25519 is listed among offered TLS schemes only so the old peer's certificate arrives and gets `PairError::UnsupportedKey`.
## Open questions / blockers
- None. The scope block of attempts 2-6 is resolved on `main` (`3f96b1e`).

## How to verify what is done
- `cargo test -p knobler-policy && cargo test -p knoblerd` -> exit 0 (set `CARGO_TARGET_DIR="${TMPDIR}target"` in the sandbox)

## Attempt 31 (2026-12-10)
- Both accept commands rerun, exit 0. No code change. This branch's own ledger is still the old one until the sync.

## Review attempt 1 (2026-12-10, Claude Code, claude-opus-5-5)
- Both Accept commands rerun: exit 0. Scope: 0 out of scope.
- Adversarial probe failed: a malleated ECDSA approval signature (s -> n-s) bypasses the replay check in `registry.rs:464` (keyed on sha256(signature)). Probe in `evidence/T112/review-probe/`.
- REVIEW.md written: VERDICT: FAIL (defect D1).

## Attempt 32 (2026-12-10)
- Fixed review D1: approval replay is now keyed on sha256(signed message) in `registry.rs` (not the malleable signature). Regression test `tests/approval_malleability.rs` (the reviewer's s -> n-s twin) passes.
- `cargo test --offline -p knobler-policy` and `-p knoblerd`: all ok.

## Review attempt 2 (2026-12-10, Claude Code, claude-opus-5-5)
- Fresh build at 2e0f0fa. `cargo test -p knobler-policy` and `-p knoblerd` (and `kn --test phone`): exit 0. Scope: 0 out of scope.
- D1 fix verified (approval replay keyed on the signed message); new probe `review-probe/adversarial_attempt2.rs`: re-signed, tampered, zero and foreign-key approvals refused.
- REVIEW.md written: VERDICT: PASS.

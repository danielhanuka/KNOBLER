# Checkpoint T73 — 2026-12-06 06:45 — grok 4.7
## Done
- Remote link stays in `crates/knobler-policy/src/remote/`. Direct mutual TLS is first. The owner relay is the off-LAN fallback. Inner relay frames are X25519 + AES-256-GCM. iroh is not linked.
- Attempt 2 closed three holes in that link. The relay reads the Ed25519 key from subjectPublicKeyInfo, so a planted copy of a pinned key elsewhere in the certificate is not admitted. Phone roles accept only the phone key and Mac roles only the Mac key. Revocation, expiry and `device.off_lan` are decided from the journal before the phone hello is parsed.
- `src/main.rs` subcommands `link-mac` and `link-phone` are the two-process stand-in. `tests/remote.rs` covers the drills, including expiry and a wrong-role claim. `pipe.rs` tests the planted certificate.
- `CARGO_TARGET_DIR=/tmp/t73-target cargo test -p knobler-policy --offline` exited 0. `tests/remote.rs`: 11 passed. Pipe unit tests: 2 passed. Existing policy suites passed in the same run.
## Next
- Reviewer reruns the policy command above. The supervisor `ci.sh --fast` failure is `knobler-sandbox` `portable_workload_runs_in_the_vm_with_egress_allowlist` (container hostagent never reached `running`). That crate is outside T73 paths. Do not treat it as a remote-link defect.
- The T36 owner procedure (NAT, two devices, cellular, battery) was not run here.
## Decisions
- Do not link `iroh` 1.6.0 or `iroh-relay`. T36 blocks them on transitive Unicode-3.0 and CDLA-Permissive-2.0, which are outside the REL-02 allow-list. The link uses rustls 1.3 and aws-lc-rs, already admitted by pairing, with the same pinned Ed25519 device keys.
- The relay terminates TLS so it can enforce the allow-list, then copies frames. Command plaintext is inside the inner AEAD. The phone hello is not encrypted, so a capture contains the phone public key. That is the positive control that the tap is not empty.
- A rejected approval is checked before `accept_message`, so a spoof does not consume the phone's send sequence. A journal refusal is computed before the hello bytes are parsed; the frame is still read so the phone can receive the refusal.
- Until T03, two local processes stand in for the Mac and the phone. Loopback is LAN, so the relay path plus `device.off_lan` is the off-LAN stand-in. Face ID stays T24.
## Open questions / blockers
- Owner licence decision for iroh is unresolved. QUIC hole punching, real cellular, NAT/CGNAT and battery are unverified.
- `evidence/T73/CHECKS.txt` records `CHECKS: FAIL` from the sandbox VM test named above. Not fixed in this session.
## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t73-target cargo test -p knobler-policy --offline` -> exit 0, `tests/remote.rs` 11 passed, `planted_prefix_is_not_the_device_key` passed

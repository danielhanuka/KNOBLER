# Checkpoint T36 — 2026-12-06 05:20 — Grok 4.7 (reviewer, attempt 4)
## Done
- Accept clause rerun: release spike rebuilt offline from `b61ef68` and run on 127.0.0.1 and on the en0 address. Path selection, relay ciphertext check, unpaired-key checks and timing shape match `ADR.md`.
- LAN: route to the host's own en0 address is `lo0`. Gateway ICMP, 100 packets, 0% loss, min/avg/max 2.685/3.488/6.581 ms (addresses not recorded).
- NAT procedure self-test and adversarial STUN fixtures rerun (`nat_check_selftest.py`, CGNAT-positive fixture).
- Scope: `python3 scripts/plan.py scope T36` -> 15 files changed, 0 out of scope.
## Next
- Review file is `evidence/T36/REVIEW.md`. Supervisor merges or returns the task from the verdict line.
## Decisions
- NAT, cellular, battery and two-device QUIC stay on the T73 owner procedure. This Accept clause does not require them.
- Verdict recorded in `REVIEW.md`.
## Open questions / blockers
- none for this Accept clause. Owner licence decision for `Unicode-3.0` and `CDLA-Permissive-2.0` remains before iroh enters the product (stated in the ADR).
## How to verify what is done
- `CARGO_TARGET_DIR=${TMPDIR}t36-review-target cargo build --release --locked --offline --manifest-path evidence/T36/spike/Cargo.toml` -> `Finished release profile`
- `"${TMPDIR}t36-review-target/release/t36-link-spike" 127.0.0.1` -> exit 0, `plaintext_marker_visible=false`, `selected path = ip` then `relay` then `ip`

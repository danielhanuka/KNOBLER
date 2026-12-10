# Checkpoint T109 — 2026-12-10 — Claude Code, Opus 5.5 (reviewer)
## Done
- Scope check: 0 out of scope. Build and regression suites (knoblerd, kn, knobler-policy) pass.
- All Accept clauses rerun: `cargo test -p kn --test phone` 5/5, 4 runs.
- Adversarial probes (TLS 1.2 refused, cross-project, revoke-all, restart, idle-socket stall) recorded in REVIEW.md.
- REVIEW.md written, VERDICT: PASS.
## Next
- Supervisor: merge per protocol.
## Decisions
- Serial-handshake stall and per-process Mac key recorded as non-blocking defects (outside the Accept clause, already disclosed).
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/t109r cargo test --offline -p kn --test phone` -> 5 passed

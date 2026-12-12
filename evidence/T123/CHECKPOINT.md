# Checkpoint T123 — 2026-12-10 — Claude Code / Opus 5.5 (reviewer)
## Done
- Rebuilt d3e843a; `cargo test -p knoblerd -p kn` all ok (EXIT 0).
- Accept clause (phone PTY channel + grant): `KNOBLER_REQUIRE_PTY=1 cargo test -p kn --test phone_pty -- --nocapture` ok, no skip.
- Adversarial probe (evidence/T123/review_adversarial_probe.rs): P1-P8 all held.
- Scope: 10 files changed, 0 out of scope.
- REVIEW.md written.
## Next
- none (review complete)
## Decisions
- Restart-then-reconnect TLS failure reproduced on a grant-free baseline -> pre-existing, not a T123 defect.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=<outside worktree> KNOBLER_REQUIRE_PTY=1 cargo test -p kn --test phone_pty` -> 1 passed

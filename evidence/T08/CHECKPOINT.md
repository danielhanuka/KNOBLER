# Checkpoint T08 — 2026-12-06 — Claude Code, claude-opus-5-5 (attempt 3)
## Done
- 1,000 seeds pass in CI: tests/sim.rs `thousand_seeds_hold_every_invariant` (8.6 s); planted-bug runs catch 8 engine bugs.
- Failing seed replays identically: tests/sim.rs `failing_seed_replays_identically`, `replay_seed`.
- STOP preserved files / no fresh leases / restart: tests/stop.rs.
- CORE-02 kill -9 trials: tests/kill9.rs (50 trials, all mid-DAG).
- `scripts/ci.sh --fast` PASS; `plan.py scope T08` 0 out of scope; REPORT.md written.
## Next
- None for the implementer; awaiting review.
## Decisions
- serde removed (pinned versions not in the offline registry); text encoding in journal.rs.
- STOP re-sends Cancel to attempts already cancelling (idempotent).
- Cancelled attempts keep their worker slot until `Quiesced`.
## Open questions / blockers
- Process-group kill and STOP reaching phone/VM/broker are outside the paths (Requests in REPORT.md).
## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/target cargo test -p knobler-engine -- --nocapture` -> all tests ok, "sim: 1000 seeds, 0 failing", "kill9: 50 trials ..."
- review complete: PASS

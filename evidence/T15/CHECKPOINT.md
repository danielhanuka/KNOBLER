# Checkpoint T15 — 2026-12-06 06:13 — grok 4.7
## Done
- ORC-03: `crates/knobler-manager/src/orchestrate.rs`, `queue.rs`, `confine.rs`, `tree.rs`. Two specialists run in separate worktree directories under scoped grants. Overlapping write scopes, and two steps on one provider, are serialized. The merge queue replays each diff onto the current integration revision and reruns gates before landing. The log line names the provider on every step event. A specialist `Ok` does not set DONE.
- ORC-04: `crates/knobler-manager/src/handoff.rs`. A step can move from one eligible provider to another. The package holds the approved plan and digest, unified diff, artifacts, public transcript, receipts, open questions, and the effective harness manifest digest. History on that step carries the diff.
- T14 manager behavior is unchanged (`tests/orchestration.rs`, 22 tests).
## Next
- Supervisor review. From the main checkout: `python3 scripts/devloop.py submit T15`.
## Decisions
- The integration branch is a revisioned file snapshot owned by the manager. Git refs stay with T47. This session does not write `.git`.
- The gate runner is the `GateRunner` trait. The daemon passes the real runner. Diff scope is enforced inside the queue as well.
- The harness manifest digest is the 64-hex value pinned on the run. This crate does not depend on `knobler-harness`, and `Cargo.lock` is unchanged.
- No prior `CHECKPOINT.md`, `CHECKS.txt`, or `REVIEW.md` was in the worktree. The merged T14 manager was kept.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T15/target cargo test -p knobler-manager --offline -- --test-threads=8` -> 7 lib + 22 orchestration + 10 parallel tests pass
- `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T15/target cargo clippy -p knobler-manager --all-targets --offline -- -D warnings` -> exit 0
- `python3 scripts/plan.py scope T15` -> `0 files changed, 0 out of scope` on the committed range (this session does not commit). Working tree paths are `crates/knobler-manager/**` and `evidence/T15/**`.

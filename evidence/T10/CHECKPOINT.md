# Checkpoint T10 — 2026-12-06 05:04 — Grok 4.7
## Done
- Attempt 3 fixes the four defects in `evidence/T10/REVIEW.md`. A stored start receipt stays paired with engine completion: open puts a live one back in `Recovery::reconciled`, and a fenced or cleared one pauses as `outcome_unknown` until `Outbox::resolve`. `resolve` journals `Command::Accept`, which records the step done. `begin` rejects a start whose lease is not live, and `apply` retires a still-intent start in the same call that fences it. A `Cancel` whose intent row was lost is rebuilt even when that input also cleared the lease.
- `cargo test -p knobler-engine`: 39 passed (unit 11, kill9 2, outbox 20, sim 4, stop 2). Deciding line: `duplicate effects 0`. `cargo clippy -p knobler-engine --all-targets -- -D warnings`: exit 0.
## Next
- Independent review. Re-run the attempt-3 probes: tick-before-complete, second open before `Complete`, `begin` after `Stop`, quiesce-at-expiry with and without the intent row, and `resolve` then dispatch.
## Decisions
- A non-void receipt is proof the external effect landed. `done void` is the only `Done` start that may be followed by a new attempt.
- `Command::Accept { project, step }` records completion when `Complete` cannot land. It also clears a circuit halt that the lost completion opened, and resets the failure count the way a successful `Complete` does.
- A later `Absent` does not erase a stored receipt. The owner closes that pause with `resolve`, which records the step done.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/knobler-t10-target cargo test -p knobler-engine -- --test-threads=8 --nocapture`
- Expect `outbox: 50 trials, 50 SIGKILLs, before 17, after 17, unknown 16 (8 already had the effect); duplicate effects 0` and `sim: 1000 seeds, 0 failing`.

# Checkpoint T09 — 2026-12-06 — Claude Code, Opus 5.5 (attempt 3)
## Done
- Policy engine (`crates/knobler-policy/src/lib.rs`, from attempt 1, kept): Allow/Ask/Deny; approval is a snapshot of the exact PlanScope (project, plan digest, capabilities, budget, expiry); checked at every Dispatch and Resume boundary; each decision appended to the T07 hash-chained journal as `policy_decision`.
- Accept clause (pre-approval, out-of-scope, stale approval denied on fresh and resumed workers): `crates/knobler-policy/tests/acceptance.rs`, 8 tests pass.
- SEC-04 at library level: tampering with any of 3 policy rows (4 columns each) is detected by `Store::audit_verify`.
## Next
- Supervisor: submit for review.
## Decisions
- Append policy decisions to the existing T07 journal; no new table.
- Approval mismatch is strict equality of the whole scope, so any plan change (digest, grants, budget, expiry, project) invalidates the approval.
- Cargo target dir is outside the worktree (sandbox denies `target/` there): `CARGO_TARGET_DIR=$TMPDIR/knobler-T09-target`.
## Open questions / blockers
- `kn audit verify` CLI entry point is in `crates/kn/`, outside T09 paths (see REPORT Requests).
## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/knobler-T09-target cargo test -p knobler-policy` -> 8 passed
review done: PASS

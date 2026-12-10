# Checkpoint T111 — 2026-12-10 — Claude Code, Sonnet 5.5
## Done
- Test isolation: crates/knoblerd/src/rpc.rs, the daemon's StepExec now uses its own clone (`approve-project`), so plan.approve commits never reach `project` used by the direct TestPlain runs.
- Sandbox run passes.
## Next
- Lead runs the plain-shell side.
## Decisions
- Assertions unchanged; only the daemon's project_root differs.
## Open questions / blockers
- Plain-shell result unverified by me.
## How to verify what is done
- `cargo test --offline --locked -p knoblerd --bin knoblerd plan_approve_preserves_paths` -> 1 passed

# Review checkpoint T111 — 2026-12-10 — Claude Code, Opus 5.5 (reviewer)
## Done
- Sandbox run of the target test: pass.
- Plain-shell path emulated in a scratch copy (TestPlain hook in the non-model `plan.approve` executor): pre-fix c7bd558 fails at `steps_done` 0 != 1, fixed HEAD passes.
- Assertions diff-checked: unchanged (9 added, 1 replaced line, all in test setup).
## Next
- Lead: real plain-shell run `cargo test --offline --locked -p knoblerd --bin knoblerd plan_approve_preserves_paths`.

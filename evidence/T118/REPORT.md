# Report T118
1. Task T118, branch task-T118, tool claude sonnet 5.5
2. Environment: macOS (Darwin), sandboxed session; CARGO_TARGET_DIR redirected to $TMPDIR because the worktree is read-only for cargo.
3. Acceptance
   - Clause 1 (retry with a new port on bind refusal): done in `install_retrying`; all install paths in the file use it (the race was in `free_port` releasing before the daemon bound).
   - Clause 2 (20 consecutive runs beside `cargo test --workspace`): **unverified** here (lead runs it outside the sandbox). Alone: `cargo test -p kn --test service_lan` x10 -> see below, 7 passed each.
   - Note: `-p kn --test` alone needs `knoblerd` built first (`cargo build -p knoblerd`); without it 5 tests fail with NotFound. Pre-existing, workspace builds cover it.
4. Fixtures: none
5. Files: crates/kn/tests/service_lan.rs (retry helper, 5 call sites); evidence/T118/*
6. Requests: none. MEMORY: service_lan tests need the knoblerd binary built; `cargo test -p kn` alone misses it.
7. Risk: retry masks a genuine persistent bind failure only after 8 attempts, then still fails.

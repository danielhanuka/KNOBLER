# Report T09
1. Task T09 (security, phase 1), branch `task-T09`, base revision `3c920aa`, Claude Code with Opus 5.5 (attempt 3; attempt 1 Codex wrote `src/lib.rs`, which this attempt kept unchanged).
2. Environment: Apple arm64, macOS 27.2.1, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1. `CARGO_TARGET_DIR=$TMPDIR/knobler-T09-target` (the sandbox denies `target/` inside the worktree).
3. Acceptance
   - Clause: "pre-approval write, out-of-scope write and stale approval are denied on fresh and resumed workers" (SEC-01).
   - Command: `CARGO_TARGET_DIR=$TMPDIR/knobler-T09-target cargo test -p knobler-policy --test acceptance`
   - Output (verbatim, also in `evidence/T09/test-output.txt`):
     ```
     test approved_in_scope_write_is_allowed_on_fresh_and_resumed_workers ... ok
     test every_decision_is_journaled_and_check_ids_cannot_be_reused ... ok
     test pre_approval_write_is_denied_on_fresh_and_resumed_workers ... ok
     test grants_are_reapplied_when_a_dispatched_worker_resumes ... ok
     test budget_and_taint_are_enforced ... ok
     test out_of_scope_write_is_denied_on_fresh_and_resumed_workers ... ok
     test stale_approval_is_denied_on_fresh_and_resumed_workers ... ok
     test tampering_with_any_policy_row_is_detected ... ok
     test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.63s
     ```
   - What the tests cover, each on both `Boundary::Dispatch` and `Boundary::Resume`:
     - pre-approval: no approval -> `Deny(ApprovalRequired)`;
     - out-of-scope: sibling dir (`src` vs `srcx`), `..` traversal, read-only area, relative path, other project, ungranted tool -> `Deny(Scope)`;
     - stale: at/after expiry -> `Deny(Expired)`; plan changed after approval (digest, wider grants, budget, expiry, project) or request for another project -> `Deny(ApprovalMismatch)`;
     - resume after an allowed dispatch rechecks: revoked, expired and budget-exhausted are each denied;
     - every decision is a `policy_decision` journal row carrying phase, outcome, plan digest and grant-set digests; reusing a check ID with different inputs is an error.
   - Result: pass.
   - SEC-04 (library level): `tampering_with_any_policy_row_is_detected` drops the append-only triggers, rewrites `kind`, `inline_payload`, `at` or `entity_id` in each of 3 policy rows and confirms `Store::audit_verify` fails in all 12 cases. Result: pass. The `kn audit verify` CLI wiring itself is unverified (outside T09 paths).
   - Lint: `cargo clippy -p knobler-policy --all-targets -- -D warnings` -> `Finished`, no warnings. `cargo fmt -p knobler-policy` applied.
   - Scope: `python3 scripts/plan.py scope T09` -> `5 files changed, 0 out of scope`.
4. Fixture hashes: none (tests build their stores in temp dirs).
5. Files
   - `crates/knobler-policy/src/lib.rs` — policy engine (attempt 1), unchanged in this attempt.
   - `crates/knobler-policy/Cargo.toml`, `THIRD_PARTY.md` — dependencies on `knobler-store`, pinned `sha2`; dev `rusqlite`, `tempfile` (attempt 1).
   - `crates/knobler-policy/tests/acceptance.rs` — new acceptance tests.
   - `evidence/T09/CHECKPOINT.md`, `REPORT.md`, `test-output.txt`.
6. Requests
   - `kn audit verify` subcommand belongs in `crates/kn/` (not in T09 paths); it should call `knobler_store::Store::audit_verify`. Needs a task that owns `crates/kn/**`.
   - Daemon wiring (call `authorize` before releasing a worker on dispatch and resume, serialized with budget reservation) belongs to the daemon/engine task.
   - `Operation not permitted` when cargo wrote `target/` in the worktree; worked by setting `CARGO_TARGET_DIR` under `$TMPDIR` (allowed location), not by circumventing the sandbox.
   - MEMORY: in supervised worktrees set `CARGO_TARGET_DIR=$TMPDIR/knobler-<ID>-target`; the sandbox denies `target/` in the worktree.
7. Open risks and next action
   - The engine trusts the caller to supply current daemon plan/approval/budget and confinement-resolved absolute paths (symlinks resolved by the sandbox layer); documented in the module docs.
   - Tainted values only produce `Ask` for shell, network, credential store and `git push` sinks per CONTRACTS; taint propagation itself is upstream.
   - Next: independent review.

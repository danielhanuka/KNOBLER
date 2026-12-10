# Report T15
1. Task, branch `task-T15`, base revision `debf5aaa6452990453b46cc6a3c5161ec894c9ac` (`ledger: T10 verified and merged`), tool grok 4.7. No `CHECKPOINT.md`, `CHECKS.txt`, or `REVIEW.md` from attempt 1 was present. The merged T14 manager was kept.

2. Environment: Mac15,6, arm64, macOS 27.2.1 (26B131), rustc 1.100.1 (20ddd0171 2026-11-25). Target dir `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T15/target`.

3. Acceptance — one block per `Accept:` clause:

   - clause: the log names the provider that executed each step (ORC-03).
   - command: `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T15/target cargo test -p knobler-manager --offline -- --test-threads=8`
   - output (deciding lines, 2026-12-06 06:13, exit 0):
     ```
     test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test orc03_parallel_specialists_log_the_provider_and_use_separate_worktrees ... ok
     test orc03_overlapping_scopes_are_serialized_onto_the_updated_branch ... ok
     test orc03_one_provider_is_serialized_across_disjoint_steps ... ok
     test orc03_queue_catches_results_that_pass_alone_and_break_together ... ok
     test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     ```
     Each log line is `seq=… step=… provider=… event=…`. The parallel test requires `provider=claude` on step A and `provider=codex` on step B, `max_in_flight >= 2`, distinct worktree roots, and that B does not see A's uncommitted file. The overlap test requires `event=serialized` with `overlaps A`, a later wave for B, and B's landed file `saw:from-a` (B started from the integration revision after A landed).
   - result: pass

   - clause: two results that pass alone but break together are caught by the queue (ORC-03).
   - command: same `cargo test -p knobler-manager --offline` as above.
   - output: `test orc03_queue_catches_results_that_pass_alone_and_break_together ... ok` and `test queue::tests::a_diff_outside_the_step_grant_does_not_land ... ok` inside the 7 lib tests.
     Step A (`claude`) writes `work/api=v2` and `work/caller_a=v2`. Step B (`codex`) writes `work/caller_b=v1` against base `work/api=v1`. Both alone checks pass. The queue rebases B `from=1 onto=2`, the gate fails (`phase=queue`, provider `codex`), B is `Rejected`, and `work/caller_b` is absent from the integration branch. A is `Done`. `orc03_worker_ok_does_not_set_done_when_the_gate_fails` keeps a worker `Ok` off the branch when the gate fails.
   - result: pass

   - clause: the handoff package is complete per `docs/CONTRACTS.md` (ORC-04). Step transferred between providers with plan, diff, artifacts, transcript, receipts, open questions.
   - command: same `cargo test -p knobler-manager --offline` as above.
   - output: `test orc04_handoff_package_is_complete_and_history_shows_the_diff ... ok`
     `HandoffPackage::incomplete()` is empty. The test checks the approved plan digest, a unified diff containing `חלקי` and `work/note`, the artifact sha256, a public transcript that keeps the Hebrew line and replaces `api_key=supersecret` with `[סודי]`, a receipt bound to the plan digest and the harness digest, the open question `האם לצרף בדיקה?`, and the 64-hex harness digest. History lists `started` for `claude` and `codex` and attaches that diff to `handoff`. The second provider reads the same diff and the same worktree. A forged plan digest makes `incomplete()` report `plan digest`.
   - result: pass

   Also: `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T15/target cargo clippy -p knobler-manager --all-targets --offline -- -D warnings` exited 0 after the tests above were in the tree. `rustfmt --edition 2024 --check` on `crates/knobler-manager/src/*.rs` and `tests/*.rs` exited 0 before the last same-provider test; that file was formatted with `rustfmt --edition 2024` immediately before its passing run.

4. Fixture hashes: none. No fixture files were used.

5. Files added or changed:
   - `crates/knobler-manager/Cargo.toml` — crate description
   - `crates/knobler-manager/src/lib.rs` — export the new modules and `sha256_hex`
   - `crates/knobler-manager/src/plan.rs` — `grant_covers` and `scopes_overlap`
   - `crates/knobler-manager/src/confine.rs` — per-step worktree, grant and symlink checks
   - `crates/knobler-manager/src/tree.rs` — snapshot, rebase diff, unified diff
   - `crates/knobler-manager/src/queue.rs` — merge queue and diff-scope refusal
   - `crates/knobler-manager/src/handoff.rs` — ORC-04 package and completeness check
   - `crates/knobler-manager/src/orchestrate.rs` — scheduling, policy release, handoff, log
   - `crates/knobler-manager/tests/parallel.rs` — ORC-03 and ORC-04 acceptance tests
   - `evidence/T15/CHECKPOINT.md`, `evidence/T15/REPORT.md`

6. Requests: none. `python3 scripts/plan.py scope T15` prints `0 files changed, 0 out of scope` because it diffs `main...HEAD` and this session does not commit. Every working-tree path is under `crates/knobler-manager/**` or `evidence/T15/**`.

7. Open risks and the next action:
   - The integration branch is a revisioned file snapshot. Git worktree refs remain T47's.
   - Acceptance commands are evaluated by the injected `GateRunner`. The queue always applies diff scope itself. Wiring this runner to `knobler-gates` is the daemon's job.
   - The harness digest is the 64-hex value supplied to the run. T45 is the task that switches provider through the compiled harness.
   - Owner-facing `hebrew()` strings are Hebrew. This crate does not render a client surface, so the Hebrew fixture checklist is unverified here.
   - Next action: supervisor `python3 scripts/devloop.py submit T15` from the main checkout.

# Report T100

1. Task, branch, base revision, tool and model
   - Task: `T100` (role `runtime`, phase 2, attempt 3)
   - Branch: `task-T100`
   - Base revision (HEAD before Attempt 3 edits): `a0dab655a1bd324a858c611830a80a3ea33937f1`
   - Tool and model: Antigravity / Gemini 4 Neon (High) (Attempt 3, fixing Attempt 2 review defects 1–4 from `evidence/T100/REVIEW.md`; building on Attempts 1–2)

2. Environment
   - OS: macOS 27.2.1 (Build 26B131)
   - Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`
   - Sandbox note: Session runs inside the supervisor OS Seatbelt sandbox; nested `sandbox-exec` returns `exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`.

3. Acceptance

   - Clause 1: **an approved sim step leaves a diff in its worktree and lands on the integration branch only after its gates pass**
     - Commands:
       - `cargo test -p knoblerd --offline --test exec -- --nocapture` (full verbatim output in `evidence/T100/exec-test-output.txt`)
       - `cargo test -p knoblerd --offline --bin knoblerd rpc::tests -- --nocapture`
     - Output (deciding lines, verbatim):
       ```text
       1000 01010101-S1 claimed provider=sim worktree=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/.tmpo9AtJP/project/.knobler/worktrees/01010101-S1
       1000 01010101-S1 worker.claim claims_success=true
       1000 01010101-S1 gate.pass alone evidence=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/.tmpo9AtJP/state/evidence/01010101-S1-alone-ad3f5451d9ae.txt
       1000 01010101-S1 stopped after verified
       1000 01010101-S1 gate.pass queue evidence=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/.tmpo9AtJP/state/evidence/01010101-S1-queue-5a236f4b0859.txt
       1000 01010101-S1 landed f4e29d97fbb5bf61f821d15d5680b75e27a08e8a

       test approved_step_leaves_diff_and_lands_only_after_gates ... ok
       test run_sim_steps_fails_closed_without_approved_paths ... ok
       test budget_is_isolated_per_plan_digest ... ok
       test results_that_pass_alone_but_break_together_are_caught_by_the_queue ... ok
       ```
       ```text
       test rpc::tests::approving_a_plan_runs_its_steps_through_the_exec_runtime ... ok
       test rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry ... ok
       test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.28s
       ```
     - Result: **pass** (library + RPC wiring verified with `Plain`/`TestPlain`; Defect 1 per-plan budget isolation and Defect 2 approved-path propagation fixed and verified to land under `work/S1/x/S1.txt` rather than `docs/S1.txt`; host Seatbelt execution path inside `approving_a_plan_runs_its_steps_through_the_exec_runtime` fails closed inside the nested sandbox and is **unverified** on an unsandboxed host here).

   - Clause 2: **a seeded false success is not DONE** (ORC-05)
     - Command: `cargo test -p knoblerd --offline --test exec -- --nocapture`
     - Output (deciding lines, verbatim):
       ```text
       test ten_seeded_false_successes_produce_no_done ... ok
       ```
     - Result: **pass** — 10 seeded false-success claims (empty diff and wrong-file variants) produce 0 `Outcome::Done`, leave `knobler/integration` unchanged, persist `>= 10` gate evidence files, and enforce distinct implementer/auditor provider identities.

   - Clause 3: **a write outside the granted roots is denied and logged** (SEC-01 / SEC-02)
     - Command: `cargo test -p knoblerd --offline --test exec -- --nocapture`
     - Output (deciding lines, verbatim):
       ```text
       UNVERIFIED: host confinement unavailable in this environment: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
       test os_confinement_denies_write_outside_granted_roots_and_logs_it ... ok
       test declared_effect_outside_the_approved_scope_is_denied_before_anything_runs ... ok
       test stdout_redirected_confinement_refusal_is_denied_and_logged ... ok
       test unconfinable_host_fails_closed ... ok
       ```
     - Result:
       - Policy layer (`declared_effect_outside_the_approved_scope_is_denied_before_anything_runs`): **pass** (denied with `Denial::Scope` before any worktree or write, logged as `policy.deny Scope`).
       - Confinement refusal detection including stdout-redirected `2>&1 || true` (`stdout_redirected_confinement_refusal_is_denied_and_logged`, Defect 4): **pass** (returns `Outcome::Failed`, leaves `knobler/integration` unchanged, logs `sandbox.write_denied` with `Permission denied`).
       - Fail-closed check (`unconfinable_host_fails_closed`): **pass**.
       - Real OS Seatbelt kernel enforcement (`os_confinement_denies_write_outside_granted_roots_and_logs_it`): **unverified** (cannot apply nested Seatbelt profile inside the supervisor sandbox: `exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`; test now asserts `matches!(out, Outcome::Failed { .. })` and unchanged `knobler/integration` tip when run on an unsandboxed host). SEC-02's full 10-forbidden-action probe lives in `knobler-sandbox` (T27/T106) and was not rerun here: **unverified**.

   - Clause 4: **STOP then resume completes the step once** (ORC-03 / SEC-01)
     - Commands:
       - `cargo test -p knoblerd --offline --test exec -- --nocapture`
       - `cargo test -p knoblerd --offline --bin knoblerd rpc::tests -- --nocapture`
     - Output (deciding lines, verbatim):
       ```text
       test stop_then_resume_completes_once_across_restart ... ok
       test approval_is_required_current_and_unexpired_on_fresh_and_resumed_workers ... ok
       test used_budget_survives_a_restart ... ok
       test budget_is_isolated_per_plan_digest ... ok
       test a_landed_step_reports_its_own_commit_when_resumed_later ... ok
       test rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry ... ok
       ```
     - Result: **pass** — Restarting `Runtime` after `STOP` resumes from persisted stage and lands once (1 `landed` log line, 2 commits, exact landed commit returned on subsequent resume); per-plan budget survives restart and stays isolated across plans (Defect 1); `plan.approved` persists `approved_at` and `expires_at` and retrying `plan.approve` after expiry fails closed with `policy_denied` instead of refreshing `expires_at` (Defect 3).

   - Regression checks across `knoblerd` and `kn`:
     - `cargo fmt --check -p knoblerd`: exit 0
     - `cargo test -p knoblerd --offline`: exit 0 (`lib`: 2 passed; `main`: 8 passed; `daemon`: 2 passed; `daily`: 3 passed; `exec`: 15 passed; `media`: 4 passed; `notify`: 3 passed; `notify_sim`: 2 passed; `workspace`: 3 passed, 1 ignored)
     - `cargo test -p kn --offline`: exit 0 (`acceptance`: 1 passed; `daily`: 3 passed)
     - `python3 scripts/plan.py scope T100`: `12 files changed, 0 out of scope` (verified after final edits)

4. Fixture hashes
   - None beyond dynamically generated temporary Git repositories in tests.

5. Files added or changed
   - `Cargo.lock` (modified in Attempt 1 by adding `knoblerd` workspace deps; regenerate at merge)
   - `crates/knoblerd/Cargo.toml` (added `knobler-sandbox`, `knobler-policy`, `knobler-gates` dependencies)
   - `crates/knoblerd/src/daily.rs` (Attempt 3: include per-step `"paths"` in `daily::propose`)
   - `crates/knoblerd/src/exec.rs` (real step execution runtime; Attempt 3: per-plan budget files under `state/budgets/<digest_hex>`, `step_landed` helper, stdout+stderr confinement refusal and timeout detection, fail-closed `run_sim_steps` on missing/invalid paths, plan-digest-scoped sim artifact content)
   - `crates/knoblerd/src/lib.rs` (exported `pub mod exec`)
   - `crates/knoblerd/src/main.rs` (opt-in `KNOBLER_STEP_PROJECT_ROOT` wiring to `rpc::StepExec`)
   - `crates/knoblerd/src/rpc.rs` (wired `plan.approve` to `exec::Runtime`; Attempt 3: copy `"paths"` and `"digest"` from `planned` while stripping unapproved client values, persist `approved_at` and `expires_at`, extract per-step paths and enforce persisted expiry in `prepare_steps`/`run_steps`, map `ExecError::Denied` to `policy_denied`, added RPC regression test)
   - `crates/knoblerd/tests/exec.rs` (15 integration tests; Attempt 3: added `Outcome::Failed` + unchanged-tip assertions to host confinement test, plus `budget_is_isolated_per_plan_digest`, `run_sim_steps_fails_closed_without_approved_paths`, and `stdout_redirected_confinement_refusal_is_denied_and_logged`)
   - `evidence/T100/CHECKPOINT.md` (updated for Attempt 3)
   - `evidence/T100/REPORT.md` (this report)
   - `evidence/T100/exec-test-output.txt` (verbatim 15-test output)
   - `evidence/T100/CHECKS.txt` (supervisor output from Attempt 2)
   - `evidence/T100/REVIEW.md` (Attempt 2 review)

6. Requests
   - Regenerate `Cargo.lock` at merge (Attempt 1 added 3 workspace dependencies to `crates/knoblerd/Cargo.toml`; `.git` writes are denied inside the sandbox as expected).
   - Lead verification outside the nested Seatbelt sandbox (since `sandbox-exec: sandbox_apply: Operation not permitted` blocks nested confinement here):
     - `cargo test -p knoblerd --offline --test exec os_confinement_denies_write_outside_granted_roots_and_logs_it -- --exact --nocapture` (verify no `UNVERIFIED` line, `Outcome::Failed`, unchanged integration tip, and `sandbox.write_denied` logged)
     - `cargo test -p knoblerd --offline --bin knoblerd rpc::tests::approving_a_plan_runs_its_steps_through_the_exec_runtime -- --exact --nocapture` (verify `Some(Value::Object(res))` branch runs and lands `work/S1/x/S1.txt` without `docs/S1.txt`)

7. Open risks and the next action
   - `Plain`/`TestPlain` test doubles run unconfined inside temporary fixtures for policy/gate/queue/resume/RPC logic; real OS confinement is verified only when the two host Seatbelt tests above run outside the nested sandbox.
   - `NoPerf` supplies fixed `[1, 1, 1]` samples to `knobler-gates`; actual performance measurement is CI/T24's gate.
   - `KNOBLER_STEP_PROJECT_ROOT` remains an opt-in single-project env gate because `crates/kn/tests/daily.rs:256-260` (outside T100 write paths) asserts the repo is untouched on default `knoblerd` dispatch; per-project registered root dispatch, real provider adapters (T101), and live `run.stop`/`run.resume` signaling over RPC remain follow-up work.
   - Network egress grants are currently empty (least privilege) in `profile_for` until `Capability::Network` egress mapping and taint/credential/host guards land (T107).
   - Next action: submit Attempt 3 for deterministic checks, independent review, and lead host-Seatbelt verification.

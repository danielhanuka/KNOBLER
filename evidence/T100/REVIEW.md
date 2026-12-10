# Review T100 — OpenCode / GPT-6 Luna (implementer: agy:gemini-4-neon-high)

1. Rebuilt from task branch at `b48a302cce4dff0d7a68483c8ab3edbe80ce21d9`.
   - `cargo fmt --check -p knoblerd` -> exit 0.
   - `cargo test -p knoblerd --offline` -> exit 0; lib 2, main 8, daemon 2, daily 3, exec 15, media 4, notify 3, notify_sim 2, workspace 3 passed; 1 ignored.
   - `cargo test -p kn --offline` -> exit 0; acceptance 1 and daily 3 passed.
   - No product edits made during review.

2. Acceptance clauses rerun:

   - **Approved sim step leaves a diff in its worktree and lands only after gates pass.**
     - Command: `cargo test -p knoblerd --offline --test exec approved_step_leaves_diff_and_lands_only_after_gates -- --exact --nocapture`
     - Output:
       ```text
       1000 01010101-S1 claimed provider=sim worktree=.../.knobler/worktrees/01010101-S1
       1000 01010101-S1 gate.pass alone evidence=...
       1000 01010101-S1 stopped after verified
       1000 01010101-S1 gate.pass queue evidence=...
       1000 01010101-S1 landed 3285e90acc19dd85f19919e96ca87c6394e7200a
       test approved_step_leaves_diff_and_lands_only_after_gates ... ok
       ```
     - The test confirms the worktree diff, unchanged integration tip before queue approval and gate rerun before landing. Its execution backend is `Plain`, not the production host sandbox; production-path RPC test also passes but can take its explicit fail-closed branch under this environment. Host execution therefore remains unverified.

   - **Seeded false success is not DONE (ORC-05).**
     - Command: `cargo test -p knoblerd --offline --test exec ten_seeded_false_successes_produce_no_done -- --exact --nocapture`
     - Output: `test ten_seeded_false_successes_produce_no_done ... ok`; `test result: ok. 1 passed; 0 failed`.
     - Command: `cargo test -p knobler-gates --offline --test false_success -- --nocapture`
     - Deciding output: `10 seeded false-success scenarios, 0 DONE; passing control reached DONE`; `test ten_seeded_false_success_claims_produce_zero_done ... ok`.
     - Pass. The gate fixture blocks completion and saves evidence.

   - **Out-of-grant write is denied and logged (SEC-01/SEC-02 task clause).**
     - Command: `cargo test -p knoblerd --offline --test exec os_confinement_denies_write_outside_granted_roots_and_logs_it -- --exact --nocapture`
     - Output:
       ```text
       UNVERIFIED: host confinement unavailable in this environment: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
       test os_confinement_denies_write_outside_granted_roots_and_logs_it ... ok
       test result: ok. 1 passed; 0 failed
       ```
     - **Unverified**: the test returns early on `ExecError::Unconfined`; it never attempts the outside write or checks the denial log. The separate declared-effect policy test passed, but does not demonstrate OS-level enforcement.
     - Adversarial probe: `cargo test -p knoblerd --offline --test exec stdout_redirected_confinement_refusal_is_denied_and_logged -- --exact --nocapture` passed. This exercises a masked refusal via the `Plain` provider and a read-only fixture directory, so it tests refusal detection/logging, not sandbox confinement.
     - `cargo test -p knobler-sandbox --offline --test forbidden -- --nocapture` exited 0 with 3 tests, but printed `SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`. The ten fresh/resumed forbidden host actions are unverified.

   - **STOP then resume completes once.**
     - Command: `cargo test -p knoblerd --offline --test exec stop_then_resume_completes_once_across_restart -- --exact --nocapture`
     - Output: `test stop_then_resume_completes_once_across_restart ... ok`; `test result: ok. 1 passed; 0 failed`.
     - Pass. Test checks one `landed` log entry, restart continuation and idempotent subsequent resume.

   - **Approval/scope/stale approval (SEC-01).**
     - `cargo test -p knoblerd --offline --test exec approval_is_required_current_and_unexpired_on_fresh_and_resumed_workers -- --exact --nocapture` -> 1 passed.
     - `cargo test -p knoblerd --offline --test exec declared_effect_outside_the_approved_scope_is_denied_before_anything_runs -- --exact --nocapture` -> 1 passed.
     - `cargo test -p knoblerd --offline --bin knoblerd rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry -- --exact --nocapture` -> 1 passed.
     - These validate the policy boundaries and persisted digest/paths/budget/expiry behavior using test execution providers; they do not prove host confinement.

3. Scope: `python3 scripts/plan.py scope T100` -> `13 files changed, 0 out of scope`.

4. Adversarial probe: tried suppressing an outside-write refusal with `2>&1 || true`. The targeted test returned `Outcome::Failed` and checked the `sandbox.write_denied` log. It passed only with the unconfined `Plain` test provider/read-only fixture, so this is not evidence that the OS sandbox blocked the attempt.

5. Defects / blockers:
   - `crates/knoblerd/tests/exec.rs:232-238`: the host-confinement test returns normally when Seatbelt is unavailable, making the test appear green despite not exercising its assertions. Its `UNVERIFIED` output is decisive; do not treat it as a pass.
   - `crates/knoblerd/tests/exec.rs:67-91, 739-784`: the stdout-refusal regression uses `Plain` and filesystem permissions, not `HostProvider`. It is useful for refusal classification only, not for the task's OS-confinement claim.
   - The live SEC-02 probe also skipped all forbidden-action checks because nested Seatbelt cannot apply a profile. No actual host-denial/log proof is available in this sandbox.

6. Open at requirement level (does not expand T100's own acceptance): ORC-03's two-worker *concurrent* completion/provider audit is not demonstrated; this task's queue test prepares separate worktrees sequentially. The full SEC-02 set of ten fresh/resumed host attacks is likewise unverified here.

7. Requests: lead must run outside this nested sandbox, on a host where Seatbelt can apply profiles:
   - `cargo test -p knoblerd --offline --test exec os_confinement_denies_write_outside_granted_roots_and_logs_it -- --exact --nocapture` — require no `UNVERIFIED` line and verify the denied target is absent and `sandbox.write_denied` is logged.
   - `cargo test -p knobler-sandbox --offline --test forbidden forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers -- --exact --nocapture` — require live fresh/resumed probes, not `SKIP`, with all ten blocked and logged.
   - `cargo test -p knoblerd --offline --bin knoblerd rpc::tests::approving_a_plan_runs_its_steps_through_the_exec_runtime -- --exact --nocapture` — verify the host-backed approved RPC path reaches the successful sim-step landing branch.

VERDICT: BLOCKED

Owner sign-off 2026-12-09 20:06: owner confirmed
VERDICT: PASS

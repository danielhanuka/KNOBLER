# Review T111
Reviewer: Claude Code, Opus 5.5 (implementer: claude:sonnet). Branch task-T111 at 2e2f9ec, base c7bd558. I reviewed the diff and reran the test myself; I did not rely on REPORT.md.

## Environment
This session runs in a nested sandbox. `sandbox-exec -p '(version 1)(allow default)' true` prints `sandbox-exec: sandbox_apply: Operation not permitted`. So `plan.approve` cannot apply Seatbelt here, which makes this the "supervisor sandbox" side of the Accept clause. `CARGO_TARGET_DIR=$TMPDIR/t111-review-target`.

## Diff
`git diff c7bd558 --numstat -- crates/` gives `9 1 crates/knoblerd/src/rpc.rs`. The only change is to the test setup: `project` is cloned to `approve-project`, and the daemon's `StepExec.project_root` now points at that clone. The direct `TestPlain` runs still use `project` through `sim_exec`. No assertion was removed or weakened:
- The paths assertions are kept: `top_paths == ["work/S1/x"]`, `prep1.steps`, `work/S1/x/S1.txt` present and `docs/S1.txt` absent on `knobler/integration`.
- The budget isolation assertions are kept: plan-1 and plan-2 each give `steps_done == 1` on the same `exec-sim` state.
- The expiry assertions are kept: `expires_at == 4_600` both stored and in the scope, and `execute_prepared` at t=10_000 returns `Err(PolicyDenied)` unconditionally.
- The `if first_exp ... is_none()` guard around the retry was already in c7bd558. It was not introduced here.

`python3 scripts/plan.py scope T111` gives `4 files changed, 0 out of scope`. `cargo fmt -p knoblerd --check` gives `fmt-ok`. CHECKS.txt has `ci.sh --fast` exit 0 and `CHECKS: PASS`.

## Accept clause 1: the test passes under the supervisor sandbox
`cargo test --offline --locked -p knoblerd --bin knoblerd plan_approve_preserves_paths`
```
test rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 21 filtered out; finished in 0.98s
```
Result: pass.

## Accept clause 2: the test passes in a plain shell (emulated here; the real run is the lead's)
I could not run a real plain shell here. I emulated its behaviour in scratch copies under `$TMPDIR/t111-sim/{prefix,fixed}` (made with `git archive`; the worktree was not modified). Each copy got two edits:
- `PLAIN_SANDBOX.set(true);` at the start of the test.
- A `#[cfg(test)] if tests::plain_sandbox()` hook before `Runtime::open` in the non-model `plan.approve` executor (rpc.rs ~2372). The hook runs `execute_prepared` with `TestPlain`, so `plan.approve` really runs and commits S1, as it does when Seatbelt applies.

This is also my adversarial case. Before adding the executor hook, the flag alone did not reproduce the bug, because the existing hook covers only `run_model_steps`. With both edits:
```
== prefix (c7bd558)
test rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry ... FAILED
panicked at crates/knoblerd/src/rpc.rs:4000:9:
assertion `left == right` failed
  left: 0
 right: 1
== fixed (HEAD)
test rpc::tests::plan_approve_preserves_paths_isolates_plan_budgets_and_enforces_expiry_on_retry ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 21 filtered out; finished in 1.89s
```
The pre-fix failure is the one the brief describes: `steps_done` is 0 at the first `TestPlain` assertion (original rpc.rs:3965, shifted by the 9 emulation lines). The fixed version passes on the same path.

Real plain-shell run: **unverified by me**. The Accept clause assigns it to the lead:
`cargo test --offline --locked -p knoblerd --bin knoblerd plan_approve_preserves_paths` (run from a non-sandboxed shell in the merged checkout).

## Defects
None blocking.
- Note: in a plain shell, `plan-exp` lands during its first approve, so the `plan.approve` retry → `policy_denied` branch is skipped. It runs only under the sandbox. This was already true before this change. Expiry is still asserted unconditionally through `execute_prepared` → `PolicyDenied` and through the stored `expires_at`.

## Open at requirement level
CORE-07 (network disabled, outbound list empty) is not exercised by this task's Accept clause.

VERDICT: PASS

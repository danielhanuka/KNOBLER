# Checkpoint T100 — 2026-12-09 — OpenCode / GPT-6 Luna (reviewer)
## Done
- Primary acceptance (approved sim step diff, gates, integration landing): `cargo test -p knoblerd --offline --test exec -- --nocapture` passed 15/15. `approved_step_leaves_diff_and_lands_only_after_gates` logged `provider=sim`, `gate.pass alone`, `gate.pass queue`, and `landed`; its test double is `Plain`, so the production host sandbox path remains unverified because nested Seatbelt returned exit 71.
- ORC-03 merge-queue interaction: the same run passed `results_that_pass_alone_but_break_together_are_caught_by_the_queue`; separate worktrees were prepared before landing and the queue rejected the combined failing result. This test is sequentially driven, not concurrent execution.
- ORC-05 false-success clause: `cargo test -p knoblerd --offline --test exec ten_seeded_false_successes_produce_no_done -- --exact --nocapture` passed; `cargo test -p knobler-gates --offline --test false_success -- --nocapture` passed, output `10 seeded false-success scenarios, 0 DONE; passing control reached DONE`. The test includes a failing fixture/evidence and independent auditor failures.
- SEC-01 approval clause: fresh/resumed approval test, declared out-of-scope test and RPC persisted-digest/paths/budget/expiry retry test all passed. These policy/RPC tests use test doubles for execution; host confinement remains unverified.
- SEC-02 probe attempt: `cargo test -p knobler-sandbox --offline --test forbidden -- --nocapture` exited 0 (3 tests), but its live suite explicitly printed `SKIP live suite` because `sandbox_apply: Operation not permitted`. Therefore the 10 forbidden actions on fresh/resumed host workers are unverified, not passed.
- Primary write-denial clause: `os_confinement_denies_write_outside_granted_roots_and_logs_it` printed `UNVERIFIED` and returned early for the same Seatbelt refusal; cannot claim its denial/log assertions were reached. The declared-effect policy test passed separately. The adversarial stdout-redirection test passed, but uses the `Plain` test provider and a read-only fixture directory, so it only exercises refusal classification, not the host sandbox.
- Primary STOP/resume clause: `stop_then_resume_completes_once_across_restart` passed; fresh/resumed approval checks also passed. Test confirms one landed log entry and stable subsequent resume.
## Next
- None. Review is written at `evidence/T100/REVIEW.md`; lead must run the host Seatbelt checks listed under Requests there.
## Decisions
- Treat the host confinement return as unverified, not a pass: its test exits early on `ExecError::Unconfined`.
## Open questions / blockers
- Can OS Seatbelt verification run in this nested supervisor sandbox? Current exact output says no; ask lead to run the real-host test commands if unavailable.
- ORC-03's actual concurrent workers/provider logging is only partially exercised by this task's serialized test.
## How to verify what is done
- `cargo fmt --check -p knoblerd && cargo test -p knoblerd --offline --test exec -- --nocapture` -> fmt succeeds; 15 tests pass, with host Seatbelt explicitly unverified.
- `cargo test -p knoblerd --offline && cargo test -p kn --offline` -> both exit 0.
- `python3 scripts/plan.py scope T100` -> 13 files changed, 0 out of scope.

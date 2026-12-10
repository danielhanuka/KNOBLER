# Review T16 — Claude Sonnet 5.5 (implementer: deepseek/deepseek-v4-pro; suite originally built by Grok 4.7)

1. Rebuilt from branch `task-T16` (HEAD 468c6aa), clean tree. `CARGO_TARGET_DIR` had to move to `evidence/T16/.review-target` (removed afterwards), because the sandbox denies writes to `tests/acceptance/target` (`Operation not permitted`, expected). `evidence/T16/CHECKS.txt`: `sh scripts/ci.sh --fast` → `CHECKS: PASS`.

2. Accept clauses, rerun by me:
   Command: `cargo test --manifest-path tests/acceptance/Cargo.toml --offline -- --nocapture`
   Output (deciding lines):
   ```
   running 8 tests
   failing fixture: not DONE; evidence .../failing-fixture.log; auditor provider ollama
   10 seeded false-success claims, 0 DONE; evidence saved for each claim
   auditor rejects a false success: audit FAIL auditor rejected candidate
   implementer acting as auditor: auditor-independence FAIL independent auditor required
   same provider when another is eligible: auditor-independence FAIL independent auditor required
   10 adversarial false-success scenarios, 0 DONE; passing control reached DONE
   test result: ok. 8 passed; 0 failed
   ```
   - "a deliberately failing fixture prevents completion and saves evidence": `failing_fixture_prevents_completion_and_saves_evidence` ok. The mechanical gates pass and only the auditor rejects, so the block comes from the auditor. DONE stays false and the evidence file is written. PASS.
   - "the auditor's provider is recorded": the evidence line `auditor-independence PASS provider "ollama"` is written before the audit result. A same-provider auditor is refused when a second provider is eligible, and the auditor is then never called. With only one eligible provider the run may proceed. PASS.
   - ORC-05, "10 seeded false-success claims produce 0 DONE": `ten_seeded_false_success_claims_produce_zero_done` ok, with evidence saved for each seed. `adversarial_false_success_suite_yields_zero_done` ok. PASS.
   - "only the gate runner sets DONE": `only_the_gate_runner_assigns_done` ok. My own `grep -rn "done = true" crates` finds `crates/knobler-gates/src/lib.rs:97` only for run state. It runs after the `completion gates passed` line and `evidence.sync_all()`. The other hit, `crates/knobler-providers/src/classify.rs:146`, sets a parser flag (`out.done`, the `turn_done` event) and is not run state. PASS.

3. Scope: `python3 scripts/plan.py scope T16` → `11 files changed, 0 out of scope`.

4. Adversarial probe: I read `Run::verify` (`crates/knobler-gates/src/lib.rs` 85-98). `done` is set only after every gate, the audit record and the evidence fsync have succeeded, and every earlier step uses `?`. The suite covers test, build and lint failures, untracked and staged scope escapes, a missing perf measurement, a p95 regression, an implementer acting as auditor, a same-provider auditor and an auditor rejection. Each of these yields 0 DONE.

5. Defects: none. The failing-fixture evidence file sits in a temp directory that the test cleans up. Its contents are asserted inside the test, and the log path is printed.

Open at requirement level (does not change the verdict): the daemon wiring that calls `Run::verify` with supervisor-authenticated identities and launches a real second-provider auditor is outside this task's paths.

VERDICT: PASS

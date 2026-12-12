# Review T126 — Claude Sonnet 5.5 (implementer: codex:default)

1. Rebuilt from task-T126 at 34bc4f5: `cargo build -p knoblerd` ok (cargo works in my sandbox; the implementer's cargo denial did not reproduce).

2. Accept clauses
   - Clause 3, `cargo test -p knoblerd`: PASS. All suites ok, e.g. `39 passed; 0 failed; 1 ignored`, the integration suites all ok, 0 failures.
   - Clause 2, a daemon test covers two concurrent approvals of one revision:
     `cargo test -p knoblerd concurrent_local_and_phone` ->
     `test rpc::tests::concurrent_local_and_phone_approvals_record_one_dispatch ... ok` (1 passed). PASS.
   - Clause 1, `KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios --filter RealDaemon` x5, with the installed daemon and ollama running: NOT CHECKABLE here.
     Output: `error: You don’t have permission to save the file “repositories” in the folder “.build”.` and `sandbox-exec: sandbox_apply: Operation not permitted`.
     The implementer also has zero runs (REPORT says unverified), and their Swift patch (seed commit, `refusals == ["stale_revision"]`, resume after STOP) sits outside T126 paths and is unapplied.

3. Scope: `python3 scripts/plan.py scope T126` -> `4 files changed, 0 out of scope`.

4. Adversarial probe: read the code path behind the diagnosis. `exec.rs:515` runs `git rev-parse HEAD` and maps failure to `ExecError::Io`. This plausibly gives `outcome_unknown` for a repo with no commit, after `plan.approved` was journaled. The diagnosis is from source only, never reproduced live. The existing test at rpc.rs:5888 shows that fail-closed `outcome_unknown` after a journaled approval is currently deliberate.

5. Defects and concerns
   - The task says `outcome_unknown` is never returned for an approval the daemon did or did not record. The daemon is unchanged and still returns it when step preparation fails after the approval is journaled (REPORT "Open risks" admits this). The new test covers only the stale_revision race, not that invariant. If the lead considers the invariant in scope, this needs a follow-up.
   - The root cause is unconfirmed. The test-fixture hypothesis (no seed commit, no resume after STOP) may be right, but the claim that it explains the pre-T119 failures on rc4/rc5 rests on reading code.

Open at requirement level: physical device (IOS-01), spoofing and revocation drills (SEC-06).

Command the lead must run outside the sandbox: apply the REPORT.md Swift patch to `apps/ios/Tests/KnoblerIOSTests/RealDaemonTests.swift`, then run `cargo build -p knoblerd` and `KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios --filter RealDaemon` five times in a row, with the installed LaunchAgent and `ollama serve` running.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 18:28: owner confirmed
VERDICT: PASS

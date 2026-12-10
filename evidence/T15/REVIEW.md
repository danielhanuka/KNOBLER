# Review T15 — claude-api-sonnet (implementer: grok 4.7)
1. Rebuilt from task-T15 at 2e89290 (working tree): `CARGO_TARGET_DIR=.../.knobler-dev/tmp/T15/target cargo test -p knobler-manager --offline` -> 7 + 22 + 10 tests, 0 failed. `cargo clippy -p knobler-manager --all-targets --offline -- -D warnings` -> clean. CHECKS.txt: `ci: PASS in 219s (--fast)`.
2. Accept clauses (I read the tests relied on in tests/parallel.rs and src/queue.rs, handoff.rs, orchestrate.rs):
   - Log names provider per step: every log line is `seq= wave= step= provider= event=`; the provider comes from the assignment and the specialist that actually ran (`out.provider`, updated on handoff). Parallel test asserts distinct providers, max_in_flight>=2, distinct worktrees. pass
   - Pass alone, break together: `orc03_queue_catches_results_that_pass_alone_and_break_together` ok. The gate runner records its inputs, and the test asserts B passes at phase Alone and fails at phase Queue on the rebased tree (api=v2); B is Rejected and its file is absent from the integration branch. DONE is set only after the queue gate. pass
   - Handoff package complete per CONTRACTS.md line 42 (plan+digest, diff, artifacts, public transcript, receipts, open questions, harness digest): `orc04_handoff_package_is_complete_and_history_shows_the_diff` ok; `incomplete()` computes consistency (digest recomputed, artifacts vs diff paths, receipt bound to diff sha256, secrets redacted). pass
3. Scope: `python3 scripts/plan.py scope T15` -> `12 files changed, 0 out of scope`.
4. Adversarial probes (own test file tests/zz_probe.rs, removed afterwards):
   - Three steps, three providers (codex/claude/gemini), disjoint scopes, ids in an order opposite to the implementer's fixture (consumer M and Q, API changer Z). Gate: every app/* value must equal lib/ver. All three pass alone (recorded). Queue drains M (landed, rev 2), Q (landed, rev 3), Z rebased `from=1 onto=3`, `gate-fail phase=queue mismatch ver=2`, Z Rejected, integration lib/ver stays "1". The unrelated step Q landed, so the queue rejects only the offending result. pass
   - Grep of non-test code for hardcoded step or provider names: none. Verdicts come from the injected GateRunner, diff scope and conflict checks, not from constants.
5. Defects: none found.

Open at requirement level:
- The integration branch is an in-memory/file snapshot, not real git worktrees or branches (the implementer states this belongs to T47). GateRunner is injected and not yet wired to knobler-gates.
- Hebrew fixture checklist not run (no client surface in this crate).

VERDICT: PASS

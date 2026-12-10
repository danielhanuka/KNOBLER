# Review T08 (reviewer: claude sonnet-5-5, different model from implementer claude:opus)

## Reruns (CARGO_TARGET_DIR=$TMPDIR/target)
- `cargo test -p knobler-engine`: unit 10 passed; kill9 2 passed (`fifty_seeded_kill9_trials` ok, 14.4s); sim 4 passed (`thousand_seeds_hold_every_invariant`, `failing_seed_replays_identically`, `every_seed_replays_identically`, `replay_seed`); stop 2 passed. 0 failures. CHECKS.txt (ci.sh --fast) shows cargo test ok.
- Clause 1 (1,000 seeds): default seed count is 1,000, and the test asserts `n >= 1_000` unless the env var is set on purpose. Passed.
- Clause 2 (failing seed replays identically): `KNOBLER_SIM_SEED=3 KNOBLER_SIM_STRICT=1 ... replay_seed` run twice, filtered output compared with `cmp`: IDENT. Digest `3c0e48432039a226`, violation "64: 2 attempts outstanding, bound 1", the same as in REPORT.
- Clause 3 (STOP): `stop` tests pass (preserved files, no Start while stopped, restart keeps STOP, one completion per step, project STOP isolated).
- CORE-02 kill -9: 50 trials pass (own run). CORE-09: runaway-loop and approval-timeout tests pass.

## Adversarial attempt
I tried a circuit-breaker mutant (`failure_limit + 1000`) by `sed -i` on `lib.rs`. The sed command failed (BSD syntax) and the sandbox denies writes to `crates/`, so no mutation was applied. `git status` is clean. **Unverified by me**: the circuit breaker's mutation sensitivity. The implementer admits the same gap. It is covered only by the unit test `time_budget_and_circuit_breaker`, which passes.
I read the breaker code (`count_failure`, lib.rs:509): it halts at `failures >= failure_limit`, which is correct.

## Defects / notes (non-blocking)
- SEC-11 and CORE-04 process-group kill and phone/client reachability lie outside this task's paths. The engine side (durable STOP, `outstanding()`, Cancel effects, Recover) is verified. Integration is correctly listed under Requests in REPORT.
- No engine query for the next approval deadline; the daemon must send Ticks (documented risk).
- The mutation checks are manual and not in CI (documented).

All Accept clauses reproduced; no defect that blocks.

VERDICT: PASS

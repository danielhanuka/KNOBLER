# Review T31

## Commands rerun
- `CARGO_TARGET_DIR=/tmp/t31rev cargo test -p knobler-gates --offline -- --nocapture`
  - Observed: `test ten_seeded_false_success_claims_produce_zero_done ... ok`; output lists 10 scenarios (test/build/lint fail, untracked and staged scope escape, missing perf data, p95 regression, implementer as auditor, same provider, auditor rejects) and `10 seeded false-success scenarios, 0 DONE; passing control reached DONE`.
  - Doc-test `compile_fail` confirms `Run { done: true }` is rejected (E0451, private field).
- Read `src/lib.rs`, `scope.rs`, `perf.rs`: `done` is a private field, set only at the end of `Run::verify`, after test, build, lint, diff-scope, perf-smoke, auditor independence and audit all recorded PASS. Evidence uses `create_new` and is synced before DONE. Each failing gate returns early, so DONE is not set.
- Code search (`rg 'done\s*=\s*true|DONE|Done' crates`): the only writer in gates is `lib.rs:97`. The `knobler-proto` hits are the wire enum (read and render only).
- Scope check covers committed, staged, unstaged and untracked paths separately, and uses full-OID base and relative-path validation.

## Defects / notes (non-blocking)
- "Test proves no other writer" rests on the compile_fail doctest. There is no test that scans the source tree for other DONE writers, so the search part is a one-off manual run. Minor.
- `ls-files --exclude-standard` ignores gitignored files, so writes into ignored paths are not scope-checked. Low risk.
- Daemon wiring, live Mac/iPhone warm and cold PERF-01 measurements and CI invocation are unverified and not done (REPORT marks this BLOCKED). The task's `Accept:` does not require them. They belong to later integration (G8).

Accept clauses 1 and 2 are met. The perf-smoke gate exists and rejects missing data and a p95 regression.

VERDICT: PASS

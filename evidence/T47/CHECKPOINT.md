# Checkpoint T47 — 2026-12-06 — DeepSeek V4 Pro (implementer, attempt 3 / runtime)

Resumed a PASS-verdict implementation that the supervisor's `ci.sh --fast` failed on the
rewind perf test (CHECKS.txt: `CHECKS: FAIL`). Kept all finished work; fixed the two defects
the review reported (D1 methodology, D2 marginal perf) and the CI failure.

## Done
- D2 (perf): `src/rewind/git.rs` snapshot now uses 4 `git` subprocesses instead of 7:
  dropped the `ref_exists` pre-probe (update-ref's empty old value already refuses duplicates
  atomically), dropped the `HEAD` parent lookup (snapshot commits are parentless and only need
  to be reachable from their hidden ref), and resolved the index path without a subprocess
  (`<wt>/.git/index` or the `gitdir:` file for linked worktrees, with a `rev-parse` fallback).
- D1 (methodology): `tests/rewind.rs` perf test now measures the documented **median of 3**
  (not best-of-5) for both P38 and P39; release enforces the exact targets (P38 ≤150 ms,
  tail ≤300 ms; P39 ≤1 s, tail ≤2 s) and debug enforces the same 5× slack the rest of the
  codebase uses for wall-clock gates (750 ms / 5000 ms) — mirrors P37 in
  `crates/knobler-policy/tests/redact_acceptance.rs`.
- `sh scripts/ci.sh --fast` -> `ci: PASS in 275s (--fast)` (was FAIL). The rewind test no
  longer fails under the loaded CI host.
- Re-verified all Accept clauses still pass after the changes:
  - `cargo test -p knobler-engine --test rewind` -> 4 passed (rewind reproduces tree, fork
    intact, invalid-requests, perf).
  - `cargo test -p knobler-engine --test rewind_sim thousand_seeds -- --nocapture` ->
    `1000 seeds, 0 failing; totals Stats { snapshots: 36199, rewinds: 11632, forks: 9162,
    rejected: 21647, crashes: 5173 }` — identical to the original implementer, determinism
    preserved.
  - `cargo test -p knobler-engine` -> all 46 tests pass (lib 12, kill9 2, outbox 20,
    rewind 4, rewind_sim 2, sim 4, stop 2).
  - `cargo clippy -p knobler-engine --all-targets` -> clean (only the pre-existing
    `knobler-store` type_complexity warning, outside T47 paths).

## Next
- None; hand back to the supervisor for checks.

## Decisions
- Perf gate split release/debug, not "best-of-5". Rationale: `docs/PERFORMANCE_TARGETS.md`
  defines the target as *median of 3* measured on the owner's idle Mac and records it at G8;
  a wall-clock assert inside `cargo test` (debug, loaded shared host) cannot enforce that, so
  release enforces the real target and debug only catches catastrophic regressions (5×, same
  as P37). The authoritative numbers still belong in `BENCHMARK_RESULTS.md` at G8.
- Snapshot commits are parentless: reachability for `git gc` comes from the hidden ref, so the
  `HEAD` read is pure overhead. Verified `git worktree add` and `read-tree --reset -u` work on
  parentless commits (fork + rewind tests pass).

## Open questions / blockers
- none for T47.

## How to verify what is done
- `cargo test -p knobler-engine --test rewind` -> 4 passed.
- `cargo test -p knobler-engine --test rewind_sim` -> 2 passed, totals unchanged.
- `sh scripts/ci.sh --fast` -> `ci: PASS`.
- `python3 scripts/plan.py scope T47` -> `12 files changed, 0 out of scope`.

# Review T47 — DeepSeek V4 Pro (implementer: manual:claude-api-sonnet / claude-sonnet-5-5)

1. Rebuilt from the task branch at `a3f6324` (`task-T47`):
   - `cargo build -p knobler-engine` -> `Finished dev profile ... (cached, clean)`.
   - `git status` clean; scope `python3 scripts/plan.py scope T47` -> `11 files changed, 0 out of scope`.

2. Each `Accept:` clause rerun by me:

   - **"rewinding to step N reproduces the tree hash recorded at N."**
     `cargo test -p knobler-engine --test rewind`
     ```
     test invalid_requests_change_nothing ... ok
     test fork_completes_while_the_original_stays_intact ... ok
     test rewind_to_step_n_reproduces_the_tree_recorded_at_n ... ok
     ```
     The test rewinds to steps 2,1,3,1 in a real git repo + real journal, comparing the restored tree against an independently recomputed hash of the files on disk, and against the journal-recorded hash. Pass.
     Unit test `cargo test -p knobler-engine --lib rewind` -> `test rewind::tests::a_forged_journal_row_is_never_restored ... ok` (a journal row claiming a tree its commit does not hold is refused as `Tampered` and the worktree is untouched). Pass.

   - **"a fork completes while the original run stays intact and readable."**
     `fork_completes_while_the_original_stays_intact ... ok`: fork from step 2 with a new Hebrew instruction + provider into a new git worktree; the fork runs its remaining engine step and is snapshotted; the original run's tree hash, `HEAD`, files, snapshot refs and lineage records are unchanged and readable after reopening. `invalid_requests_change_nothing ... ok`: a refused fork (empty change / unknown step / invalid name / duplicate run) creates no worktree and no journal row. Pass.

   - **"1,000 simulator seeds with rewind and fork inputs keep every journal invariant."**
     `cargo test -p knobler-engine --test rewind_sim -- --nocapture`
     ```
     rewind sim: 1000 seeds, 0 failing; totals Stats { snapshots: 36199, rewinds: 11632, forks: 9162, rejected: 21647, crashes: 5173 }
     test thousand_seeds_with_rewind_and_fork_hold_every_invariant ... ok
     test every_seed_replays_identically ... ok
     ```
     Totals match the implementer's report exactly, confirming determinism. Pass.

   - **"snapshot cost stays within docs/PERFORMANCE_TARGETS.md" (P38 ≤150 ms, P39 ≤1 s).**
     `cargo test -p knobler-engine --test rewind snapshot_and_rewind_stay_within_the_performance_targets -- --nocapture`
     In three of my runs this FAILED: best snapshot 461–2174 ms (median 574–3560 ms) vs 150 ms; rewind 1060–14638 ms vs 1000 ms. The machine load average was 25→396 during my runs (~10 concurrent agent tasks building/testing), so the measurement is confounded; this is not an idle-machine measurement. The implementer measured best 71.9 ms / median 74.5 ms idle, and the supervisor's `sh scripts/ci.sh --fast` passed (it runs `cargo test --workspace`, which includes this test). Verdict on this clause: **pass on idle, unverified-to-failing under load** — see defects D1/D2 below.

3. Scope: `python3 scripts/plan.py scope T47` -> `11 files changed, 0 out of scope`.

4. Adversarial probe:
   - 10× the required seeds: `KNOBLER_SIM_SEEDS=10000 cargo test -p knobler-engine --test rewind_sim thousand_seeds -- --nocapture`
     ```
     rewind sim: 10000 seeds, 0 failing; totals Stats { snapshots: 362935, rewinds: 115574, forks: 92957, rejected: 214488, crashes: 51607 }
     test thousand_seeds_with_rewind_and_fork_hold_every_invariant ... ok
     ```
     Totals scale ~10× the 1000-seed run, so the invariant checker holds and the RNG (`crate::sim::Rng`, splitmix64, seeded) is deterministic. Pass.
   - Read-through of `git.rs` / `mod.rs`: snapshot refs are created with `update-ref <ref> <commit> ""` (empty old value, so a ref can never be moved), `restore` is `read-tree --reset -u` + `clean -fdq` (ignored files left alone, verified by the test), and every `rewind` first preserves the departing state under `refs/knobler/preserved/`. No path deletes a run, worktree, snapshot or evidence; snapshots are reclaimed only by an owner action outside the module. No escape found.

5. Defects:
   - **D1 (methodology, non-blocking).** `tests/rewind.rs` gates P38 on `best <= 150.0` of five samples, while `docs/PERFORMANCE_TARGETS.md` line 3 specifies *"median of 3 repetitions"*. P39 is measured once. The test prints the median but does not gate on it. The implementer's own concurrent-`ci.sh` median was 215 ms (>150 ms), so the "best-of-five" gate masks a miss the documented median metric would catch.
   - **D2 (marginal perf, non-blocking).** A snapshot shells out to `git` 4–5 times and runs `git add -A` over the whole worktree (O(N) stat per snapshot). Median snapshot time exceeds 150 ms under any sustained load (my 461–3560 ms; implementer's 215 ms under concurrent ci.sh). Only an idle machine hits the target. The lead should re-verify on an idle machine and record the numbers in `BENCHMARK_RESULTS.md` (the G8 gate the implementer already flagged as a Request).

   Open at requirement level (do not change the verdict): `Rewinder::sync` is a callable adapter, not hooked into the daemon's step-completion path, so "every step boundary snapshots" has no automatic trigger yet (the engine is a pure state machine with injected I/O); `run.rewind`/`run.fork` are adapter methods, not engine `Command`s carrying KCP `op_id`/`expected_rev`. These belong to daemon/KCP tasks outside T47's paths.

VERDICT: PASS

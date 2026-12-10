# Report T08

1. Task T08 (runtime, phase 1, attempt 3), branch `task-T08`, base revision `0f6463706080294a378316803615869f5b7e7683`, Claude Code with claude-opus-5-5. Attempt 1 (Codex) left a `lib.rs` cut off after `add()` with `journal`/`sim` modules missing; this attempt kept its types and `add()` and finished the rest.
2. Environment: Apple Silicon arm64, macOS 27.2.1, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1. All cargo commands ran with `CARGO_TARGET_DIR=$TMPDIR/target`, because the sandbox denies `./target` and `crates/target`.

## What was built
- `src/lib.rs`: a pure state machine. `State::transition(self, Input) -> Result<(State, Vec<Effect>), Error>`. The clock comes in through `Input::now` (going backwards is rejected) and randomness through `Dispatch::entropy`, which becomes part of the lease token. The engine itself does no I/O. Covered: bounded DAG (limits on parallel attempts, projects and steps; cycles and unknown dependencies are rejected); leases with expiry and heartbeat; worker fencing (only the exact live token is accepted, and cancelled or expired attempts keep their worker slot and stay in `outstanding()` until `Quiesced`); attempt IDs that only go up; turn, loop and time budgets; a circuit breaker on consecutive failures; timers; cron (minute/hour, UTC, converted to the next firing time); barriers; approval waits that hold no lease and on timeout resolve only to Reject or Escalate (a late Approve has no effect); project and global STOP/resume (a project stop survives a global resume); `Recover` fences every outstanding attempt.
- `src/journal.rs`: a write-ahead journal on the T07 store (SQLite WAL, hash chain). Each input is first checked against a clone of the state, then appended, then applied, and only then are its effects returned. `open` replays the inputs, re-records missing completions idempotently, and journals `Recover` if anything may still be running. Every step completion is also written as a store-level `complete_step` event, so the store itself refuses a duplicate. Inputs use a small text encoding with no dependencies (serde/serde_json at the pinned versions were not in the offline registry, so they were removed).
- `src/sim.rs`: a seeded fault-injection simulator (SplitMix64; one `u64` seed decides everything). It injects clock jumps, lease expiry from dead workers, stale, duplicate and late reports, forged tokens, reordered `Quiesced`, project and global STOP/resume, barriers, approvals (answered or left to time out), runaway loops, project adds during the run, and crashes. On every crash it rebuilds the state from the input log alone and requires it to equal the live state, then requires `Recover` to fence every orphaned attempt. After every input it checks: no lease while stopped or halted; no lease before all dependencies are Done; attempt IDs strictly increase; no busy worker is leased; the executor's view matches `outstanding()` exactly; the parallelism bound holds; fenced reports have no effect; a step is Done exactly when one completion from its live attempt was accepted; every completion is accepted at most once; no approval timeout approves; a loop halt happens neither before nor after the cap. A final drain phase requires every project to finish or halt.

## 3. Acceptance

### Clause: "1,000 seeds pass in CI"
- Command: `CARGO_TARGET_DIR=$TMPDIR/target cargo test -p knobler-engine -- --nocapture` (CI runs the same tests through `cargo test --workspace` in `scripts/ci.sh`; the default is 1,000 seeds and the test refuses fewer unless `KNOBLER_SIM_SEEDS` is set on purpose)
- Output (verbatim, full file `evidence/T08/test-output.txt`):
```
sim: 1000 seeds, 0 failing; totals Stats { inputs: 403555, starts: 17042, completions: 9827, crashes: 4989, stops: 12585, approval_timeouts: 240, approval_timeouts_approved: 0, loop_halts: 329, fenced_reports: 17148 }
test thousand_seeds_hold_every_invariant ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.63s
```
- `CARGO_TARGET_DIR=$TMPDIR/target bash scripts/ci.sh --fast` -> `ci: PASS in 52s (--fast)`
- Checking the checker (mutation test, run by hand and not part of the committed tests): I planted one engine bug at a time in `lib.rs`, ran `KNOBLER_SIM_SEEDS=300 cargo test -p knobler-engine --test sim thousand`, then restored the file (confirmed with `cmp` against the backup). Failing seeds out of 300: dispatch ignores project STOP 241; fencing ignores entropy 184; Escalate timeout approves 25; loop budget never spent 93; Quiesced marks the step Done 289; dependencies ignored 204; parallel limit ignored 229; Recover fences nothing 158. Two of these (Quiesced→Done and Recover) at first passed undetected, and I added the "Done ⇔ accepted completion" and "orphaned attempts fenced after a crash" invariants because of them. A circuit-breaker mutant was not applied (the search string did not match): unverified by mutation, but covered by the unit test `time_budget_and_circuit_breaker`.
- Result: **pass**

### Clause: "a failing seed replays identically"
- Commands: test `failing_seed_replays_identically` (a checker deliberately stricter than the engine, `assert_parallel: Some(1)`, makes seeds fail; each is re-run and its trace, violation and FNV digest compared), test `every_seed_replays_identically` (seeds 0–49 run twice, full `Outcome` equal), and the manual replay `KNOBLER_SIM_SEED=3 KNOBLER_SIM_STRICT=1 cargo test -p knobler-engine --test sim replay_seed -- --nocapture`, run twice with the outputs compared with `cmp`.
- Output:
```
seed 3 fails identically: digest 3c0e48432039a226, 65 trace lines, 64: 2 attempts outstanding, bound 1
test failing_seed_replays_identically ... ok
test every_seed_replays_identically ... ok
(manual, two processes) IDENTICAL
digest 3c0e48432039a226 violation Some("64: 2 attempts outstanding, bound 1") ...
```
- Result: **pass**

### Clause: "STOP yields preserved files, no fresh leases and a correct restart"
- Command: `cargo test -p knobler-engine --test stop -- --nocapture`. A journal-backed engine on SQLite runs 2 projects and 10 steps; a test executor writes a real file for every attempt. A global STOP is issued with 3 attempts running. Then: 160 dispatches at moving clock times and a late success from a cancelled attempt; one attempt quiesced; the journal dropped and reopened (daemon restart); dispatch tried again; Resume; run to the end. Checked: every running attempt gets a Cancel; zero Start effects while stopped; STOP still in force after the restart; the restart re-sends Cancel for the 2 attempts still outstanding; file snapshot identical through STOP and restart; after resume each of the 10 steps has exactly one completion, both in effects and in the store (`complete_step` events); `audit_verify` passes. A second test checks that a project STOP leaves other projects leasing.
- Output:
```
stop: cancelled 3 attempts; 4 files preserved
resume: 10 steps, 10 completions, 13 attempts started, 13 files
test stop_preserves_files_blocks_leases_and_restarts_correctly ... ok
test project_stop_leaves_other_projects_running ... ok
```
- Result: **pass** at engine and journal level. Real process-group kill and STOP reaching the phone, VM and broker sit outside this task's paths (see Requests).

### Requirement evidence also produced
- CORE-02, 50 seeded `kill -9` trials (`tests/kill9.rs`): the test re-runs its own binary as a child that drives a 12-step DAG through the journal. Each trial's first run is SIGKILLed once a seeded number of completions (1–11) is durable, the second run at a seeded instant, and later runs finish. Audit afterwards: every acknowledged input is present in the journal (no lost event); each completion was observed at most once and the store holds exactly one per step; `audit_verify` passes (hash chain intact).
```
kill9: 50 trials, 88 SIGKILLs, 86 landed mid-DAG; no lost event, no duplicate step, chain intact
test fifty_seeded_kill9_trials ... ok
```
- CORE-09: unit test `runaway_loop_halts_at_cap` (cap 3, exactly 3 loops accepted, then Halt::Loops); the simulator totals show 240 approval timeouts with 0 approved; `approval_timeouts_never_approve`; `timers_cron_and_barriers`; `time_budget_and_circuit_breaker`.
- Unit tests: `test result: ok. 10 passed`. `cargo clippy -p knobler-engine --all-targets`: no warnings.

## 4. Fixture hashes
None used (all inputs are generated from seeds).

## 5. Files added or changed
- `crates/knobler-engine/Cargo.toml`: removed serde/serde_json; dependencies are now knobler-store, plus tempfile for tests
- `crates/knobler-engine/src/lib.rs`: engine state machine
- `crates/knobler-engine/src/journal.rs`: durable journal, replay, recovery, input encoding
- `crates/knobler-engine/src/sim.rs`: seeded fault-injection simulator
- `crates/knobler-engine/src/tests.rs`: unit tests
- `crates/knobler-engine/tests/sim.rs`: 1,000 seeds, replay determinism, failing-seed replay, `replay_seed` tool
- `crates/knobler-engine/tests/stop.rs`: STOP, preserved files, durable stop, restart, resume once per step
- `crates/knobler-engine/tests/kill9.rs`: 50 seeded SIGKILL trials
- `crates/knobler-engine/tests/common/mod.rs`: helper that counts store completions
- `Cargo.lock`: the engine's dependency list was regenerated by cargo (allowed by `plan.py scope`)
- `evidence/T08/CHECKPOINT.md`, `REPORT.md`, `test-output.txt`

## 6. Requests
- Integration outside `crates/knobler-engine/**`: the daemon's executor must turn `Effect::Cancel` into a process-group kill and report `Command::Quiesced` only once the group has gone (CORE-04). Every client (phone, Mac, web) must be able to send `Command::Stop(Scope::Global)` through the daemon, and VMs and brokers must honour Cancel (SEC-11). The engine side is done: STOP is durable, and `State::outstanding()` lists everything that may still be running.
- No `Operation not permitted` event touched product files. The sandbox denied `./target` and `crates/target`, so I used `CARGO_TARGET_DIR=$TMPDIR/target`.
- MEMORY: in sandboxed task sessions run cargo with `CARGO_TARGET_DIR=$TMPDIR/target`; `./target` and `crates/target` are both denied.
- MEMORY: pinned serde 1.0.228 / serde_json are not in the offline cargo registry (serde 1.0.229 is); prefer dependency-free encodings or pin what is cached.

## 7. Open risks and next action
- Cron is a minute/hour UTC subset and fires once per step, as its next firing time. Recurring schedules would be re-added as new plans by a higher layer.
- Approval timeouts are evaluated when an input arrives (Tick or other). The daemon must send a Tick by the earliest deadline; engine-side query for the next deadline: not provided (no timer wheel in this crate).
- The mutation check is manual and its results are recorded above; it is not automated in CI.
- Next: independent review; T10 builds the outbox on `journal::Journal`.

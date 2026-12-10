# Report T10

1. Task T10 (runtime, phase 1, attempt 3), branch `task-T10`, base revision `0f21ef533d8b4aa1c85acdc37a5f1168d4b20654`, Grok 4.7.
2. Environment: Apple M3 Pro (`Mac15,6`), arm64, macOS 27.2.1, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05). Cargo used `CARGO_TARGET_DIR=$TMPDIR/knobler-t10-target`.

## What was built

`Outbox` sits on `Journal`. `Start` is at-most-once. `Cancel` is idempotent.

- `apply` journals the input, then an intent row, then returns. The caller may perform the external call only after `begin`. `finish` journals the receipt. The first receipt stands.
- A non-void receipt stays paired with engine completion. While the lease is live, `open` reports it in `Recovery::reconciled` so `Complete` is retried. Once that lease is fenced or gone and the step is not done, the intent pauses as `outcome_unknown` and the next `Start` is not journaled.
- `Outbox::resolve` is the owner decision for that pause. It journals `Command::Accept`, which records the step completed even though the fenced lease cannot accept `Complete`, and the following dispatch delivers no `Start`. A `done void` retirement (provably never sent) may be followed by a new attempt.
- `begin` of a `Start` fails when the lease is not live. `apply` that fences a still-intent start retires it in that call.
- A `Cancel` lost between the input and its intent row is rebuilt on `open`, including when that same input both fenced the lease and cleared it. The rebuilt cancel is idempotent. A start that already has a receipt stays paused if that cancel was the thing that would have made the step dispatchable.

## 3. Acceptance

### Clause: "interruption before and after an external action shows safe replay or a visible unresolved outcome, with zero duplicate effects across 50 trials."

- Command: `CARGO_TARGET_DIR=$TMPDIR/knobler-t10-target cargo test -p knobler-engine -- --test-threads=8 --nocapture`
- The provider log appends one line per call and does not collapse duplicates. Each trial SIGKILLs the child inside one window, restarts it, and reopens the store. `before` (17): intent is durable, the call has not run, restart replays it, the log has one line. `after` (17): the call was synced, the receipt was not, restart reconciles, the log stays at one line. `unknown` (16, of which 8 already had the effect): the probe cannot answer, `outcome_unknown` is in the store and in `outcome_unknown()`, and the restart does not append another line.
- Output (deciding lines; full suite summary in `evidence/T10/test-output.txt`):

```
outbox matrix: replays 20, reconciles 10, pauses 10, calls 35
test seeded_windows_do_not_duplicate ... ok
outbox: 50 trials, 50 SIGKILLs, before 17, after 17, unknown 16 (8 already had the effect); duplicate effects 0
test fifty_trials_show_replay_or_outcome_unknown_without_duplicates ... ok

running 20 tests
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.90s
```

- Same command, rest of the crate: unit 11 passed, including `accept_completes_a_fenced_step_and_quiesce_cannot_reopen_it`; kill9 `50 trials, 82 SIGKILLs, 81 landed mid-DAG; no lost event, no duplicate step, chain intact`; sim `1000 seeds, 0 failing`; stop `10 steps, 10 completions`. All 39 tests passed.
- `CARGO_TARGET_DIR=$TMPDIR/knobler-t10-target cargo clippy -p knobler-engine --all-targets -- -D warnings` exited 0.
- `python3 scripts/plan.py scope T10` printed `9 files changed, 0 out of scope`.
- Result: **pass**

CORE-03 uses the same run: crash before the effect replays once; crash after it reconciles or pauses as `outcome_unknown`; duplicate effect count is 0; the pause is visible on reopen (`outcome_unknown()` and the stored payload `outcome_unknown`).

Regressions for the attempt-3 review, in `crates/knobler-engine/tests/outbox.rs`:

- `receipt_is_reconciled_until_complete_and_expiry_pauses` — a second open before `Complete` offers the same receipt again; `Tick` at lease expiry pauses, `Complete` on the fenced lease does not land, and the next dispatch is paused. One provider call.
- `quiesce_at_expiry_keeps_one_effect` — `Quiesced` at the expiry instant, and the same input written through `Journal::apply` only, both leave `outcome_unknown` and rebuild or deliver the `Cancel`. The next dispatch is paused.
- `begin_rejects_a_start_after_its_lease_is_fenced` — `begin` after `Stop` returns an error. An in-flight start that is then finished pauses instead of accepting another `begin`.
- `observed_on_a_fenced_start_stays_paused_until_the_owner_resolves` — `resolve` sets the step `Done`, and the following dispatch delivers no `Start`.

## 4. Fixture hashes

None. Inputs and crash windows come from the trial seed. The provider log is created per trial under a temp directory.

## 5. Files added or changed

- `crates/knobler-engine/src/lib.rs`: `Command::Accept` records a fenced or dropped step done
- `crates/knobler-engine/src/journal.rs`: encode and decode `accept`
- `crates/knobler-engine/src/tests.rs`: fenced `Accept` does not reopen on `Quiesced`; encode round-trip
- `crates/knobler-engine/src/outbox.rs`: receipt stays paired with completion; dead-lease starts pause; `begin` rejects a fenced start; lost cancels are rebuilt; `resolve` accepts the step
- `crates/knobler-engine/tests/outbox.rs`: regressions for the attempt-3 review
- `evidence/T10/CHECKPOINT.md`, `REPORT.md`, `test-output.txt`

## 6. Requests

- The daemon executor has to drive `Outbox` (`apply`, `begin`, perform, `finish`, and on restart `Recovery`). While `reconciled` is non-empty and the lease is live, it must journal `Complete` before the lease expires. `outcome_unknown` is closed by `Outbox::resolve`, which records the step done. `Journal::open` still fences and does not reconcile.
- A stored receipt is not cleared by a later `Absent`. `resolve` records the step done, so a cancel that truly removed the effect has no owner action that re-opens the step for another attempt.
- `Operation not permitted`: `git checkout` could not take the worktree index lock while undoing a rustfmt pass. Restored `sim.rs`, `lib.rs`, `journal.rs` and `src/tests.rs` by rewriting their contents from `git show`. No product data was lost.
- MEMORY: `rustfmt` on `src/lib.rs` reformats every submodule; format only the file you mean to change.
- `scripts/ci.sh --fast` was not rerun by me (unverified). `evidence/T10/CHECKS.txt` is the previous supervisor run.

## 7. Open risks and the next action

- `ApprovalRequested` and the other local effects are not outbox intents. A duplicate notification is outside this task.
- A caller that performs the provider call without `begin`, or that performs a start the outbox did not deliver, can still duplicate an effect. The guarantee is for the `begin` / `deliver` protocol the tests follow.
- `Accept` clears a `Halt::Circuit` and resets the failure count, because the halt was produced by expiry before completion. A circuit opened by real failed attempts is cleared too if the owner then resolves one observed step.
- Next: independent review. Nothing here is committed.

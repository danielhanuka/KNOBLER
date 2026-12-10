# Review T10 — claude-api-sonnet (implementer: Grok 4.7, attempt 3)

## 1. Rebuilt from the task branch at 52c823fe48a024e0e435aa20ab50e03150886d9e
- `CARGO_TARGET_DIR=$TMPDIR/knobler-t10-rev3 cargo test -p knobler-engine -- --test-threads=8 --nocapture` — exit 0. 11 unit, 2 kill9, 20 outbox, 4 sim, 2 stop all passed.
- `cargo clippy -p knobler-engine --all-targets -- -D warnings` — exit 0.
- `scripts/ci.sh --fast`: supervisor ran it, `CHECKS.txt` shows exit 0. I did not rerun it (unverified by me).

## 2. Accept clause rerun
"interruption before and after an external action shows safe replay or a visible unresolved outcome, with zero duplicate effects across 50 trials."
Verbatim:
```
outbox matrix: replays 20, reconciles 10, pauses 10, calls 35
outbox: 50 trials, 50 SIGKILLs, before 17, after 17, unknown 16 (8 already had the effect); duplicate effects 0
test fifty_trials_show_replay_or_outcome_unknown_without_duplicates ... ok
kill9: 50 trials, 84 SIGKILLs, 81 landed mid-DAG; no lost event, no duplicate step, chain intact
```
Result: pass. Real SIGKILLs of a child process, provider log counts every call.
The four defects of the attempt-2 review each have a regression that now passes: `receipt_is_reconciled_until_complete_and_expiry_pauses`, `begin_rejects_a_start_after_its_lease_is_fenced`, `quiesce_at_expiry_keeps_one_effect`, `observed_on_a_fenced_start_stays_paused_until_the_owner_resolves`.

## 3. Scope
`python3 scripts/plan.py scope T10` -> `10 files changed, 0 out of scope`.

## 4. Adversarial probe
Temporary copy outside the repo (nothing added to the worktree): begin, perform, finish; crash; reopen; Tick at t=1100 (past lease expiry); cancel begun and finished; Quiesced; crash; reopen; Dispatch.
Output: `PROBE starts=0 paused=Some(2) unknown=[2]`. No second provider call, and the unresolved outcome is visible via `outcome_unknown()`.

## 5. Defects
None found.

## Open at requirement level
- The daemon executor must drive `Outbox` (apply/begin/finish/Recovery) and journal `Complete` while `reconciled` is non-empty. No owner-facing UI for `outcome_unknown` exists yet; only the API.
- An owner `resolve` of an observed step records it done; no path re-opens it for another attempt (REPORT Requests).
- `Accept` also clears a `Halt::Circuit`.
- Guarantee holds only for callers that follow the `begin`/`deliver` protocol.

VERDICT: PASS

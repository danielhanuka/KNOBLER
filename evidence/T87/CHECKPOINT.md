# Checkpoint T87 — 2026-12-06 — Grok 4.7 (attempt 6)
## Done
- Standing objectives and routines live in `crates/knobler-learn/src/routines/` with `tests/routines.rs`. `knobler-gates` is a normal dependency. `pub mod routines` is declared in `src/lib.rs`. No `main.rs` (the crate is a library).
- REVIEW.md defects D1–D11 (attempt 1, revision `08c9413`) stay fixed. Reviews 2–6 produced no new verdict (quota). This attempt kept that code and closed two holes a re-review can still hit:
  - A caller corpus that fills `rounds` no longer hides the over-long probe. From two rounds up, one input is longer than 128 bytes. One round is still exactly the caller's input.
  - The scheduler starts the next tick after the routine that last consumed a run. A budget of one run per window rotates through the routines. `AlreadyProposed` still consumes a run, because crash fuzz still executes.
- Git commands ignore the owner's global config and drop `GIT_DIR` and the other repository-redirect variables.
- `evidence/T87/probes/adversarial.rs` looks up actions by routine, so a rotated order does not fail the withheld-crash probe.
## Next
- Supervisor checks and an independent review. This session did not commit, merge, push, or edit the ledger.
## Decisions
- The owner statement is the schedule. "keep the app crash-free" and "בלי קריסות" bind all four routines. Any objective's quiet hours defer every routine of the project. Budgets are per objective and window. `SkippedNoInput` and `NotModified` do not consume a run. `AlreadyProposed` does, because crash fuzz still executes. The next tick starts after the routine that last consumed a run, so a one-run window rotates.
- A proposal is gated only when the caller supplies a free fixer, a free auditor, and a performance probe, and `knobler-gates` marks the run done. Without them the proposal is filed with `gates_passed=false` and `gate_runner=none`. The Hebrew text says the gates have not passed.
- Exploration spends USD 0. A metered tick, or a fixer or auditor whose billing is not `Free`, is refused before a journal append. Replaying an existing tick id returns the stored outcome.
- Dependency watch reads the caller snapshot. An unchanged etag and pin digest is not-modified and does not consume a run. No network.
- Fuzz candidates: caller corpus, then unrotated length probes, then seed-rotated short values, then seeded random strings. One argument per run. From two rounds up, one input is longer than 128 bytes even when the corpus fills the budget. One round is the caller's input.
- Git commands set `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` to `/dev/null` and drop `GIT_DIR` and the other repository-redirect variables.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --test routines -- --test-threads=8 --nocapture` -> 13 passed, including `ORC-08 PASS`, `PRJ-04 PASS`, `QUIET PASS`, `BUDGET PASS`, `DEPS PASS`, and `the_next_window_gives_the_single_run_to_the_next_routine`. The seeded commit hash changes every run. This session: commit `dd8610b07f102afeacf37f6a81190a361acec950`.
- `CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --lib` -> 11 passed.
- `CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --test academy --test compounding --test evals` -> 15, 8 and 11 passed.
- `CARGO_TARGET_DIR="$PWD/target" cargo clippy -p knobler-learn --offline --no-deps --all-targets -- -D warnings` -> finished clean. Without `--no-deps`: unverified this session. The previous attempt saw a pre-existing `type_complexity` warning in `knobler-store` (outside this task).
- Adversarial file: copy `evidence/T87/probes/adversarial.rs` to `crates/knobler-learn/tests/adversarial.rs`, run `cargo test -p knobler-learn --offline --test adversarial -- --test-threads=1`, then delete the copy. This session: 6 passed. The copy was removed.

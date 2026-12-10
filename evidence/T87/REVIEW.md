# Review T87 — Claude Code, Claude Sonnet 5.5 (implementer: grok:default, attempt 6)

Branch `task-T87`, HEAD `4bd20db`. This replaces the attempt-1 review.

## 1. Rebuild and tests

```
CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline -- --test-threads=8
```
All suites pass: 22 unit, 15 academy, 8 compounding, 11, 7, and `routines` 13 passed, 0 failed.
CHECKS.txt: `scripts/ci.sh --fast` exit 0, `CHECKS: PASS`. `python3 scripts/plan.py scope T87`: 18 files changed, 0 out of scope.
`cargo clippy -p knobler-learn --no-deps --all-targets -D warnings` still errors, but all errors are in `src/intel/*` (not this task's paths); none in `src/routines` or `tests/routines.rs`. Earlier D11 is closed. `cargo fmt --check`: no diffs in routines.

I read `tests/routines.rs` and `src/routines/propose.rs`. The Accept clauses are exercised by `seeded_crash_is_found_linked_reproduced_and_gated` (fuzz finds exit 139, links the build commit, reproduces in a worktree at that HEAD, fixer edits a second worktree, real `knobler-gates` runs, patch checked to stop the crash and keep `session hello`), `routines_respect_run_budget`, `routines_respect_quiet_hours_and_do_not_burn_budget`, `the_next_window_gives_the_single_run_to_the_next_routine`, `one_objectives_quiet_hours_defer_the_whole_project`, and the PRJ-04 test-failure and CI-failure linkages.

## 2. The six earlier defects, probed against current code

I added a scratch test (`tests/zz_probe.rs`, since deleted) built from the test helpers.

- D1 fabricated gates: closed. `grep -rniE "SimProbe|SimAuditor|FIXED_MAIN" src` finds nothing. `propose.rs` takes the fixer, performance probe and auditor from the caller (`ChangeTools`); with none, the proposal is `gates_passed=false`, `gate_runner=none`, and the Hebrew says it has not passed gates (probe D4 output below). The test probe returning `[1,1,1]` is a test fixture and is labelled so in the test and the report. Auditor must be a distinct provider (`require_distinct_provider: true`); billed/unknown workers are refused (`a_billed_worker_is_refused_before_anything_is_written`).
- D2 hardcoded fix: closed. The fix comes from an injected `Fixer`; the gates replay the crashing input and run the project's own test command in the candidate worktree. A fixer that replaces `main.sh` with `exit 0` ends `GatesFailed` (probe: three ticks all `GatesFailed`, no proposal).
- D3 leftover worktree: closed. Probe: three consecutive gate-failed ticks all returned `Ok`, leftover directories 0, `git worktree list` 1 line each time; a following good tick gave `CrashFuzz Ran`, `gated=true`. Withheld-crash path covered by `a_withheld_crash_does_not_block_later_ticks_and_files_next_window`.
- D4 live code deleted: closed. Probe source with `pub fn`, `pub async fn`, indented `pub fn` methods, `#[no_mangle] fn`, a function whose name appears in a string: the only removal proposed was `dead_one`.
- D5 claimed checks that never ran: closed for the finding path. Analysis-only proposals are `gates_passed=false` with "ההצעה עדיין לא עברה שערים"; the GATED text is only used when `verified.is_some()` (`drive.rs:546`). A dead-code proposal is later gated through the real runner at no extra budget (`dead_code_note_is_ungated_until_the_gates_pass_on_the_commit`).
- D6 reproduce once: closed. Probe: `reproduce` three times into the same `work_root` and once into another: all `Ok(true)`.

## 3. Accept clauses

| Clause | Result |
|---|---|
| Seeded crash found, reproduced, linked to commit, proposed as a fix that passes the gates | PASS (routines test, with fixture fixer/auditor/probe injected through the product API; the gate runner is the real `knobler-gates`) |
| Routines respect budgets and quiet hours | PASS |
| PRJ-04 crash, test and CI failures linked build to commit and reproduced in a worktree | PASS |

## 4. Adversarial notes

Weak fixer probe: a fixer that writes `exit 0` to both `app/main.sh` and `app/test.sh` passes the gates, because the candidate's own tests are run and `allowed_paths` in the test spec is `app`. This is the caller's `GateSpec.allowed_paths` choice and no product adapter exists in this task's paths, so it is listed below, not a defect of this task.

## Open at requirement level

- No product adapters for a real fixer, performance probe or auditor exist inside `crates/knobler-learn/src/routines/**`; with real workers the end-to-end result is `unverified`. Whoever wires the daemon should exclude test files from `allowed_paths` or run tests from the base commit, because a fixer can currently weaken the project's own tests (probe above).
- Crash fuzzing is a deterministic candidate generator over the commit's program; coverage-guided fuzzing is beyond this task.
- `cargo clippy -D warnings` fails in `src/intel/*` (another task).

VERDICT: PASS

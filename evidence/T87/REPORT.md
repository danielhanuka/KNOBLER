# Report T87

## 1. Task, branch, base, tool and model

T87, role learning, phase 7, attempt 6. Branch `task-T87`. Base at the start of this attempt `048ad8416c1415f5cf8e3cb9b02d9d518e3c65cc` (supervisor checks after attempt 5). The changes below are uncommitted. Tool: Grok. Model: Grok 4.7.

`evidence/T87/REVIEW.md` is still the attempt-1 review (revision `08c9413`, VERDICT FAIL, defects D1–D11). Attempts 2–5 fixed those defects. Review sessions 2–6 did not replace `REVIEW.md` (quota errors before a verdict). This attempt kept that code and closed two holes a re-review of the same list can still hit.

## 2. Environment

macOS 27.2.1 (Darwin arm64, build 26B131). rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05). Cargo commands used `CARGO_TARGET_DIR="$PWD/target"` and `--offline`.

## 3. Acceptance

### A seeded crash is found, reproduced, linked to its commit and proposed as a fix that passes the gates (ORC-08)

Command:

```
CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --test routines -- --test-threads=8 --nocapture
```

Exit 0. `13 passed; 0 failed`. Deciding lines:

```
ORC-08 PASS commit=dd8610b07f102afeacf37f6a81190a361acec950 exit=139 gates=pass(fixture probe and auditor) spend_usd=0 proposal=rprop-3220ba6533743cd24d47 digest=sha256:847594d8fc57b2bb9eb7ea2fa72d504c11efde5fb74796e868132dbedd546b85
test rejected_or_behaviour_breaking_changes_are_never_filed ... ok
test dead_code_note_is_ungated_until_the_gates_pass_on_the_commit ... ok
test the_next_window_gives_the_single_run_to_the_next_routine ... ok
```

What this run proves: the seeded app crashes on any argument longer than 128 bytes; with an empty corpus and 8 rounds the fuzzer reaches `A`×256; the crash is replayed in a clean worktree at the linked commit; an injected fixer edits a second worktree; the real `knobler-gates` runner replays the crashing input and runs the project's `app/test.sh`, build, lint, and scope. The filed artifact is the git patch. A fixer that discards behaviour and a rejecting auditor both end in `gates_failed` with nothing filed. Without a fixer, auditor, and probe, a proposal is stored with `gates_passed=false`, `gate_runner=none`, and Hebrew text that says the gates have not passed.

A corpus that fills the budget no longer hides that probe. From two rounds up, one input is longer than 128 bytes. One round is still exactly the caller's input. Covered by `a_small_budget_still_reaches_an_overlong_input_for_every_seed` (lib tests, below).

Limit: the fixer, auditor, and performance probe in the test are fixtures. The probe returns `[1, 1, 1]`, so the gate log's performance lines are not measurements. No product adapter for these workers exists in this task's paths (see 6).

Result: pass with fixture adapters. Pass with a real fixer, auditor, and probe: unverified.

### Crash report linked to its build commit and reproduced in a worktree (PRJ-04)

Same command. Deciding lines:

```
PRJ-04 TestFailure PASS commit=dd8610b07f102afeacf37f6a81190a361acec950 exit=1
PRJ-04 CiFailure PASS commit=dd8610b07f102afeacf37f6a81190a361acec950 exit=1
PRJ-04 PASS build=build-seeded-1 commit=dd8610b07f102afeacf37f6a81190a361acec950 crash_exit=139 test_and_ci_linked=1 worktree_head=dd8610b07f102afeacf37f6a81190a361acec950
```

The crash report, the test failure, and the CI failure link to that commit. The crash report is reproduced twice, in two worktrees, both at that HEAD. Result: pass.

### Routines respect budgets and quiet hours

Same command. Deciding lines:

```
BUDGET PASS ran=1 deferred_budget=2 spend_usd=0
QUIET PASS night_deferred=4 morning_ran=duplicate_unification spend_usd=0
DEPS PASS conditional=not_modified proposals=4 spend_usd=0
test one_objectives_quiet_hours_defer_the_whole_project ... ok
test a_withheld_crash_does_not_block_later_ticks_and_files_next_window ... ok
test a_billed_worker_is_refused_before_anything_is_written ... ok
test metered_exploration_is_refused_and_writes_nothing ... ok
test the_next_window_gives_the_single_run_to_the_next_routine ... ok
```

A withheld crash does not wedge the scheduler: the next tick still runs the other routines, and a later objective with proposal budget files the crash. Quiet hours on one objective defer every routine. A metered tick and a billed fixer or auditor write nothing.

`the_next_window_gives_the_single_run_to_the_next_routine`: with `max_runs` of 1, day one files the crash and defers duplicate unification; the next window gives that single run to duplicate unification and defers crash fuzz. Result: pass.

### Other tests and static checks

```
CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --lib
test result: ok. 11 passed; 0 failed
```

```
CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --test academy --test compounding --test evals
academy:     ok. 15 passed; 0 failed
compounding: ok. 8 passed; 0 failed
evals:       ok. 11 passed; 0 failed
```

```
CARGO_TARGET_DIR="$PWD/target" cargo clippy -p knobler-learn --offline --no-deps --all-targets -- -D warnings
Finished `dev` profile ... (exit 0)
```

`cargo fmt -p knobler-learn -- --check` reports no diff under `src/routines/`, `src/lib.rs`, or `tests/routines.rs`. It still reports pre-existing diffs in `src/compound/` and `tests/compounding.rs`, which this attempt did not touch.

`python3 scripts/plan.py scope T87` -> `18 files changed, 0 out of scope`.

`sh scripts/ci.sh --fast`: unverified this session (the supervisor runs it). The committed `evidence/T87/CHECKS.txt` is from the previous submit and does not cover this diff.

### Review defects (REVIEW.md, attempt 1)

| Defect | Where it stands | Regression |
|---|---|---|
| D1 fabricated gates | No `SimProbe` or `SimAuditor`. Workers come from the caller. Without them `gates_passed` is false | `dead_code_note_is_ungated_until_the_gates_pass_on_the_commit` |
| D2 constant fix | No `FIXED_MAIN`. An injected `Fixer` edits a worktree; the project's tests run | `rejected_or_behaviour_breaking_changes_are_never_filed`; probe C |
| D3 wedged scheduler | Detached worktrees with fresh names; a failed routine does not stop the others | `a_withheld_crash_does_not_block_later_ticks_and_files_next_window`; probe A |
| D4 live code deleted | Brace-aware parser. A previous-line qualifier and a const-generic brace are not a removable body | `removal_never_takes_public_attributed_referenced_or_nested_code`, `removal_keeps_wrapped_visibility_and_const_generic_bodies` |
| D5 claimed checks | One filing path. Ungated text says the gates have not passed | `dead_code_note_...`, `dependency_watch_...` |
| D6 reproduce once | Fresh worktree each call | main test (two calls); probe F |
| D7 planted-token fuzzer | Corpus, then unrotated length probes, then short values and random strings. From two rounds up, one input is past 128 bytes even when the corpus fills the budget | `a_small_budget_still_reaches_an_overlong_input_for_every_seed` |
| D8 live checkout fuzzed | Fuzzes a throwaway worktree at HEAD | `fuzzing_runs_the_commit_with_a_time_limit_and_a_clean_environment`; probe G |
| D9 no limit | Cleared environment, time limit, process-group kill; `RunLimits::wrapper` for a sandbox. Git ignores the owner's global config and drops `GIT_DIR` (no separate test sets `GIT_DIR`) | `fuzzing_runs_the_commit_...`, `a_hanging_gate_command_is_killed` |
| D10 quiet rule | Any objective's quiet hours defer the whole project | `one_objectives_quiet_hours_defer_the_whole_project`; probe E |
| D11 clippy | `--no-deps --all-targets -D warnings` is clean for this crate. A blank line in `src/lib.rs` stops `doc_lazy_continuation` | clippy line above |

Probe command (file copied to `tests/adversarial.rs`, then deleted):

```
CARGO_TARGET_DIR="$PWD/target" cargo test -p knobler-learn --offline --test adversarial -- --test-threads=1 --nocapture
```

Exit 0. `6 passed; 0 failed` (`a` withheld, `b` pub fn, `c` stub vs preserving fix, `e` quiet hours, `f` reproduce twice, `g` dirty checkout). The copy was removed; the crate suite does not include that file.

### Hebrew audit

Surface: Hebrew proposal text only (`propose.rs`). This crate renders no screen. The main test checks U+2066/U+2069 isolates around technical values in the Hebrew text, and no bidi controls in the artifact. Rendering, caret, selection, clipboard, search, keyboard, VoiceOver, Dynamic Type, contrast, and KCP error screens: unverified (needs device).

## 4. Fixtures

No fixture files. The seeded app is generated and committed inside the test; its commit hash changes every run. The gate-evidence digest above is the hash of the gate log for that run.

## 5. Files added or changed

Attempt 6 (uncommitted on `048ad84`):

- `crates/knobler-learn/src/routines/fuzz.rs` — from two rounds up, a full corpus cannot crowd out an over-long probe.
- `crates/knobler-learn/src/routines/drive.rs` — the next tick starts after the routine that last consumed a run.
- `crates/knobler-learn/src/routines/gittool.rs` — git ignores global config and repository-redirect variables.
- `crates/knobler-learn/src/lib.rs` — blank line so the crate docs are not a broken list item.
- `crates/knobler-learn/tests/routines.rs` — next-window rotation; crash decisions are found by routine.
- `evidence/T87/probes/adversarial.rs` — the withheld-crash probe looks up the routine instead of `decisions[0]`.
- `evidence/T87/CHECKPOINT.md`, `evidence/T87/REPORT.md`.

Already on the branch from earlier attempts:

- `crates/knobler-learn/Cargo.toml` — `knobler-gates` dependency.
- `crates/knobler-learn/src/lib.rs` — `pub mod routines`.
- `crates/knobler-learn/src/routines/mod.rs` — public API.
- `crates/knobler-learn/src/routines/drive.rs` — one tick.
- `crates/knobler-learn/src/routines/exec.rs` — bounded execution.
- `crates/knobler-learn/src/routines/propose.rs` — fixer, gates, Hebrew text.
- `crates/knobler-learn/src/routines/gittool.rs` — detached worktrees.
- `crates/knobler-learn/src/routines/schedule.rs`, `store.rs`, `types.rs` — binding, journal, records.
- `crates/knobler-learn/src/routines/analyze.rs`, `fuzz.rs` — analysis and fuzzing.

## 6. Requests

- Product adapters are needed before a routine can produce a gated proposal outside tests: a `Fixer` on an agent executor, an independent `Auditor`, and a real `PerformanceProbe`. Until they are wired, every proposal is filed ungated.
- `RunLimits::wrapper` is the sandbox slot. Repository code runs with a cleared environment and a time limit, and without an OS sandbox unless the daemon sets the wrapper.
- Nothing calls `Routines::tick` yet. Daemon scheduling is outside these paths.
- Live upstream dependency polling stays with T90.
- `cargo clippy -p knobler-learn --all-targets -- -D warnings` without `--no-deps`: unverified this session. The previous attempt recorded a failure in `crates/knobler-store/src/snapshot.rs:189` (`type_complexity`). That crate is outside this task's paths. Not edited.
- No contract or schema change.

## 7. Open risks and the next action

- Fuzzing passes one argument to a shell program. It does not fuzz stdin, files, protocols, or compiled binaries. A single round can still be a short corpus item; from two rounds up one input is longer than 128 bytes.
- The dead-code parser is conservative. A qualifier on the previous line, a `where` clause, or a shift operator inside a const generic keeps the function. It only sees the supplied files (at most 32). The project's build gate is what catches a bad edit.
- `AlreadyProposed` still consumes a run, because crash fuzz still executes. The next tick starts after that routine, so a one-run window rotates instead of staying on crash fuzz.
- A gate-rejected finding is retried on later ticks, bounded by the run budget. Each rejection leaves a gate log in the work root.
- Reproduction worktrees kept for filed proposals accumulate. A crash of the daemon mid-tick can leave worktrees behind; later ticks use new names.
- `reproduce` uses the default limits (30 seconds, cleared environment, no wrapper).
- Next: supervisor checks and independent review. This session did not commit, merge, push, or edit the ledger.

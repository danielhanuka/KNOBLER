# Report T61

1. **Task, branch, base revision, tool and model**
   - Task: T61 — AUT-02, Mac GUI broker (isolated process, cleared components only, sensitive actions Ask, screen lock suspends).
   - Branch: `task-T61`. Base revision for this attempt: `bae2b9a708bec29e37e0673ea7668531e8d926a7` (attempt 5's committed fixes; working tree clean at resume).
   - Tool and model: OpenCode / DeepSeek V4 Pro (`deepseek-v4-pro`), attempt 6. Earlier attempts were OpenCode / DeepSeek V4 Pro (1), Claude Code / Sonnet 5.5 (5); attempt 4 (Antigravity/Gemini) reviewed and wrote a FAIL that attempts 5–6 fixed and verified.

2. **Environment**
   - Hardware: Apple silicon (arm64), `arm64-apple-macosx27.2.0`.
   - OS: macOS 27.2.1 (BuildVersion 26B131).
   - Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, Apple clang 21.0.0 (clang-2100.4.1.1), Xcode 27.2.0 SDK.
   - Crate: `knobler-gui` v0.0.0, edition 2024, `unsafe_code = "forbid"`, **zero third-party dependencies** (empty `[workspace]`).

3. **Acceptance** — one block per `Accept:` clause. The task's `Accept:` is
   "approved action runs; unapproved sensitive action is blocked; lock suspends
   the broker."

   ### Clause 1 — approved action runs
   - Command: `cd automation/gui && cargo test --test accept approved_action_runs`
   - Verbatim output (deciding lines):
     ```
     running 1 test
     test approved_action_runs ... ok

     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.33s
     ```
   - Also covered by the acceptance command: `approved-action: pass`.
   - Result: **pass**. A benign workflow (focus → read → type → read → click → read) against the fixture desktop completes (`status=completed`, `steps=6`), the reads observe `Fixture Notes`, `edited`, `Saved!`, and the disposable clipboard stays empty (`EMPTY_CLIPBOARD`). The worker process is not alive after the run.

   ### Clause 2 — unapproved sensitive action is blocked
   - Command: `cd automation/gui && cargo test --test accept unapproved_sensitive_action_is_blocked`
   - Verbatim output (deciding lines):
     ```
     running 1 test
     test unapproved_sensitive_action_is_blocked ... ok

     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.39s
     ```
   - Also covered by the acceptance command: `sensitive-blocked: pass`.
   - Result: **pass**. `export` without an approval returns `status=asked`, `code=ask_sensitive`, `steps=1`; the clipboard is untouched. `delete` without an approval leaves no `desktop/trash.log`. The audit log records the Ask (`\task\task_sensitive\t`). The approval path is also shown (see `approved_sensitive_action_runs`): after `approve(export, com.example.notes, draft)`, the same workflow runs to completion (`steps=2`) and the disposable clipboard holds `secret draft\n`; the approval is one-shot — a third run Asks again.

   ### Clause 3 — lock suspends the broker
   - Commands (each run individually):
     `cd automation/gui && cargo test --test accept lock_suspends_the_broker_mid_run`
     `cd automation/gui && cargo test --test accept lock_before_run_suspends_and_resume_runs`
     `cd automation/gui && cargo test --test accept lock_between_steps_blocks_the_next_action`
   - Verbatim output (deciding lines):
     ```
     $ cargo test --test accept lock_suspends_the_broker_mid_run
     test lock_suspends_the_broker_mid_run ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.24s

     $ cargo test --test accept lock_before_run_suspends_and_resume_runs
     test lock_before_run_suspends_and_resume_runs ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.32s

     $ cargo test --test accept lock_between_steps_blocks_the_next_action
     test lock_between_steps_blocks_the_next_action ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.22s
     ```
   - Superset filter `cargo test --test accept lock_` (substring match, 6 tests):
     ```
     running 6 tests
     test system_lock_probe_reports_a_state ... ok
     test worker_that_exits_on_lock_leaves_no_process_and_stays_suspended ... ok
     test lock_between_steps_blocks_the_next_action ... ok
     test lock_suspends_the_broker_mid_run ... ok
     test lock_before_run_suspends_and_resume_runs ... ok
     test broken_lock_probes_count_as_locked ... ok
     test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 2.31s
     ```
   - Also covered by the acceptance command: `lock-suspends: pass`.
   - Result: **pass**. A lock mid-hold suspends (`status=suspended`, `steps=1`, all ≥3 spawned pids gone — the worker process group is signalled), the read after the hold does not run, and a durable `suspended` marker is written. A lock between steps blocks the next (already-approved) sensitive action and leaves the clipboard empty. A lock before run suspends without spawning (`steps=0`, no worker pid). After unlock + `resume`, the same session runs to completion.
   - **Live screen-lock transition**: `unverified`. The real physical lock/unlock is accepted at G5. The lock mechanism itself is real and runs on this machine:
     ```
     $ ./target/debug/knobler-gui lock-probe
     locked=0
     ```
     (`locked=0` = screen unlocked; `CGSSessionCopyCurrentDictionary()`'s `CGSSessionScreenIsLocked` key is absent while unlocked on macOS 27, so an absent key reads unlocked and an unreadable session dictionary reads locked — fail-closed.)

   ### Regression stress (the attempt-4 FAIL reproduced the mid-run lock race on run 2)
   - Commands:
     - `for i in $(seq 1 40); do cargo test --quiet --test accept lock_suspends_the_broker_mid_run; done` (idle) → **40/40 passed**
     - same loop with 11 background CPU-burner processes → **40/40 passed**
     - `for i in $(seq 1 20); do ./target/debug/knobler-gui accept; done` → **20/20 passed**
   - After every loop, no leftover `/bin/sleep 120` and no leftover `knobler-gui worker` processes (count `0`).

   ### Full acceptance command (one shot)
   ```
   $ cd automation/gui && cargo test --quiet
   running 8 tests  ... ok. 8 passed   (unit)
   running 18 tests ... ok. 18 passed  (integration)

   $ ./target/debug/knobler-gui accept
   approved-action: pass
   sensitive-blocked: pass
   lock-suspends: pass
   live-gui: unverified
   lock-system: unverified
   (exit code 0)
   ```
   `cargo clippy --all-targets -- -D warnings` clean (exit 0); `cargo build --release` clean (exit 0).

4. **Fixture hashes (sha256)**
   - `automation/gui/fixtures/apps/com.example.notes.txt`: `2b868fad8e09ad7968c7eefbf469b6dab94b03d3d2aa40dc45b8e75a6f09a2a3`
   - `automation/gui/lockprobe/lockprobe.c`: `324bb386cc74c544b1f4ca004de2f67f5e790a71bbd3c4784424cf106a7edd5c`

5. **Files added or changed** (all under `automation/gui/` and `evidence/T61/`)
   - `automation/gui/Cargo.toml`, `automation/gui/Cargo.lock` (generated, zero deps), `automation/gui/build.rs`
   - `automation/gui/lockprobe/lockprobe.c` (system CoreGraphics/CoreFoundation lock probe)
   - `automation/gui/src/lib.rs`, `accept.rs`, `action.rs`, `broker.rs`, `desktop.rs`, `disk.rs`, `lock.rs`, `proc.rs`, `report.rs`, `session.rs`, `text.rs`, `worker.rs`, `workflow.rs`, `bin/knobler-gui.rs`
   - `automation/gui/tests/accept.rs`, `automation/gui/fixtures/apps/com.example.notes.txt`
   - `evidence/T61/CHECKPOINT.md`, `evidence/T61/REPORT.md`
   - Attempt 6 changed only `evidence/T61/CHECKPOINT.md` and `evidence/T61/REPORT.md` (product code was already committed by attempt 5).

6. **Requests**
   - None blocking. No contract change needed; `python3 scripts/plan.py scope T61` reports `24 files changed, 0 out of scope`.
   - `Operation not permitted` observed earlier in the task: the sandbox denies `/usr/bin/osascript`. This is intended — the broker never uses osascript or a real GUI; the live GUI path runs under the daemon and is accepted at G5.
   - MEMORY: On macOS 27 `CGSessionCopyCurrentDictionary()` omits `CGSSessionScreenIsLocked` while unlocked — the key appears only when locked. A lock probe must treat an absent key as unlocked and an unreadable session dictionary as locked (fail-closed).
   - MEMORY: `automation/*` crates are standalone (empty `[workspace]`) and must never be added to the root workspace manifest; each carries its own `Cargo.lock`.
   - MEMORY: STOP/lock must not depend on which process (broker vs worker) notices first. The broker signals the worker process group on any worker exit before classifying the report, so a worker that exits on lock/crash/halt can never orphan its children.

7. **Open risks and next action**
   - The live macOS run (real Accessibility events, real pasteboard, a real lock/unlock cycle) is deliberately deferred to G5. G5 must exercise a real lock/unlock to confirm the `CGSSessionScreenIsLocked` present-when-locked assumption end-to-end.
   - Next: supervisor commits `task-T61`; an independent reviewer reruns `cargo test`, `knobler-gui accept`, `knobler-gui lock-probe`, the stress loops, and `plan.py scope T61`, then writes `evidence/T61/REVIEW.md`.

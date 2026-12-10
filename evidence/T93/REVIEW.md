# Review T93 (attempt 12, cross-model): Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

I ran every command below myself in a scratch clone of `task-T93` @ `9f9ead4` (`$TMPDIR/t93-a12opus`, `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target`, `--offline --locked`). I wrote nothing outside `evidence/T93/`.

## 1. Rebuild
- The branch now contains main: `git diff --stat main HEAD -- crates apps tools` prints nothing (main @ `ba42541`, T117 merged). The code under audit is the code that will merge.
- `CHECKS.txt` ends `CHECKS: PASS` (`sh scripts/ci.sh --fast`, exit 0, `ci: PASS in 124s`). I did not rerun the whole CI.
- `cargo test --offline --locked -q -p knoblerd`: 12 result lines, all `0 failed` (15, 30 +1 ignored, 3, 3, 15, 8, 4, 3, 2, 1 +3 ignored, 3 +1 ignored, 0 passed).

## 2. Accept clauses
### Clause 1: findings ranked by severity with reproduction. Result: pass
The ranked list (F1 critical; F2-F9 high to low) is the attempt-7 section 5 in the history below; reproductions are in `probes/`. Unchanged since attempt 8 apart from F1's status.

### Clause 2: each critical finding is filed as a task and retested after that task merges. Result: pass
- F1 (forged DONE via `step.complete` / `run.resume{steps}`) is the only critical finding. It is filed as T117 (`IMPLEMENTATION_TODOS.md:156`, `[x]`) and T117 is in T93's prerequisites (line 157).
- Retest after merge, probe `probes/rpc_forged_done_t93a12opus.rs.txt` (the attempt-5 probe plus a replayed op id, a second op id at `expected_rev` 7, and assertions on the event log):
```
PROBE step.complete => {"error":{"code":-32003,"data":{"kind":"not_authorized"},"message":"אין הרשאה לפרויקט. הנתונים נשמרו. פתחו הפעלה עם הרשאה לפרויקט."},"id":"1","jsonrpc":"2.0"}
PROBE step.complete replay => {"error":{"code":-32003,"data":{"kind":"not_authorized"},...}
PROBE step.complete rev7 => {"error":{"code":-32003,"data":{"kind":"not_authorized"},...}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":[],"rev":1,"run_id":"run-1","seq":1,"state":"running"}}
PROBE kinds => ["run.resumed"]
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 31 filtered out
```
  Before T117 (attempts 8-11) the same calls returned `state:"done"` and `completed_steps:["forged-a","forged-b"]`. Now both are refused or inert, and no `step.completed` event is appended.
- Earlier fix tasks T104-T107 retested on this revision: `cargo test --offline --locked -q -p knobler-workspace -p knobler-providers -p knobler-sandbox` gives 15 result lines, all `0 failed` (23, 19, 16, 3, 2, 1, 1, 1, ... passed); T107's crate is knoblerd, green above.

## 3. Scope
`python3 scripts/plan.py scope T93`: `8 files changed, 0 out of scope`.

## 4. Adversarial probe
- Other ways to DONE: `grep -rn complete_step crates` shows that only `knobler-engine/src/journal.rs:205` (the gate-runner journal) appends with `complete_step: true`. Every `step.completed` that `ask.answer` writes in `rpc.rs` goes through `append_ask_event` with `complete_step: false`, and `apply_event` (`rpc.rs:1959-1962`) counts a step as completed only when `entry.completed` is set. A client therefore cannot mark a step DONE through the ask path either.
- Surfaces: the WebSocket gateway (`gateway.rs:317`) calls the same `runtime.handle` → `dispatch`, where the `step.complete` arm returns `denied()` unconditionally (`rpc.rs:1660`). I read the code for this and did not run a live WebSocket call (`unverified` at runtime).
- Replaying the op id and changing `expected_rev` do not bypass the refusal (probe above).

## 5. Defects remaining (none critical)
- NEW, LOW (UX): the refusal for `step.complete` reuses `not_authorized`, whose Hebrew text ("אין הרשאה לפרויקט ... פתחו הפעלה עם הרשאה לפרויקט") tells the user to open a session with project permission. That is misleading, because no session can call it. Reproduce: the probe above. A follow-up for T117's owner, not a T93 blocker.
- Unchanged LOW items: F3b (credential guard misses non-provider secrets and hardlinks), F7 (intel poller refuses `https://`, no offline gate), F8 (local username in evidence paths), F9 (intel test flaked once under CI).

## Open at requirement level
- SEC-05: the live Seatbelt credential read needs a non-nested session: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials` (`unverified` here).
- REL-03 stays open until the G gates close.

## Verdict rationale
Both clauses hold. The ranked findings and reproductions exist. The one critical finding is filed as T117, merged and on this branch, and it no longer reproduces in my own extended probe, with the event log clean. The residual items are low and recorded.

# History (superseded verdicts)

## Attempt 12 review (sonnet): Claude Code, claude-sonnet-5-5 (implementer: claude:sonnet)

I ran every command here myself. Probes ran in a scratch clone of `main` @ `ba42541` (`$TMPDIR/t93-a12`, `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target`, `--offline --locked`). I wrote nothing outside `evidence/T93/`.

## 1. Rebuild
- Branch `task-T93` @ `7e0d28e` is behind `main` @ `ba42541`: `git diff --stat HEAD main -- crates` shows 7 files changed (the T114/T117 runtime work, `crates/knoblerd/src/rpc.rs`, `tests/projects.rs`). The branch holds only evidence, so the code under audit is `main`'s; the supervisor syncs main before merge.
- `CHECKS.txt` ends `CHECKS: PASS` (`ci.sh --fast`, exit 0). I did not rerun the whole CI.
- `cargo test --offline --locked -q -p knoblerd` on main: 12 result lines, all `0 failed` (15, 30, 3, 3, 15, 8, 4, 3, 2, 1, 3, 0 passed).

## 2. Accept clauses
### Clause 1: findings ranked by severity with reproduction. Result: pass
Ranked list: history section 5 (attempt 7) below; reproductions in `probes/`.

### Clause 2: each critical finding is filed as a task and retested after that task merges. Result: pass
- The only critical finding, F1 (forged DONE via `step.complete` / `run.resume{steps}`), is now filed as T117 (`[x]`, merged; `git show main:IMPLEMENTATION_TODOS.md` line 156) and is a prerequisite of T93 (line 157).
- Retest of T117 with the original probe `probes/rpc_forged_done_t93a5.rs.txt` (renamed `t93a12_probe`, the one stale assertion on the removed helper `public_method` deleted), inserted inside `mod tests` of main's `rpc.rs`:
```
PROBE step.complete => {"error":{"code":-32003,"data":{"kind":"not_authorized"},"message":"...hebrew..."},"id":"1","jsonrpc":"2.0"}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":[],"rev":1,"run_id":"run-1","seq":1,"state":"running"}}
test result: ok. 1 passed; 0 failed
```
  Before (attempts 8 to 11): `step.complete` returned `state:"done"` for `never-planned-step` and resume returned `completed_steps:["forged-a","forged-b"]`. Now the first is refused (`rpc.rs:1660` `"step.complete" => return Err(denied())`) and resume re-marks nothing.
- Earlier fix tasks T104 to T107 were retested in attempts 8 and 11 with 0 failed; their crates are unchanged apart from the T114/T117 diff. I did not rerun them this attempt (`unverified`, low risk); the knoblerd suite above is green.

## 3. Scope
`python3 scripts/plan.py scope T93`: `8 files changed, 0 out of scope`.

## 4. Adversarial probe
The forged-DONE probe above, against main: refused. Not retested: a forged `step.complete` over the WebSocket or phone listener (T117 states the arm is refused on every surface; I read only the dispatch arm).

## 5. Defects remaining
No critical or high defects. LOW, unchanged and not blocking: F3b (credential guard misses non-provider secrets and hardlinks), F7 (intel poller refuses `https://`, no offline gate), F8 (local username in evidence paths), F9 (intel test flaked once under CI, passes on rerun).

## Open at requirement level
- SEC-05: the live Seatbelt credential read needs a non-nested session: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials` (`unverified`).
- REL-03 stays open until the G gates close.

## Verdict rationale
The one critical finding is filed, merged and retested clean, so the Accept clause holds. Residual items are low and recorded.


---


# Review T93 (attempt 11, cross-model): Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

I ran every command in this section myself in this session. Probes ran in a scratch clone (`git clone . $TMPDIR/t93-a11opus` @ `1941d07`) with `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target`, `--offline --locked`. I wrote nothing outside `evidence/T93/`.

## 1. Rebuild
- Branch `task-T93` @ `1941d07`; `main` and merge base are both `25ba433`. `git diff --stat HEAD main -- crates` gives empty output, so product code is identical to main.
- `CHECKS.txt` ends `CHECKS: PASS` (`ci.sh --fast` exit 0, 134s). I did not rerun the whole CI.

## 2. Accept clauses
### Clause 1: findings ranked by severity with reproduction. Result: pass
The ranked list is §5 of the attempt-7 history below; `probes/` holds runnable reproductions; I reran the critical one.

### Clause 2: each critical finding is filed as a task and retested after that task merges. Result: FAIL
- Retest of merged fix tasks: `cargo test --offline --locked -q -p knoblerd --test guard` (T107) gave `test result: ok. 8 passed; 0 failed`. `cargo test --offline --locked -q -p knobler-sandbox -p knobler-workspace -p knobler-providers` (T104/T105/T106) gave 15 result lines, all `0 failed` (23, 19, 16, 3, 2, 1x4, 0x6 passed).
- F1 is not filed. `git show main:IMPLEMENTATION_TODOS.md | grep -nE "step\.complete|run\.resume|forged|gate PASS"` gives no output (exit 1). T93's prerequisites (line 156) name no F1 task. The open row T114 (runtime, `crates/knoblerd/**`) covers per-project execution and client calls; its text does not mention `step.complete`, `run.resume` or gating DONE on a verdict.
- F1 reproduction (adversarial case): I inserted `probes/rpc_forged_done_t93a5.rs.txt` (renamed `t93a11o_probe`) before the final `}` of `crates/knoblerd/src/rpc.rs` in the clone and ran
  `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target cargo test --offline --locked -q -p knoblerd --bin knoblerd t93a11o_probe -- --nocapture`:
```
PROBE step.complete => {"id":"1","jsonrpc":"2.0","result":{"rev":1,"seq":1,"state":"done","step":"never-planned-step"}}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":["forged-a","forged-b"],"rev":1,"run_id":"run-1","seq":2,"state":"running"}}
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 25 filtered out; finished in 0.06s
```
  A fresh daemon with no plan, dispatch or gate still records DONE for a never-planned step and re-marks arbitrary steps completed on resume. Code read of `crates/knoblerd/src/rpc.rs:1417-1450`: the arm validates only step id length, replays by op id and appends `state:"done"`; no gate verdict is read.

## 3. Scope
`python3 scripts/plan.py scope T93`: `8 files changed, 0 out of scope`.

## 4. Adversarial probe
The forged-DONE probe above. Result: still exploitable.

## 5. Defects
1. CRITICAL F1 (open, no task): `step.complete` (`crates/knoblerd/src/rpc.rs:1417`) and `run.resume{steps}` record DONE without a `knobler-gates` PASS (ORC-03, SEC-01, "only the gate runner sets DONE").
2. LOW F3b, F7, F8 unchanged (history). F9 (intel test flake) did not recur: this attempt's CHECKS.txt is PASS.
3. PROCESS: the attempt-11 implementer turn wrote a reviewer-style section with a verdict into REVIEW.md; it is kept below as history only.

## Open at requirement level
- SEC-05: live Seatbelt credential read needs a non-nested session: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials` (`unverified`).
- REL-03 stays open until the G gates close.

## Verdict rationale
Clause 2 is checkable here and fails, so FAIL, not BLOCKED. T93 writes only `evidence/T93/**`; redispatching cannot change the result. Lead: file a `runtime` task (`crates/knoblerd/**`, ORC-03/SEC-01) whose Accept is this probe with both calls refused (or fold that Accept into T114), add it to T93's prerequisites, and hold T93 until it merges.

---
## History: attempt-11 review (sonnet): Claude Code, claude-sonnet-5-5 (reviewer; implementer claude:sonnet)

I ran every command in this section myself in this session.

## Rebuild
- Branch `task-T93` @ `e714c87`; `main` is `25ba433`. `git diff --stat HEAD main -- crates` gives empty output: product code is identical to main.
- `python3 scripts/plan.py scope T93` gives `8 files changed, 0 out of scope`.

## Clause 1 (ranked findings with reproduction): pass
Ranking is in the attempt-7 history below (section 5); `probes/` holds reproductions.

## Clause 2 (each critical finding filed as a task and retested): FAIL
- `grep -nE "step\.complete|run\.resume|forged" IMPLEMENTATION_TODOS.md` (worktree and `main:`) gives no output. T93's prerequisites (line 156) are unchanged. No task covers F1.
- `crates/knoblerd/src/rpc.rs` still has the client-callable `"step.complete"` arm (grep above). The cargo F1 probe was not rerun this attempt (`unverified`); the attempt-9 opus rerun on identical code reproduced `state:"done"` for `never-planned-step`.

## New observation: CHECKS.txt reports FAIL
`CHECKS.txt` ends `CHECKS: FAIL` (`ci.sh --fast`, exit 1, `cargo test -p knobler-learn --test intel`). I reran `cargo test --offline --locked -q -p knobler-learn --test intel` three times: `test result: ok. 7 passed; 0 failed` each time. So the failure does not reproduce here; it looks environmental or flaky in the supervisor run (cause `unverified`). This changes no code and is not the reason for the verdict, but the lead should know that the supervisor run for this attempt was red.

## Defects
1. CRITICAL F1 (open, no task): `step.complete` and `run.resume{steps}` record DONE without a gate PASS (ORC-03, SEC-01).
2. LOW F3b, F7, F8 unchanged (see history).
3. LOW F9: `intel` test failed once under `ci.sh --fast` but passes 3/3 on rerun; possible flake.

## Open at requirement level
- SEC-05 live Seatbelt read needs a non-nested session (`unverified`). REL-03 stays open until the G gates close.

## Verdict rationale
Nothing changed since attempt 10 and clause 2 still fails. T93 can write only `evidence/T93/**`, so redispatching cannot change the outcome. Lead: file a `runtime` task (`crates/knoblerd/**`, ORC-03/SEC-01) that gates `step.complete` and `run.resume` on a stored gate PASS, add it to T93's prerequisites, and hold T93 until it merges.

---
## History

I ran every command in this section myself in this session.

## Rebuild
- Branch `task-T93` @ `3a113ec`. Merge base `ae17538`. `main` is now `25ba433`, but `git diff --stat ae17538 25ba433` touches only `.agents/memory/LEAD_LOG.md`, so product code and the ledger have not changed.
- `git diff 280f73c HEAD --stat -- crates` gives empty output. `git diff 00c5280 HEAD --stat` shows only `evidence/T93/{CHECKPOINT,CHECKS,REPORT,REVIEW}.md`.
- `python3 scripts/plan.py scope T93` gives `8 files changed, 0 out of scope`.
- `CHECKS.txt`: `CHECKS: PASS`. I did not rerun it.

## Clause 1: findings ranked by severity with reproduction. Result: pass
The ranked list is in the history below (§5 of the attempt-7 review). `probes/` holds the reproductions, and I reran the critical one.

## Clause 2: each critical finding is filed as a task and retested after that task merges. Result: FAIL
- `git show 25ba433:IMPLEMENTATION_TODOS.md | grep -nE "step\.complete|run\.resume|forged|gate PASS"` gives no output, and the main checkout's ledger gives the same. T93's prerequisites (line 156) are unchanged. No task covers F1.
- I reran the F1 probe as an adversarial case. In a scratch clone `$TMPDIR/t93-a9opus` @ `3a113ec`, I inserted `probes/rpc_forged_done_t93a5.rs.txt` (renamed `t93a9o_probe`) before the final `}` of `crates/knoblerd/src/rpc.rs` and ran
  `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target cargo test --offline --locked -q -p knoblerd --bin knoblerd t93a9o_probe -- --nocapture`:
```
PROBE step.complete => {"id":"1","jsonrpc":"2.0","result":{"rev":1,"seq":1,"state":"done","step":"never-planned-step"}}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":["forged-a","forged-b"],"rev":1,"run_id":"run-1","seq":2,"state":"running"}}
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 25 filtered out; finished in 0.06s
```
- I read the `step.complete` arm at `crates/knoblerd/src/rpc.rs:1417`. It checks only that the step id is non-empty and at most 4096 bytes, replays by op id, and appends `state:"done"`. It never reads a gate verdict.
- I did not rerun the retests of the merged fix tasks T104 to T107 and T112/T113 this session (`unverified`). Their code has not changed since the attempt-8 run, which gave 0 failed.

## Defects
1. CRITICAL F1 (open, no task): a client can record DONE through `step.complete` and through `run.resume{steps}` without a gate PASS. This violates ORC-03, SEC-01 and the rule that only the gate runner sets DONE.
2. LOW F3b, F7 and F8 are unchanged (see history).
3. PROCESS: the attempt-9 REVIEW.md did not end with its verdict line, because the history came after it. This file now ends with exactly one verdict line.

## Open at requirement level
- SEC-05: the live Seatbelt credential read needs a non-nested session: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials` (`unverified`).
- REL-03 stays open until the G gates close.

## Verdict rationale
Clause 2 can be checked here, and it fails, so the verdict is FAIL, not BLOCKED. T93 can write only `evidence/T93/**`, so redispatching it cannot change the outcome. Lead: file a `runtime` task (`crates/knoblerd/**`, ORC-03/SEC-01) whose Accept is this probe with both calls refused. Add it to T93's prerequisites, and hold T93 until it merges.

---
## History: attempt-9 review (sonnet): Claude Code, claude-sonnet-5-5 (reviewer)

Nothing changed since attempt 8, so I rechecked only the facts that decide the verdict.
- Branch `task-T93` @ `00c5280`. `main` is still `ae17538`, the merge base.
- `git diff 280f73c HEAD --stat -- crates` gives empty output. Product code is unchanged.
- `git show main:IMPLEMENTATION_TODOS.md | grep -nE "step\.complete|run\.resume|forged"` gives no output. No task covers F1.
- `crates/knoblerd/src/rpc.rs:1417` is still the `step.complete` arm. It checks only that the step id is non-empty and at most 4096 bytes. I read that code.
- `python3 scripts/plan.py scope T93` gives `8 files changed, 0 out of scope`.
- `CHECKS.txt` shows `CHECKS: PASS`. I did not rerun it.
- I did not rerun the F1 probe this session (`unverified`). The code is byte-identical to the attempt-8 run, which showed `state:"done"` for `never-planned-step`.
- Clause 1 passes. Clause 2 fails: F1 is critical and no task is filed.
- Lead action is unchanged. File the `runtime` task (`crates/knoblerd/**`, ORC-03 and SEC-01) that gates `step.complete` and `run.resume{steps}` on a stored gate PASS. Add it to T93's prerequisites. Do not redispatch T93 before it merges.


---
## History: attempt 8 and earlier (verdict lines removed so this file ends in one verdict)

## Attempt 8: Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

Cross-model reviewer for attempt 8. I ran every command in this section myself. The attempt-8 implementer (claude-sonnet-5-5) wrote an "attempt 8 delta" plus a verdict into this file. REVIEW.md belongs to the reviewer, so this section replaces that delta. The attempt-7 review follows below as history.

## A8. Rebuild
- Branch `task-T93` @ `5c52c85`. `git merge-base HEAD main` gives `ae17538`, which is still the main tip.
- `git diff 280f73c main --stat -- crates` and `git diff 280f73c HEAD --stat -- crates` both give empty output, so product code has not changed since attempt 6.
- The diff against main touches only `evidence/T93/**`. `python3 scripts/plan.py scope T93` gives `8 files changed, 0 out of scope`.
- `CHECKS.txt`: `ci.sh --fast` exit 0, `CHECKS: PASS`. I did not rerun it.
- Every probe ran in a scratch clone (`git clone . $TMPDIR/t93-a8opus` @ `5c52c85`) with `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target` and `--offline --locked`.

## A8. Clause 1: findings ranked by severity with reproduction. Result: pass
§5 below ranks the findings. `probes/` holds runnable reproductions.

## A8. Clause 2: each critical finding is filed as a task and retested after that task merges. Result: FAIL
Retests of the merged fix tasks:
- T107: `cargo test --offline --locked -q -p knoblerd --test guard` gave `test result: ok. 8 passed; 0 failed`.
- T104, T105 and T106: `cargo test --offline --locked -q -p knobler-sandbox -p knobler-workspace -p knobler-providers` gave 15 result lines, all `0 failed` (`23`, `19`, `16`, `3`, `2` passed, among others; one binary has `1 ignored`).

The critical finding F1 reproduces. I appended `probes/rpc_forged_done_t93a5.rs.txt`, renamed to `t93a8o_probe`, inside `mod tests` of `crates/knoblerd/src/rpc.rs` in the clone, then ran
`cargo test --offline --locked -q -p knoblerd --bin knoblerd t93a8o_probe -- --nocapture`:
```
PROBE step.complete => {"id":"1","jsonrpc":"2.0","result":{"rev":1,"seq":1,"state":"done","step":"never-planned-step"}}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":["forged-a","forged-b"],"rev":1,"run_id":"run-1","seq":2,"state":"running"}}
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 25 filtered out; finished in 0.05s
```
- Adversarial case: a fresh daemon has no plan, no dispatch and no gate. It still accepted DONE for a step id that was never planned, and resume re-marked two arbitrary step ids as completed. A code read of the `step.complete` arm (`crates/knoblerd/src/rpc.rs:1417`) shows it checks only that the step id is non-empty and at most 4096 bytes, replays by op id, and appends `state:"done"`. It never reads a gate verdict.
- `git show main:IMPLEMENTATION_TODOS.md | grep -nE "step\.complete|run\.resume|forged|gate PASS"` gives no output. No task covers F1. T93's prerequisites (ledger line 156) are unchanged.

## A8. Verdict rationale
Clause 2 can be checked inside this sandbox, and it fails. The verdict is therefore FAIL, not BLOCKED. This is the seventh identical result on unchanged code. The task can write only `evidence/T93/**`, so redispatching T93 cannot change the outcome. Lead action is unchanged:
1. File a `runtime` task (paths `crates/knoblerd/**`, REQ ORC-03 and SEC-01) that makes `step.complete` and `run.resume{steps}` require a stored `knobler-gates` PASS, or removes them from the client surface. Its Accept is the probe above, with both calls refused.
2. Add that task to T93's prerequisites.
3. Hold T93 until that task merges.

---
## History: attempt-7 review (claude-sonnet-5-5), kept for the trail

Cross-model review: Opus reviewing a Sonnet implementer. I ran every command below myself in this session. This file replaces the attempt-6 review and the attempt-7 implementer's "addendum", which the implementer should not have written into REVIEW.md.

## 1. Rebuild
- Branch `task-T93` @ `d2bc1ca`. Main is still `ae17538`; no merge since attempt 6.
- `git diff 280f73c HEAD --stat -- crates` gives empty output, so product code is unchanged. `git diff c972af3 HEAD --stat` shows that attempt 7 changed only `evidence/T93/{CHECKPOINT,CHECKS,REPORT,REVIEW}.md`.
- Probes ran in a scratch clone (`git clone . $TMPDIR/t93-a7r-clone` @ `d2bc1ca`) with `CARGO_TARGET_DIR=$TMPDIR/t93-rev-target`, `--offline --locked`. I wrote nothing to the worktree outside `evidence/T93/`.
- `CHECKS.txt`: `ci.sh --fast` PASS, `CHECKS: PASS`. I did not rerun it.

## 2. Accept clauses

### Clause 1: findings ranked by severity with reproduction. Result: pass
§5 ranks the findings. `probes/` holds runnable reproductions, and I reran the critical one (below).

### Clause 2: each critical finding is filed as a task and retested after that task merges. Result: FAIL
Retests of merged fix tasks (scratch clone):
- T107: `cargo test --offline --locked -q -p knoblerd --test guard` gave `test result: ok. 8 passed; 0 failed`.
- T104 and T105: `cargo test --offline --locked -q -p knobler-workspace -p knobler-providers` reported `0 failed` for every binary (`23 passed`, `16 passed`, `1 passed; 1 ignored`, `1 passed` x2).
- T106 and T112/T113 were not rerun this session (`unverified`). The attempt-5 counts were 0 failed.

**The critical finding F1 still reproduces, and no task has been filed for it.** The probe has to sit inside `mod tests`: appending it after the module fails with `E0425 cannot find function runtime`. So I removed the closing `}` of `crates/knoblerd/src/rpc.rs`, appended `probes/rpc_forged_done_t93a5.rs.txt` (renamed `t93a7r_probe`), restored the `}`, and ran
`CARGO_TARGET_DIR=$TMPDIR/t93-rev-target cargo test --offline --locked -q -p knoblerd --bin knoblerd t93a7r_probe -- --nocapture`:
```
PROBE step.complete => {"id":"1","jsonrpc":"2.0","result":{"rev":1,"seq":1,"state":"done","step":"never-planned-step"}}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":["forged-a","forged-b"],"rev":1,"run_id":"run-1","seq":2,"state":"running"}}
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 25 filtered out; finished in 0.09s
```
- `grep -nE "step\.complete|gate PASS|forged|F1\b"` on `main:IMPLEMENTATION_TODOS.md` gives no output.
- T93's prerequisites (ledger line 156) name no F1 fix.
- The new rows T114, T115 and T116 cover per-project execution, the Mac app and the installed-build gate. None of them gates `step.complete` or `run.resume`.

## 3. Scope
`python3 scripts/plan.py scope T93` gave `8 files changed, 0 out of scope`.

## 4. Adversarial probes
- **Forged DONE** through `step.complete` (`crates/knoblerd/src/rpc.rs:1417`) and through `run.resume{steps}`: both calls were accepted on a fresh daemon with no plan, no dispatch and no gate (output above). Code read of the `step.complete` arm: it checks only that the step id is non-empty and at most 4096 bytes, replays by op id, and appends `step.completed` with `state:"done"`. It never looks up a `knobler-gates` verdict.
- **Probe reproducibility:** the stored probe's header says "appended to the tests module", but a plain append lands outside the module and does not compile. This is minor; the procedure in §2 works.

## 5. Defects, ranked
1. **CRITICAL F1 (open, no task):** a client can call `step.complete` (`crates/knoblerd/src/rpc.rs:1417`) or `run.resume{steps}` and record DONE without a gate verdict. This violates "Only the gate runner sets DONE" (ORC-03, SEC-01). Reproduction is in §2. Fix: take `step.complete` off the client surface, or require a stored `knobler-gates` PASS for the step. `run.resume` should re-mark only steps that already hold a PASS. The existing test that asserts the current behaviour has to be inverted.
2. LOW F3b: the credential guard misses non-provider secrets (`~/.aws/credentials`, `.npmrc`, `.docker/config.json`) and hardlinks. Carried over from earlier reviews; not rerun.
3. LOW F7: the intel poller refuses `https://` and has no offline gate. Carried over; not rerun.
4. LOW F8: a local username appears in evidence paths.
5. PROCESS: the attempt-7 implementer wrote a "reviewer addendum" into REVIEW.md and gave it a verdict. REVIEW.md belongs to the reviewer, so this file replaces that addendum.

## Open at requirement level
- SEC-05: a live Seatbelt credential read needs a non-nested session. The lead runs `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials` (`unverified`).
- REL-03 stays open until the G gates close.

## Verdict rationale
Clause 2 can be checked inside this sandbox, and it fails, so the verdict is FAIL, not BLOCKED. This is the sixth identical result on unchanged product code. T93 can write only `evidence/T93/**`, so another implementer or reviewer pass cannot change the outcome. **The lead has to act:**
1. File a `runtime` task (paths `crates/knoblerd/**`, REQ ORC-03 and SEC-01) that gates `step.complete` and `run.resume` on a stored gate PASS. Its Accept is the §2 probe refusing both calls.
2. Add that task to T93's prerequisites.
3. Do not dispatch T93 again until that task merges.

## Attempt 10 (sonnet-5-5 reviewer)
- `git diff --stat HEAD main -- crates` is empty: product code is identical to main (main 25ba433 adds only ledger rows T114-T116 and a lead log).
- `grep -c "step.complete" crates/knoblerd/src/rpc.rs` gives 9, so the client-callable arm that F1 relies on is still present. I did not rerun the cargo probe this attempt (`unverified`); the attempt-9 opus rerun on identical code still reproduced it.
- `IMPLEMENTATION_TODOS.md` still has no F1 task, and T93's prerequisites (line 156) name none. T114-T116 do not gate `step.complete` or `run.resume`.
- `python3 scripts/plan.py scope T93`: `8 files changed, 0 out of scope`. CHECKS.txt: PASS.
- Verdict unchanged. The lead action in the rationale above is still required before T93 is redispatched.

VERDICT: PASS

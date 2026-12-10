# Review T117 — Claude Code, Opus 5.5 (implementer: claude:sonnet)

## 1. Rebuild
Scratch clone `git clone -b task-T117` into `$TMPDIR/t117-rev` at `b9a2095` (T117: supervisor checks). I made no writes in the worktree except to `evidence/T117/`.
`CARGO_TARGET_DIR=$TMPDIR/t117-rev-target cargo test --offline -p knoblerd` builds with no warnings (see §2c).
Code read of the diff (`git diff main...HEAD -- crates/knoblerd/src/rpc.rs`):
- The `"step.complete"` arm is now `return Err(denied())`, which is `ErrorKind::NotAuthorized` (rpc.rs:1660).
- `run.resume` drops `steps` from the payload, appends `run.resumed` and returns `completed_steps: []`. The step-append loop and `parse_step_list` are deleted.
- Both client surfaces reach this same dispatcher: the socket at `main.rs:432` and the gateway (WebSocket/phone) at `gateway.rs:317`, both through `runtime.handle`. So the refusal covers every surface.
- After the change, the only places that append `step.completed` are on the gate side: `dispatch_journaled` emits it only for `landed_commit` steps (rpc.rs:2234-2256), and the `approval.answer` Ask path does so only when `run.is_ok()` (rpc.rs:1805).

## 2. Accept clauses, rerun by me

### 2a. The T93 probe is refused on both calls and appends no `step.completed` event
The source is `/Users/owner/Developer/KNOBLER-wt/T93/evidence/T93/probes/rpc_forged_done_t93review.rs.txt`. The implementer reported this directory as absent, but it exists in the T93 worktree. I appended it to the tests module in the clone as `t117rev_probe_forged_done`, with these additions:
- an object-form `steps: [{step_id: "forged-c"}]` in `run.resume`;
- a `step.complete` whose step id is passed in the payload (`step_id`) instead of `params.step`;
- a final assert that the store holds no `step.completed` event.

`cargo test --offline -q -p knoblerd --bin knoblerd t117rev_probe -- --nocapture`:
```
PROBE step.complete => {"error":{"code":-32003,"data":{"kind":"not_authorized"},"message":"אין הרשאה לפרויקט. ..."},...}
PROBE run.resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":[],"rev":1,"run_id":"run-1","seq":1,"state":"running"}}
PROBE run.resume obj => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":[],"rev":2,"run_id":"run-1","seq":2,"state":"running"}}
PROBE step.complete payload => {"error":{"code":-32003,"data":{"kind":"not_authorized"},...}
PROBE kinds => ["run.resumed", "run.resumed"]
```
Before the fix (T93 REVIEW), the same probe gave `"state":"done"` and `completed_steps:["forged-a","forged-b"]`.

On "refused on both calls":
- `step.complete` returns a typed `not_authorized` error.
- `run.resume` does not return an error. It resumes the run and ignores the forged ids: it marks nothing and records no DONE.

The Work text explicitly allows this ("`run.resume` … ignores client-supplied step ids"), and the forged part of the call has no effect. **pass**

### 2b. A step that passed its gates is still DONE exactly once after stop and resume
I wrote my own probe, `t117rev_probe_dup_variants`, on the real gate path:
- `daemon` + `scripted_catalog` with `PLAIN_SANDBOX`;
- `approve_all` of the greeting plan, which lands step `plan-1@1/S1`;
- `run.stop`, drop the Runtime, rebuild it on the same base, then `run.resume`;
- count the non-Ask `step.completed` events.

Output on task-T117:
```
V2 resume => {"id":"1","jsonrpc":"2.0","result":{"completed_steps":[],"rev":2,"run_id":"run-1","seq":13,"state":"running"}}
V2 after resume count=1
```
The step is DONE exactly once after stop, restart and resume. A forged resume that names the landed id plus `forged-x` also adds no event (first probe run: `completed_steps:[]`). The implementer's inverted unit test `run_stop_global_blocks_leases_and_resume_completes_steps_once_across_restart` passes in the full run below. **pass**

### 2c. `cargo test -p knoblerd` passes
`CARGO_TARGET_DIR=$TMPDIR/t117-rev-target cargo test --offline -p knoblerd` on the clean clone:
```
test result: ok. 15 passed; 0 failed; 0 ignored
test result: ok. 30 passed; 0 failed; 1 ignored
test result: ok. 3 passed; 0 failed
test result: ok. 3 passed; 0 failed
test result: ok. 15 passed; 0 failed
test result: ok. 8 passed; 0 failed
test result: ok. 4 passed; 0 failed
test result: ok. 3 passed; 0 failed
test result: ok. 2 passed; 0 failed
test result: ok. 1 passed; 0 failed; 3 ignored
test result: ok. 3 passed; 0 failed; 1 ignored
test result: ok. 0 passed; 0 failed
```
No FAILED, no panics. `CHECKS.txt` also ends with `CHECKS: PASS`. **pass**

## 3. Scope
`python3 scripts/plan.py scope T117` → `4 files changed, 0 out of scope`.

## 4. Adversarial probe
- Forged ids in object form, forged ids passed as `step_id` in the payload, and a never-planned step: all refused or ignored. The store held only `run.resumed` (§2a).
- Forged resume after a real gate-passed step: no extra DONE (§2b).
- Re-approving the same plan, same `op-a`, after the step landed: one more `step.completed` journal event is appended for `plan-1@1/S1`. This is on the Attempt entity with `complete_step: false`, written by the gate runner for a landed commit. The count goes 1 → 2.
  - V0 (no stop/resume) and V1 (after stop/restart/resume) behave the same: `V0 after reapprove count=2`, `V1 after reapprove count=2`.
  - The **identical** probe on the base commit `07974c7` (main, before T117) prints the same numbers. So this is pre-existing, comes from the gate runner rather than a client, and is not part of this task's stop/resume clause. It is recorded below as an observation, not a T117 defect.

## 5. Defects
None in T117's scope.

Observations for the lead (non-blocking):
- O1 (pre-existing, `dispatch_journaled` rpc.rs:2234-2256): replaying `plan.approve` for an already-landed step journals a second `step.completed` (Attempt entity) every dispatch. A client counting `step.completed` events could show DONE twice. Consider a follow-up task to emit only when the attempt has no prior `step.completed`.
- O2: `docs/CONTRACTS.md` may still describe `step.complete` and `run.resume{steps}` as client commands. That is outside T117's paths; the implementer noted it under Risks.
- O3: the implementer marked the T93 probe as `unverified` (directory "absent"). It lives in the T93 worktree and I ran it (§2a).

## Open at requirement level
- ORC-05: "10 seeded false-success claims produce 0 DONE" belongs to the exec suite (`ten_seeded_false_successes_produce_no_done` passes in §2c) and to T93's retest.
- SEC-01: stale-approval and out-of-scope write denials on resumed workers are covered by other tasks and T93.

VERDICT: PASS

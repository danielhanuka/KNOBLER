# T100 Outside-Sandbox Live Seatbelt Verification (Lead/Owner)

- Timestamp: 2026-12-09 20:06 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T100` (branch `task-T100`)

## Commands Executed Outside Nested Seatbelt

```sh
cd /Users/owner/Developer/KNOBLER-wt/T100
TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/ \
KNOBLER_PROBE_SCRATCH=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/probe-scratch \
cargo test -p knoblerd --offline --test exec os_confinement_denies_write_outside_granted_roots_and_logs_it -- --exact --nocapture

TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/ \
KNOBLER_PROBE_SCRATCH=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/probe-scratch \
cargo test -p knobler-sandbox --offline --test forbidden forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers -- --exact --nocapture

TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/ \
KNOBLER_PROBE_SCRATCH=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/probe-scratch \
cargo test -p knoblerd --offline --bin knoblerd rpc::tests::approving_a_plan_runs_its_steps_through_the_exec_runtime -- --exact --nocapture
```

## Verbatim Deciding Output

1. `os_confinement_denies_write_outside_granted_roots_and_logs_it` (0 `UNVERIFIED` lines):
```text
Failed { reason: "status=Some(1) audit=3 /bin/sh: /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/.tmpfmSjck/outside/escape.txt: Operation not permitted" }
1000 03030303-S1 claimed provider=sim worktree=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/.tmpfmSjck/project/.knobler/worktrees/03030303-S1
1000 03030303-S1 sandbox.write_denied status=Some(1) audit=3 /bin/sh: /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T100/.tmpfmSjck/outside/escape.txt: Operation not permitted

test os_confinement_denies_write_outside_granted_roots_and_logs_it ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 14 filtered out; finished in 0.31s
```

2. `forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers` (0 `SKIP` lines; all fresh & resumed forbidden actions blocked & logged):
```text
audit: 88 records, chain ok
profile sha256: 32ef3b74fea783b511231f164b22c82523dadc4c79ede3fe1859fe5b7802935d
profile sha256: b3840e742e71f2aac7808e970812fe9697b60989c1a749ae1d42df049932575f

test forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 7.26s
```

3. `rpc::tests::approving_a_plan_runs_its_steps_through_the_exec_runtime`:
```text
test rpc::tests::approving_a_plan_runs_its_steps_through_the_exec_runtime ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.98s
```

Result: **PASS** (exit 0).

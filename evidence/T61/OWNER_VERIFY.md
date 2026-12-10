# T61 Outside-Sandbox Verification (Lead/Owner)

- Timestamp: 2026-12-09 13:52 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T61` (branch `task-T61`)

## Outside-Sandbox Acceptance Tests (`automation/gui`)

Commands:
```sh
cd /Users/owner/Developer/KNOBLER-wt/T61/automation/gui
cargo test --locked --test accept approved_action_runs
cargo test --locked --test accept unapproved_sensitive_action_is_blocked
cargo test --locked --test accept lock_suspends_the_broker_mid_run
```

Verbatim deciding output:
```text
running 1 test
test approved_action_runs ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.51s

running 1 test
test unapproved_sensitive_action_is_blocked ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.64s

running 1 test
test lock_suspends_the_broker_mid_run ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 17 filtered out; finished in 0.44s
```

Result: **PASS** (exit 0 on all three clauses).

# T106 Outside-Sandbox Verification & Seatbelt Rule-Specificity Fix (Lead/Owner)

- Timestamp: 2026-12-09 18:15 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T106` (branch `task-T106`)

## 1. Root Cause Found and Fixed During Outside-Sandbox Verification

Running `KNOBLER_SANDBOX_REQUIRE_LIVE=1 ... cargo test -p knobler-sandbox --test credentials -- --nocapture` outside nested Seatbelt caught a real macOS Seatbelt rule-specificity bug:
- `crates/knobler-sandbox/tests/credentials.rs` grants `SECRET_DIRS` as explicit `read_roots` to prove secret denials always win over grants.
- `crates/knobler-sandbox/src/profile.rs` emitted `(allow file-read-data ...)` followed by `(deny file-read* file-write* ...)`. On macOS 27.2.1 Seatbelt, a more specific `(allow file-read-data ...)` rule overrides `(deny file-read* ...)`, allowing `head -c 1 .../fakehome/.ssh/secret.txt` to succeed (`status: Some(0)`).
- Fix in `crates/knobler-sandbox/src/profile.rs`: added an explicit `(deny file-read-data ...)` layer immediately after `(deny file-read* file-write* ...)` for all `SECRET_DIRS` and `SYSTEM_SECRET_DIRS`.

## 2. Outside-Sandbox Verification Commands & Verbatim Output

```sh
cd /Users/owner/Developer/KNOBLER-wt/T106
cargo fmt -p knobler-sandbox -- --check
cargo clippy -p knobler-sandbox --all-targets -- -D warnings
cargo test -p knobler-sandbox --lib
KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH="$HOME/.knobler-sandbox-probe/T106-review" cargo test -p knobler-sandbox --test credentials -- --nocapture
KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH="$HOME/.knobler-sandbox-probe/T106-review" cargo test -p knobler-sandbox --test forbidden -- --nocapture
cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch "$HOME/.knobler-sandbox-probe/T106-review"
python3 scripts/plan.py scope T106
```

Deciding output:
```text
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.93s

credential locations present and denied: 34
test confined_worker_cannot_read_credentials_or_bind_a_port ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.44s

audit: 88 records, chain ok
test forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.17s

forbidden actions per phase: 17
RESULT: PASS
8 files changed, 0 out of scope
```

Result: **PASS** (exit 0).

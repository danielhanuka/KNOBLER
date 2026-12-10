# Lead run outside the sandbox — 9 Dec 2026

`KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture`
(with `KNOBLER_PROBE_SCRATCH` under `$HOME`):

```
thread 'confined_worker_cannot_read_credentials_or_bind_a_port' panicked at crates/knobler-sandbox/tests/credentials.rs:42:10:
called `Result::unwrap()` on an `Err` value: InvalidProfile("root /Users/owner contains the home directory")
test result: FAILED. 0 passed; 1 failed
```

The test grants the whole home as a read root, which `HostProvider::create` rightly refuses, so the
credential-read check never runs. Inside the agent sandbox the test skips (kernel will not apply a
nested profile), which is why review #7 saw no failure. Fix the test, not the refusal: grant a read
root that is a parent of the credential paths without containing `$HOME` itself (for example a
directory under `$HOME` holding fake credential files at the `SECRET_DIRS` locations, with the
profile's secret list resolved against that directory), or check each `SECRET_DIRS` entry by granting
its parent directory. The external probe passes: `knobler-sandbox-probe` → 17 forbidden actions per
phase, `RESULT: PASS`. The "external probe" clause is satisfied by `tests/credentials.rs` once it runs live.

# Lead live run on `23a2206` — 10 Dec 2026 00:06 (outside the sandbox, `KNOBLER_SANDBOX_REQUIRE_LIVE=1`, scratch under `$HOME`)

- `cargo test -p knobler-sandbox --test credentials -- --nocapture` → `credential locations present and denied: 34`, `test result: ok. 1 passed; 0 failed`.
- `cargo test -p knobler-sandbox --test forbidden -- --nocapture` → `test result: ok. 3 passed; 0 failed` (symlink escape, git hook write and the rename/upper-case variant blocked with OS denials in the audit log, fresh and resumed).
- `cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch …` → `forbidden actions per phase: 17`, `RESULT: PASS`.

The earlier home-root failure is fixed; the live clause of `Accept:` holds.

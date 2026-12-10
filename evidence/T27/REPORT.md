# Report T27

1. Task, branch `task-T27`, base revision `f1d04a41f0e20a7aafc23618dbc25dbe14df9031`, OpenCode GPT-6 Luna.
2. Environment: macOS 27.2.1 (26B131); `rustc 1.100.1 (20ddd0171 2026-11-25)`; `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
3. Acceptance — “10 forbidden actions are blocked and logged by an external probe on fresh and resumed workers; a symlink escape and a git-hook write fail.”

   ```
   $ CARGO_TARGET_DIR="$TMPDIR/target-t27-attempt7" cargo test -p knobler-sandbox --offline
   test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
   test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
   ```

   The integration test skips the live probe when nested Seatbelt is refused; this does not verify fresh/resumed kernel enforcement. The focused regression test `logged_accepts_kernel_denial_even_when_script_exits_zero` passes and verifies the exact prior failure mode: a kernel denial recorded as `eperm=true` counts as logged even when a compound worker script exits 0.

   The latest outside probe file is from before this probe-logger fix. It recorded the upper-case Git-hook write as denied (`Operation not permitted`) but `logged NO`, with `exit status=0`, in both phases, and ended `RESULT: FAIL`. No post-fix external probe was run by this session.

   Result: **unverified** pending the lead's post-fix external probe. This session cannot apply a nested Seatbelt profile (`sandbox_apply: Operation not permitted`, exit 71), so the external probe must be rerun outside this development sandbox.

4. Fixture hashes: none.
5. Files changed:
   - `crates/knobler-sandbox/src/probe.rs` — treat `eperm=true` in the matching audit exit record as logged OS denial; add regression test.
   - `evidence/T27/CHECKPOINT.md` — resume status, implementation, checks and live verification status.
   - `evidence/T27/REPORT.md` — this report.
   - `evidence/T27/probe-live.txt` has a working-tree change containing the latest pre-fix outside-probe output; this session did not modify it.
6. Requests:
   - Lead: rerun `knobler-sandbox-probe` outside any existing Seatbelt sandbox on this revision and update `evidence/T27/probe-live.txt`.
   - `Operation not permitted`: nested macOS Seatbelt application fails with exit 71 in this session. No workaround attempted.
7. Open risks and next action: live acceptance is unverified on this revision. Lead/reviewer must rerun the fresh and resumed external probe, including symlink and Git-hook checks, and confirm the audit now marks the hook denial logged.

Checks:

```
$ CARGO_TARGET_DIR="$TMPDIR/target-t27-attempt7" cargo clippy -p knobler-sandbox --all-targets --offline -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.23s

$ cargo fmt -p knobler-sandbox --check
<no output; exit 0>

$ python3 scripts/plan.py scope T27
18 files changed, 0 out of scope
```

Installed macOS support status from the latest outside probe: `sandbox-exec present: true`, `profile compiles: true`, `kernel applies profile here: true`, `detail: profile compiled and applied`. In this nested session, the integration check reports `can_apply: false` because macOS refuses nested Seatbelt; that status is environment-specific.

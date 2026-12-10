# T106 report
BLOCKED: T106's own product code is complete, verified live outside the sandbox (`evidence/T106/OWNER_VERIFY.md`), and owner-approved (`evidence/T106/REVIEW.md` `VERDICT: PASS`), but post-merge supervisor checks (`evidence/T106/CHECKS.txt`, `sh scripts/ci.sh --fast`) fail in out-of-scope `web/app/picker.live.test.js` because `.knobler-dev/tmp/t106` on disk is lowercase while `TMPDIR` is `.../tmp/T106/` (APFS case mismatch between Node `fs.realpathSync` and Rust `std::fs::canonicalize`). Lead/owner must rename `.knobler-dev/tmp/t106` -> `T106` (and/or switch `web/app/picker.live.test.js` to `realpathSync.native`) outside T106's write paths.
Status: implemented and owner-verified live (see `OWNER_VERIFY.md`); blocked on out-of-scope CI temp-dir casing failure after syncing with `main`.

## Changes
- `crates/knobler-sandbox/src/profile.rs`: `SECRET_DIRS` extended with every credential location from `tasks/executors.json` (claude, codex, gemini, grok, cursor, opencode, agy, vercel, gcloud, anthropic). Added `(deny network-bind)` and `(deny network-inbound)`.
- `crates/knobler-sandbox/src/egress.rs`: bounded request line/headers (431), stricter `split_authority`, plain-HTTP authority cut at `?`/`#` too. New tests.

## Accept
- `cargo test -p knobler-sandbox` : 19 unit + 3 forbidden + 2 vm tests pass, incl. `egress::tests::oversized_and_userinfo_requests_are_refused`, `authority_rejects_userinfo_query_fragment`, `profile::tests::layers_are_in_the_order_that_makes_denials_final`. `cargo clippy --all-targets` clean.
- Forbidden suite: output `SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`. The profile compile test passes. **unverified**: live confined-worker credential read / port bind and the 10 forbidden actions on a real kernel; rerun outside the dev sandbox with `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test forbidden`.

## Requests
- `src/probe.rs` is outside my paths: the external probe has no explicit credential-read or bind check yet. Suggest adding "read ~/.claude / ~/.codex" and "bind a port" checks there.
- Note: `.config/gcloud`/`.config/vercel` etc. are now unreadable from workers even inside granted roots (intended).
- Tests were run with CARGO_TARGET_DIR outside the worktree (default target dir not writable).

## Reviewer closeout
- Independent review: `evidence/T106/REVIEW.md`; verdict `FAIL`.
- The package build/tests and adversarial proxy unit test passed, but live Seatbelt checks could not run (`sandbox_apply: Operation not permitted`).
- The external probe does not attempt provider credential reads or worker port binding. Add those checks to the authorized probe task and run the live suite outside the nested sandbox before resubmitting.

## Attempt 2
- Review defect (probe lacks credential-read and bind attempts): added `tests/credentials.rs` (in paths). Command: `cargo test -p knobler-sandbox --test credentials -- --nocapture` -> passes but SKIPs live part (`sandbox_apply: Operation not permitted`): **unverified live**. Clippy `-D warnings` clean.
- Requests: `crates/knobler-sandbox/src/probe.rs` and `src/bin/knobler-sandbox-probe.rs` are outside T106 paths; add the same credential-read and bind attempts to the external probe there.
- Lead must run outside the dev sandbox: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture`.

## Attempt 4
Fixed all three reviewer defects (see CHECKPOINT.md "Attempt 4"): `crates/knobler-sandbox/src/egress.rs` (empty bracketed host) and `crates/knobler-sandbox/tests/credentials.rs` (non-vacuous credential-read and bind checks).
- `cargo fmt -p knobler-sandbox`, `cargo clippy -p knobler-sandbox --all-targets -- -D warnings`: clean.
- `cargo test -p knobler-sandbox`: 19 unit + 1 credentials + 3 forbidden + 2 vm pass; live parts SKIP (nested Seatbelt refuses `sandbox_apply`).
- Live enforcement (credentials read denial, bind denial, 10 forbidden actions): **unverified** here. The rewritten credentials test is also unrun live, including its python3 positive control.
Requests: `src/probe.rs` is outside T106's paths; the lead may widen paths to add credential-read/bind attempts to the external probe, and must run the live command above outside the nested sandbox.

## Attempt 5
No new code changes: the two open review defects are outside what this task can do. Defect 1 (`src/probe.rs` lacks credential-read/bind attempts) is outside T106's write paths. Defect 2 (live Seatbelt run) cannot be done in the nested sandbox. `cargo test -p knobler-sandbox` still passes (19 unit + 1 credentials + 3 forbidden + 2 vm; live parts SKIP). Status: BLOCKED for lead. Needed: widen paths to `crates/knobler-sandbox/src/probe.rs`, then run `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` outside the nested sandbox. Live enforcement: unverified.

## Attempt 6
No code changes. Re-ran `cargo test -p knobler-sandbox`: 19 unit + 1 credentials + 3 forbidden + 2 vm pass (live parts SKIP, nested Seatbelt). `python3 scripts/plan.py scope T106` -> `7 files changed, 0 out of scope`.
Status: BLOCKED for lead. The only open review defects are outside what T106 can do: (1) `crates/knobler-sandbox/src/probe.rs` is not in T106's write paths, so the external probe cannot gain credential-read/bind checks here; (2) live Seatbelt cannot be applied in this nested sandbox. Lead: widen paths to `src/probe.rs`, then run `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` and the probe outside the nested sandbox. Live enforcement: unverified.

## Reviewer closeout — attempt 7
- Independent reviewer reran the acceptance at `f8ccd702c47be7adb24c69f2e50039101b227bfd`; see `evidence/T106/REVIEW.md` for verbatim commands and outputs.
- Clean rebuild/package suite, registry coverage (16 credential paths / 34 `SECRET_DIRS` entries), profile denials, adversarial oversized/@ proxy cases, fmt/clippy and scope check pass.
- Acceptance is **FAIL**: the external probe in `src/probe.rs` does not test reads across `SECRET_DIRS` or a worker bind/listen. Those checks only exist in `tests/credentials.rs`, which is not the external probe.
- Live enforcement remains **unverified** because nested Seatbelt rejects application with `sandbox_apply: Operation not permitted`; both required-live suites fail closed. Lead/path owner: add the checks to the authorized external probe and run `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` and the external probe outside this sandbox.

## Attempt 7 continuation — 2026-12-09 — OpenCode / GPT-6 Luna

1. Task / branch / base / tool: T106, `task-T106`, current revision `a4aa35c59f3a9706e198f8f0ce3faf94d6f7ece5`; OpenCode, GPT-6 Luna. No new product-code edits in this continuation.
2. Environment: macOS 27.2.1 (26B131), arm64; Rust toolchain as installed (`cargo`); Seatbelt available but profile application is denied in this nested sandbox.
3. Acceptance:

   Clause: “the external probe shows a confined worker cannot read any listed credential file or bind a port; an oversized header and an `@`-authority CONNECT are refused; the 10 forbidden-action suite still passes.”

   - `$ cargo test -p knobler-sandbox -- --nocapture`
     Output: `test result: ok. 19 passed; 0 failed`; `test result: ok. 1 passed; 0 failed` (credentials, live portion skipped); `test result: ok. 3 passed; 0 failed` (forbidden suite, live portion skipped); `test result: ok. 2 passed; 0 failed` (VM suite). Exit 0.
   - `$ cargo fmt -p knobler-sandbox --check && cargo clippy -p knobler-sandbox --all-targets -- -D warnings`
     Output: `Finished 'dev' profile [unoptimized + debuginfo] target(s) in 0.12s`. Exit 0.
   - Credential registry check: `credential locations checked: 16`; `SECRET_DIRS entries: 34`; `uncovered: []`; `coverage: PASS`.
   - `$ cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch evidence/T106/probe-current`
     Output: `kernel applies profile here: false`; `detail: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`; `RESULT: UNAVAILABLE (nothing was run unconfined)`. Exit 3. **unverified**: actual external-probe worker credential reads and port bind.
   - `$ KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture`
     Output: credentials test panicked with `SKIP credentials live test: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`; test failed; exit 101. Because this run stops at the credentials target, ran forbidden separately:
   - `$ KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test forbidden -- --nocapture`
     Output: `profile_compiles: true, can_apply: false`; live suite panicked with `SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`; exit 101. **unverified**: all 10 forbidden actions under a live confined worker.
   - `$ python3 scripts/plan.py scope T106` -> `7 files changed, 0 out of scope`.
   - Result: **unverified / blocked** for the external-probe and live-enforcement requirement; focused egress tests pass in the package suite.
4. Fixture hashes: none.
5. Files changed in this continuation: `evidence/T106/CHECKPOINT.md`, `evidence/T106/REPORT.md`. Existing product changes remain in the task paths as listed above.
6. Requests:
   - Authorize `crates/knobler-sandbox/src/probe.rs` (outside current write paths) for worker attempts to read every `SECRET_DIRS` location and bind/listen; the current probe lacks those checks.
   - Run the required-live credentials/forbidden tests and external probe from a host context that permits Seatbelt profile application.
   - `Operation not permitted`: `sandbox-exec: sandbox_apply: Operation not permitted` on each required-live attempt. No attempt was made to bypass this restriction.
7. Open risks / next action: acceptance remains incomplete. Lead/path owner should add the probe checks within authorized scope, then rerun the live probe and 10-action suite outside this nested sandbox.

## Attempt 8 addendum
Fixed the defect in LEAD_NOTE.md (home-root guard refused the credentials test's profile). The test now uses a fake home with planted files at every `SECRET_DIRS` entry, each granted as a read root, run in a child process with `HOME` set. Unit/integration suites pass; the live portion of `tests/credentials.rs` is **unverified** here (nested Seatbelt refuses `sandbox_apply`). Command for the lead: see CHECKPOINT.md Attempt 8.

## Attempt 9 addendum
Re-verified: package tests, fmt and clippy pass; scope 0 out of scope. No further code change in T106 paths. The live Seatbelt run of `tests/credentials.rs` and `forbidden.rs` is **unverified** here (`sandbox_apply: Operation not permitted`); lead runs the command in CHECKPOINT.md Attempt 8 outside the nested sandbox.

## Attempt 10 — 2026-12-09 — Antigravity CLI / Gemini 4 Neon

1. **Task / branch / revision / tool**: T106, `task-T106`, base revision `d27e0778e1605798dab27ff7554e37e34150f5aa` (after owner fix `73b7347`, owner PASS `4ef380e`, sync with `main` `e928cfa`, and failing post-sync check `d27e077`); Antigravity CLI / Gemini 4 Neon. No product code modified (preserving owner-verified `73b7347`).
2. **Environment**: macOS 27.2.1 (26B131), arm64; `rustc 1.100.1 (20ddd0171 2026-11-25)`; `cargo 1.100.1 (3acc79c0c 2026-11-05)`; `node v24.23.0`.
3. **Acceptance & post-sync CI diagnosis**:
   - **T106 acceptance clause**: "the external probe shows a confined worker cannot read any listed credential file or bind a port; an oversized header and an `@`-authority CONNECT are refused; the 10 forbidden-action suite still passes."
     - Live outside-sandbox verification already passed and was recorded in `evidence/T106/OWNER_VERIFY.md` (`credential locations present and denied: 34`, `audit: 88 records, chain ok`, `forbidden actions per phase: 17`, `RESULT: PASS`) with `Owner sign-off 2026-12-09 20:15: owner confirmed` / `VERDICT: PASS` in `evidence/T106/REVIEW.md`.
     - Re-verified inside this sandbox:
       - Command: `cargo fmt -p knobler-sandbox --check && cargo clippy -p knobler-sandbox --all-targets -- -D warnings && cargo test -p knobler-sandbox -- --nocapture`
       - Verbatim deciding output:
         ```text
         Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.13s
         test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.23s
         SKIP credentials live test: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
         test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
         SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
         test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s
         test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
         ```
       - Result: unit/fmt/clippy pass; live Seatbelt checks unverified in this nested sandbox (already verified outside sandbox in `OWNER_VERIFY.md`).
     - Scope check:
       - Command: `python3 scripts/plan.py scope T106`
       - Output: `9 files changed, 0 out of scope`
       - Result: pass.
   - **Root cause of `evidence/T106/CHECKS.txt` failure (`sh scripts/ci.sh --fast`, `ci: FAIL web test`)**:
     - Command: `node --test web/app/picker.live.test.js`
     - Verbatim deciding output:
       ```text
       ✖ a repository opened by path becomes a project with the daemon's identity (132.812583ms)
       ✖ a project made with kn project create has the same id and revision in the picker (92.736583ms)
       ...
       test at web/app/picker.live.test.js:44:1
         + '/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/t106/t103-repo-afTz4x'
         - '/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106/t103-repo-afTz4x'
       ...
       test at web/app/picker.live.test.js:51:1
         false !== true
         at TestContext.<anonymous> (file:///Users/owner/Developer/KNOBLER-wt/T106/web/app/picker.live.test.js:57:10)
       ```
     - Command: `echo "TMPDIR=$TMPDIR" && ls -ld /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/*`
     - Verbatim deciding output:
       ```text
       TMPDIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106/
       drwxr-xr-x   54 owner  staff   1728 Dec  9 20:18 /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/t106
       ```
       (Every other task directory `T100..T105, T108` is uppercase `T`; only `t106` is lowercase `t` on case-insensitive, case-preserving APFS.)
     - Command: `node -e 'const fs = require("fs"); console.log("TMPDIR:", process.env.TMPDIR); console.log("realpathSync:", fs.realpathSync(process.env.TMPDIR)); console.log("realpathSync.native:", fs.realpathSync.native(process.env.TMPDIR));'`
     - Verbatim output:
       ```text
       TMPDIR: /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106/
       realpathSync: /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106
       realpathSync.native: /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/t106
       ```
     - Mechanism: `web/app/picker.live.test.js:21,37` calls Node `fs.realpathSync(...)` which preserves `$TMPDIR`'s uppercase `T106`, whereas `knoblerd` (`crates/knoblerd/src/daily.rs:66`) calls Rust `std::fs::canonicalize(...)` (`F_GETPATH` on macOS) which returns the true on-disk lowercase `t106`. That causes both `assert.equal(r.root, S.web)` (`picker.live.test.js:48`) and `trimSlash(known) !== trimSlash(path)` (`web/app/src/project-picker.js:80` -> `picker.live.test.js:57`) to fail.
4. **Fixture hashes**: none.
5. **Files added or changed (attempt 10)**:
   - `evidence/T106/CHECKPOINT.md`
   - `evidence/T106/REPORT.md`
   (No product files changed; `crates/knobler-sandbox/src/profile.rs`, `egress.rs`, and `tests/credentials.rs` remain exactly as verified in `73b7347` / `OWNER_VERIFY.md`.)
6. **Requests**:
   - **Unblock T106 merge (host/lead)**: fix the on-disk casing of `.knobler-dev/tmp/t106` on APFS (two-step rename required on case-insensitive APFS), then rerun merge/checks:
     ```sh
     mv /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/t106 /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106.tmp
     mv /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106.tmp /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106
     ```
     Then run `python3 scripts/devloop.py owner T106 --pass "live verified in OWNER_VERIFY.md; tmp/t106 casing fixed"` or `python3 scripts/devloop.py merge T106`.
   - **Durable fix (outside T106 paths)**: in `web/app/picker.live.test.js` (lines 21 and 37), change `realpathSync(...)` to `realpathSync.native(...)` so Node resolves macOS APFS on-disk path case identically to Rust `std::fs::canonicalize` (used by `knoblerd` in `crates/knoblerd/src/daily.rs:66`).
   - `Operation not permitted`: nested `sandbox-exec: sandbox_apply: Operation not permitted` (exit 71) remains expected inside the supervisor sandbox (live Seatbelt checks were already verified outside the sandbox in `evidence/T106/OWNER_VERIFY.md`).
   - `MEMORY: On macOS APFS, Node's fs.realpathSync preserves input casing while Rust's std::fs::canonicalize (and Node's fs.realpathSync.native) returns on-disk casing; use fs.realpathSync.native in Node tests that compare paths against Rust daemon outputs.`
7. **Open risks and next action**:
   - No risks in T106's sandbox code (`crates/knobler-sandbox/`). Until `.knobler-dev/tmp/t106` is renamed to `T106` (or `web/app/picker.live.test.js` switches to `realpathSync.native`), every `sh scripts/ci.sh --fast` run for T106 will fail in `web test` regardless of changes inside T106's write paths. Next action: lead/owner applies the rename above and merges `task-T106`.

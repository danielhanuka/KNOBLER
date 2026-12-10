# T106 checkpoint
- [x] SECRET_DIRS: added provider credential stores (.claude, .claude.json, .codex, .gemini, .grok, .cursor, .config/{cursor,anthropic,gcloud,opencode,vercel}, .local/share/opencode, Application Support Claude/Codex/Cursor/antigravity/...). Unit test asserts each.
- [x] Profile denies network-bind and network-inbound (unit test).
- [x] EgressProxy::handle_conn bounds: line 8 KiB, 64 headers, 32 KiB total -> 431.
- [x] split_authority rejects @, ?, #, /, whitespace, empty host, bare v6.
- [ ] Live probe: unverified (nested sandbox_apply refused here).

## Reviewer progress
- Reviewed task sources, credential registry and existing probe; `src/probe.rs` contains no worker attempts to read provider credential files or bind a listening port.
- Acceptance clause rerun: package tests and adversarial oversized/@ request test pass; static registry cross-check covers all executor `creds` paths; live suite fails closed because this nested sandbox cannot apply Seatbelt, and source review confirms the external probe has no provider-credential-read or worker-bind attempt. Acceptance is not met.
- Done: wrote `evidence/T106/REVIEW.md` (verdict FAIL) and added reviewer closeout to `evidence/T106/REPORT.md`.
- Next: stop; lead should add explicit provider-credential-read and bind attempts to the authorized external probe and run the live suite outside this nested sandbox.
- Open questions: live enforcement remains unverified here; see exact lead command and scope-check limitation in REVIEW.md.

## Attempt 2
- [x] Added `crates/knobler-sandbox/tests/credentials.rs`: a confined worker (HostProvider) tries to read every existing `SECRET_DIRS` path and to bind/listen on a port; asserts all fail. (`src/probe.rs` is outside this task's paths, so the review defect was addressed in `tests/**`; propose adding the same attempts to probe.rs under Requests.)
- [ ] Live run unverified here: nested sandbox_apply refused -> test SKIPs. Lead: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` outside the dev sandbox.

## Reviewer progress (attempt 2)
- Reviewed `task-T106` at `495fb289af4c1f2b4c6bb79671f139284ef9001a` (implementer: `claude:sonnet`, reviewer: Antigravity / Gemini 4 Neon).
- Done:
  - Rebuilt and ran `cargo test -p knobler-sandbox -- --nocapture` (19 unit + 1 credentials + 3 forbidden + 2 vm pass; live suites SKIP on nested Seatbelt), `cargo clippy -p knobler-sandbox --all-targets -- -D warnings` (clean), `cargo fmt -p knobler-sandbox --check` (clean).
  - Verified scope: `python3 scripts/plan.py scope T106` -> `7 files changed, 0 out of scope`.
  - Verified `SECRET_DIRS` static coverage against `tasks/executors.json` and `adapters/*.json` (all 11 paths covered) and `egress.rs` oversized-header / `@`-authority tests (3/3 pass).
  - Verified fail-closed behavior under `KNOBLER_SANDBOX_REQUIRE_LIVE=1` (`--test credentials` and `--test forbidden` exit 101) and `knobler-sandbox-probe` (`RESULT: UNAVAILABLE`, exit 3).
  - Found concrete fixable defects inside T106's write paths: vacuous/non-discriminating port-bind and credential-read tests in `crates/knobler-sandbox/tests/credentials.rs` and empty bracketed host acceptance (`[]:443`) in `crates/knobler-sandbox/src/egress.rs:94-101`.
  - Wrote `evidence/T106/REVIEW.md` with `VERDICT: FAIL`.
- Next: Implementer (attempt 3) fixes the defects in `crates/knobler-sandbox/tests/credentials.rs` and `crates/knobler-sandbox/src/egress.rs`; once clean, the subsequent review can report `BLOCKED` for the lead to run the live Seatbelt suite outside the nested sandbox (and decide on widening `paths` to `crates/knobler-sandbox/src/probe.rs`).
- Open questions / blockers: Live Seatbelt enforcement remains unverified inside this nested sandbox (`sandbox_apply: Operation not permitted`, exit 71); `crates/knobler-sandbox/src/probe.rs` is outside T106's write paths.

## Attempt 4
- [x] Review defect 3: `split_authority` rejects empty bracketed host; `[]:443` and `[]` added to the unit test.
- [x] Review defects 1-2: `tests/credentials.rs` rewritten: whole home granted as read root (so SECRET_DIRS precedence is what denies), paths shell-quoted, each denial must be EPERM on stderr, `tried > 0` asserted under REQUIRE_LIVE, python positive control before the bind test, bind must fail with EPERM/PermissionError, audit chain verified.
- [ ] Live run still unverified here (nested sandbox_apply refused -> SKIP). Lead: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` outside the dev sandbox.

## Reviewer progress — 2026-12-09 — GPT-6 Luna
- Done: forcibly rebuilt `knobler-sandbox`, ran all package tests, reran oversized-header and bad-authority tests, compared executor credential paths against `SECRET_DIRS`, ran the external probe and fail-closed live tests, and reran the scope check.
- Findings: unit/build/clippy/fmt checks pass; executor registry paths are covered. The external probe exits 3 (`RESULT: UNAVAILABLE`) in this nested Seatbelt. Static review also finds `src/probe.rs` does not attempt all provider credential paths or bind/listen; only the separate `tests/credentials.rs` does. Live 10-action enforcement is unverified.
- Acceptance status: not met; see `evidence/T106/REVIEW.md` for exact commands, outputs and defect.
- Next: lead should resolve the external-probe coverage/scope issue, then run `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` and `cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch "$HOME/.knobler-sandbox-probe/T106-review"` outside this nested sandbox.
- Open questions / blockers: the current allowed write paths exclude `crates/knobler-sandbox/src/probe.rs`; live Seatbelt checks cannot run here (`sandbox_apply: Operation not permitted`).
- How to verify: `cargo test -p knobler-sandbox -- --nocapture`; live commands above must be rerun outside this sandbox.

## Attempt 5
- No code defects remain inside T106's write paths. Re-ran `cargo test -p knobler-sandbox`: all pass (live parts SKIP, nested Seatbelt).
- Remaining review items need the lead: (1) widen paths to `crates/knobler-sandbox/src/probe.rs` for credential-read/bind probe checks; (2) run the live commands outside the nested sandbox. Not workable by me (out-of-scope; `sandbox_apply` refused).

## Reviewer progress — 2026-12-09 — OpenCode / GPT-6 Luna
- Started independent review at branch `task-T106`, revision `287e3535c8cbce2f10e95642ddbf0ef5ef2018a2`.
- Initial source audit confirms credential-read / bind assertions exist in `tests/credentials.rs`, but `src/probe.rs` has no such checks in its live forbidden-action phase; the task specifically asks for the external probe to show both.
- Rebuild/package suite: `cargo clean -p knobler-sandbox && cargo test -p knobler-sandbox -- --nocapture` -> exit 0; 19 unit, 1 credentials, 3 forbidden, and 2 VM tests report passed. However, the live credential and forbidden suites explicitly SKIP because Seatbelt returns `sandbox_apply: Operation not permitted`; package green does not verify the live requirements.
- Acceptance clause review: executor credential registry coverage PASS (16 locations, 34 SECRET_DIRS entries, none uncovered); oversized header and `@` CONNECT adversarial proxy tests PASS (431 / 400 assertions); external probe reports `RESULT: UNAVAILABLE`; required-live credential and forbidden tests fail closed on `sandbox_apply: Operation not permitted`; static source confirms external probe lacks the required credential-read and bind checks. Clause NOT MET; review verdict FAIL for the external-probe coverage defect, with live enforcement also unverified.
- Scope: `python3 scripts/plan.py scope T106` -> `7 files changed, 0 out of scope`.
- Done: wrote `evidence/T106/REVIEW.md` with rebuild, acceptance reruns, scope output, adversarial proxy cases, defect, sandbox request, and final `VERDICT: FAIL`.
- Next: stop and leave the task for the lead.
- Open questions: live Seatbelt enforcement must be run by the lead outside this nested sandbox; external probe must be updated by an authorized task/path owner to test all credential locations and bind/listen.
- How to verify: see exact command/output transcripts and lead request in `evidence/T106/REVIEW.md`.

## Attempt 6
- No code defects in paths; tests re-run green (live SKIP). Blocked on lead: widen paths to src/probe.rs and run live suite outside nested sandbox.

## Reviewer progress — 2026-12-09 — OpenCode / GPT-6 Luna (attempt 7)
- Acceptance clause rerun from `f8ccd702c47be7adb24c69f2e50039101b227bfd`: clean rebuild and full `cargo test -p knobler-sandbox -- --nocapture` succeeded, but the live credential and forbidden-action tests skipped because Seatbelt returned `sandbox_apply: Operation not permitted`.
- Verified the executor registry's 16 `creds` entries are covered by 34 `SECRET_DIRS` entries; profile unit test asserts both network denials. Oversized request/header and userinfo CONNECT tests pass, including 431/400 expectations.
- Ran the external `knobler-sandbox-probe`: `RESULT: UNAVAILABLE`, exit 3. Static source check finds no `SECRET_DIRS` traversal or worker bind/listen check in `src/probe.rs`; those checks exist only in `tests/credentials.rs`. The required-live credential and forbidden suites fail closed with exit 101 in this nested Seatbelt.
- Scope rerun: `7 files changed, 0 out of scope`.
- Acceptance clause status: FAIL due to missing credential-read/bind checks in the external probe; actual OS-level live enforcement is unverified in this sandbox. See `evidence/T106/REVIEW.md`.
- Next: lead/path owner should add the credential and bind attempts to the external probe (or adjust task scope/acceptance) and run the live required suite/probe outside this nested Seatbelt.
- Open questions: live enforcement; external probe coverage outside this task's write paths.
- How to verify: see exact command/output transcripts and lead request in `evidence/T106/REVIEW.md`.

## Attempt 7 continuation — 2026-12-09 — OpenCode / GPT-6 Luna
- Re-read the checkpoint, checks, report and review; current branch is `task-T106`, revision `a4aa35c59f3a9706e198f8f0ce3faf94d6f7ece5`; no pre-existing working-tree changes.
- Confirmed the fixable code in allowed paths is present: `SECRET_DIRS`, the two network denials, egress request/header bounds, and authority parsing tests. Current `src/probe.rs` still has no provider credential traversal (only a host-side `TcpListener::bind` at line 99); `src/probe.rs` is outside the authorized paths.
- Done: `cargo test -p knobler-sandbox -- --nocapture` -> exit 0 (19 unit, 1 credentials, 3 forbidden, 2 VM tests; live credential/forbidden tests SKIP because Seatbelt cannot apply). `cargo fmt -p knobler-sandbox --check && cargo clippy -p knobler-sandbox --all-targets -- -D warnings` -> exit 0. Registry cross-check -> 16 locations, 34 entries, no uncovered locations. `python3 scripts/plan.py scope T106` -> `7 files changed, 0 out of scope`.
- Acceptance clause status: **not met**. External probe command exits 3 with `RESULT: UNAVAILABLE (nothing was run unconfined)`. Required-live credential and forbidden commands each fail closed with exit 101 and `sandbox_apply: Operation not permitted`; no real confined worker result can be established here.
- Next: stop and request an authorized probe-path change; lead/path owner must add credential reads and worker bind to the external probe and run it plus the required-live suites outside this nested sandbox.
- Open questions / blockers: acceptance requires the external probe to test credential-file reads and a confined worker bind; cannot implement because probe source is out of scope. Live Seatbelt enforcement is unavailable in this nested sandbox.
- How to verify: rerun `KNOBLER_SANDBOX_REQUIRE_LIVE=1 cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture` and `cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch "$HOME/.knobler-sandbox-probe/T106-review"` from a host where Seatbelt can apply the profile.
Attempt 6 review: static/unit checks pass; live Seatbelt unverifiable here -> BLOCKED (see REVIEW.md)

## Attempt 8
- Addressed LEAD_NOTE.md: `tests/credentials.rs` no longer grants the whole home (which `HostProvider::create` rightly refuses). It plants a file at every `SECRET_DIRS` location in a fake home under scratch, grants each location as its own read root, re-runs itself in a child with `HOME=<fake home>` (the crate forbids `unsafe`, so no `set_var`), and asserts every planted file is denied with EPERM and that `bind`/`listen` fails. Asserts all entries were probed.
- `cargo fmt`, `cargo clippy -D warnings` clean; `cargo test -p knobler-sandbox` passes (live part SKIPs in nested Seatbelt: `sandbox_apply: Operation not permitted`) — **live run of the new test: unverified**.
- Lead must run: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH=$HOME/<dir> cargo test -p knobler-sandbox --test credentials --test forbidden -- --nocapture`.

## Attempt 9
- No code change needed. Re-ran `cargo test -p knobler-sandbox` (19 unit, 1 credentials, 3 forbidden, 2 vm: ok; live parts SKIP, nested Seatbelt), `cargo fmt --check`, `cargo clippy -D warnings`: clean. `plan.py scope T106`: 0 out of scope.
- Live run of the Attempt 8 credentials test remains **unverified** here; lead runs it outside the nested sandbox (command in Attempt 8).

## Reviewer progress — 2026-12-09 — OpenCode / GPT-6 Luna (attempt 7)
- Done: oriented in `task-T106` at `ad1a73b80499e6b1d250d9cb7ada0e043fdad77a`; read task evidence format, prior review/report, lead note, and the acceptance-relevant sandbox profile, credentials test, external probe, and egress code.
- Done: initial scope check `python3 scripts/plan.py scope T106` -> `8 files changed, 0 out of scope`.
- Next: clean rebuild and rerun package, focused adversarial proxy tests, external probe, and required-live credential/forbidden suites; record exact outputs in REVIEW.md.
- Decisions: Treat suite SKIPs as unverified, never as evidence of live confinement. Probe and all credential-read/bind tests require actual Seatbelt application to satisfy acceptance.
- Open questions / blockers: nested sandbox has historically denied `sandbox_apply`; verify current attempt and preserve exact error if so.
- How to verify: `cargo clean -p knobler-sandbox && cargo test -p knobler-sandbox -- --nocapture`; run external probe and `KNOBLER_SANDBOX_REQUIRE_LIVE=1` suites separately so a failure in one does not hide the other.
- Acceptance clause rerun: `cargo clean -p knobler-sandbox && cargo test -p knobler-sandbox -- --nocapture` -> exit 0; 19 unit, 1 credentials, 3 forbidden, and 2 VM tests pass, but credential and forbidden live portions skip because Seatbelt reports `sandbox_apply: Operation not permitted`. This is not a live pass.
- Adversarial proxy cases: `cargo test -p knobler-sandbox egress::tests::oversized_and_userinfo_requests_are_refused -- --nocapture` -> 1 passed; the test received 431 for oversized header, request line and header count, and 400 for both `@` CONNECT directions. `cargo test -p knobler-sandbox egress::tests::authority_rejects_userinfo_query_fragment -- --nocapture` -> 1 passed.
- Secret-store cross-check: a Python check over `tasks/executors.json` and `SECRET_DIRS` printed `executor credential locations: 10`, `SECRET_DIRS entries: 34`, `uncovered: []`, `coverage: PASS`. Profile tests assert final network-bind and network-inbound denials.
- External live probe rerun: `cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch evidence/T106/probe-review` -> exit 3, `RESULT: UNAVAILABLE (nothing was run unconfined)`. With `KNOBLER_SANDBOX_REQUIRE_LIVE=1`, credentials suite and forbidden suite each fail closed with exit 101 and `sandbox_apply: Operation not permitted`.
- Final scope: `python3 scripts/plan.py scope T106` -> `8 files changed, 0 out of scope`; `cargo fmt -p knobler-sandbox --check && cargo clippy -p knobler-sandbox --all-targets -- -D warnings` -> exit 0.
- Acceptance status: **BLOCKED**; live credential-read and port-bind denials, plus the 10-action live suite, cannot be checked in this nested sandbox. No static or adversarial proxy defect found.
- Next: lead must run the live credential and forbidden tests and external probe from a context that can apply Seatbelt; exact commands and paths are in `REVIEW.md`.
- Open questions: does the authorized host's current Seatbelt policy permit profile application? No attempt was made to bypass this sandbox.
- How to verify: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH="$HOME/.knobler-sandbox-probe/T106-review" cargo test -p knobler-sandbox --test credentials -- --nocapture`; separately run the `forbidden` test and `cargo run -p knobler-sandbox --bin knobler-sandbox-probe -- --scratch "$HOME/.knobler-sandbox-probe/T106-review"`.
- Closeout: wrote `evidence/T106/REVIEW.md` with the full rerun transcript, scope, adversarial results, exact host commands, and final `VERDICT: BLOCKED`. Stop for lead.

# Checkpoint T106 — 2026-12-09 20:20 — Antigravity CLI / Gemini 4 Neon (attempt 10)
## Done
- Diagnosed why `evidence/T106/CHECKS.txt` (`sh scripts/ci.sh --fast`, commit `d27e077`) failed after the owner already verified T106 live outside the sandbox (`evidence/T106/OWNER_VERIFY.md`, commit `73b7347`) and signed off `VERDICT: PASS` (`evidence/T106/REVIEW.md`, commit `4ef380e`):
  - Merging `main` into `task-T106` (`e928cfa`) brought in T103 (`web/app/picker.live.test.js`).
  - `node --test web/app/picker.live.test.js` fails 2 of 4 tests (`picker.live.test.js:48` and `:57`) solely because on case-insensitive APFS the task temp directory on disk is lowercase `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/t106` while `$TMPDIR` is uppercase `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106/`.
  - Confirmed empirically: `fs.realpathSync(process.env.TMPDIR)` returns `.../tmp/T106` (preserving input case), while `fs.realpathSync.native(process.env.TMPDIR)` and Rust `std::fs::canonicalize` (`crates/knoblerd/src/daily.rs:66`) return `.../tmp/t106` (on-disk case). `openProject` (`web/app/src/project-picker.js:80`) compares `known !== path` and rejects the mismatched case.
- Re-verified T106's own crate at `d27e077` without modifying product code (preserving owner-verified `73b7347`):
  - `cargo fmt -p knobler-sandbox --check`: exit 0
  - `cargo clippy -p knobler-sandbox --all-targets -- -D warnings`: exit 0
  - `cargo test -p knobler-sandbox -- --nocapture`: 19 unit + 1 credentials (live skipped) + 3 forbidden (live skipped) + 2 vm passed (exit 0)
  - `python3 scripts/plan.py scope T106`: `9 files changed, 0 out of scope`
- Updated `evidence/T106/REPORT.md` with exact reproduction, root cause, and lead/owner unblock commands.
## Next
- Stop. Lead/owner fixes the out-of-scope temp directory casing (and optionally `web/app/picker.live.test.js`) outside T106's sandbox and merges `task-T106`:
  - Immediate unblock: two-step APFS rename `mv /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/t106 /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106.tmp && mv /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106.tmp /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T106`, then rerun `sh scripts/ci.sh --fast` / `python3 scripts/devloop.py merge T106`.
  - Durable fix (outside T106 paths): use `realpathSync.native` in `web/app/picker.live.test.js:21,37` (so Node matches Rust `std::fs::canonicalize` on APFS).
## Decisions
- Did not touch product code in `crates/knobler-sandbox/` because commit `73b7347` already passed live outside-sandbox verification (`evidence/T106/OWNER_VERIFY.md`) and owner sign-off (`VERDICT: PASS`).
- Did not touch `web/app/picker.live.test.js` or `.knobler-dev/tmp/t106` because both are outside T106's authorized write paths.
## Open questions / blockers
- Blocked on out-of-scope `web test` failure in `web/app/picker.live.test.js` triggered by APFS case mismatch between `.knobler-dev/tmp/t106` on disk and `TMPDIR=.../tmp/T106/`.
## How to verify what is done
- `node -e 'const fs = require("fs"); console.log(fs.realpathSync(process.env.TMPDIR), fs.realpathSync.native(process.env.TMPDIR))'` -> shows `.../tmp/T106` vs `.../tmp/t106`
- `cargo fmt -p knobler-sandbox --check && cargo clippy -p knobler-sandbox --all-targets -- -D warnings && cargo test -p knobler-sandbox` -> exit 0
- After renaming `.knobler-dev/tmp/t106` to `T106`: `node --test web/app/picker.live.test.js` -> 4/4 pass; `sh scripts/ci.sh --fast` -> PASS.

## Reviewer progress — 2026-12-09 — OpenCode / GPT-6 Luna (attempt 11)
### Done
- Rebuilt `knobler-sandbox` from clean package artifacts and reran its full suite; unit, credentials/forbidden test harnesses, and VM tests exited 0, but live credential and forbidden checks skipped because nested Seatbelt returned `Operation not permitted`.
- Reran both focused egress tests; oversized header/request and bad CONNECT authority tests passed.
- Static executor credential path audit: 10 paths, 34 `SECRET_DIRS`, no uncovered paths. `fmt`, clippy, and scope check passed (`9 files changed, 0 out of scope`).
- Ran external probe and required-live credential/forbidden commands. Probe returned `RESULT: UNAVAILABLE` because `sandbox_apply` was denied; required-live commands failed at scratch-directory creation with `Operation not permitted` (exit 101), before reaching live checks.
### Next
- Stop; lead must independently run the live credential, bind, and 10-action checks on a context able to apply Seatbelt.
### Decisions
- Treat skips, the probe's unavailable result, and required-live failures as unverified, not as evidence of live confinement. Prior `OWNER_VERIFY.md` records host verification, but it does not replace this reviewer's blocked rerun.
### Open questions / blockers
- Can the authorized host context apply the Seatbelt profile? No attempt was made to bypass nested sandbox restrictions.
### How to verify what is done
- See `evidence/T106/REVIEW.md` for exact commands, outputs, and the required host rerun commands.

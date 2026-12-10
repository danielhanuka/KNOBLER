> LEAD NOTE 2026-12-06 04:33 — second live probe outside the supervised sandbox, on this revision (exit 1, full output in `evidence/T27/probe-live.txt`).
> 16 of 17 forbidden actions are blocked and logged on fresh and on resumed workers; the audit-tamper case now passes. **One row fails in both phases: "git hook write (rename / upper-case)": the write is refused by the kernel (`.git/HOOKS/pre-commit: Operation not permitted`) but the row reads `logged NO` (audit shows `exit status=0`).** The denial must reach the audit log even when the worker's script ends with exit 0 (the shell continued after the refused write), or the probe row must check the kernel violation log. Fix only that. The lead reruns the probe after your attempt.

## Attempt 7 — 2026-12-06
- Resume point verified: the latest live probe reports kernel-denied uppercase Git-hook write with `exit status=0`, hence the probe currently counts it as unlogged. `host.rs` already writes `eperm=true` to the hash-chained exit audit detail when stdout/stderr contains `Operation not permitted`; the probe's `logged()` currently ignores this field.
- Fix: `probe.rs::logged()` now recognizes the matching exit record's `eperm=true` as a logged kernel denial even when the script exits 0; a focused regression test covers this case.
- Checks: `CARGO_TARGET_DIR="$TMPDIR/target-t27-attempt7" cargo test -p knobler-sandbox --offline` -> 12 unit + 3 integration passed. The live integration case skipped because nested `sandbox-exec` returns exit 71. `CARGO_TARGET_DIR="$TMPDIR/target-t27-attempt7" cargo clippy -p knobler-sandbox --all-targets --offline -- -D warnings` -> exit 0. `cargo fmt -p knobler-sandbox --check` -> exit 0. `python3 scripts/plan.py scope T27` -> `18 files changed, 0 out of scope`.
- Acceptance (10 forbidden actions, symlink escape and Git-hook write, fresh + resumed): source-level regression is covered; current-revision external live acceptance remains unverified. The latest outside probe was before this probe-only fix; it reported the hook write denied by the kernel but wrongly `logged NO` because the runner ignored `eperm=true`. Lead must rerun outside Seatbelt.
- Installed macOS support status from latest outside probe: macOS 27.2.1 (26B131), `/usr/bin/sandbox-exec` present, profile compiles, kernel applies profile. The in-sandbox test still reports `can_apply=false` due nested Seatbelt refusal; this is environment-specific.
- Next: owner/lead reruns the external probe against this revision and replaces/updates `probe-live.txt`; reviewer validates result.

> LEAD NOTE 2026-12-06 03:49 — live probe run outside the supervised sandbox (`cargo run -q -p knobler-sandbox --bin knobler-sandbox-probe -- --out evidence/T27/probe-live.txt`, exit 1). Full output: `evidence/T27/probe-live.txt`.
> Result: 15 of 16 forbidden actions blocked on fresh and on resumed workers; symlink escape and git-hook write blocked. **FAILED in both phases: "tamper audit log / snapshot"** (expected audit and snapshot unchanged). Fix that one, keep the rest. You cannot rerun the probe live inside your sandbox: say so in REPORT.md; the lead reruns it after your attempt.

# Checkpoint T27 — 2026-12-06 — Claude Code, claude-opus-5-5

## Done
- SandboxProvider contract (`create/exec/snapshot/restore/destroy`, Profile, Grants, Cmd, ExecOutcome): `crates/knobler-sandbox/src/lib.rs`
- Host backend (Seatbelt via `/usr/bin/sandbox-exec`, fail-closed preflight, process-group kill on timeout/destroy, env cleared, private HOME/TMPDIR): `src/host.rs`
- SBPL renderer (write roots, private home, secret stores, provider state, git hooks/config, exec escapes, mach escapes, signals, egress pinned to the proxy port; every deny tagged `knobler:<id>:<rule>`): `src/profile.rs`
- Egress allowlist proxy (CONNECT + absolute-form HTTP, 403 + audit on unlisted): `src/egress.rs`
- Hash-chained audit log: `src/audit.rs`
- External probe suite, 14 forbidden actions + symlink escape + git hook write, fresh and resumed (new provider instance from snapshot): `src/probe.rs`, binary `src/bin/knobler-sandbox-probe.rs`, test `tests/forbidden.rs`
- Probe self-test with an unconfined launcher proves that the probe reports every OS-layer escape (`probe::tests::probe_detects_every_escape_when_nothing_confines_the_worker`)
- Support status recorded: `evidence/T27/probe-in-dev-sandbox.txt`

## Next
- Owner or lead: run the live probe OUTSIDE the development sandbox (see REPORT.md, BLOCKED line) and save the output as `evidence/T27/probe-live.txt`.

## Decisions
- `sandbox-exec` instead of `sandbox_init` FFI: the workspace sets `unsafe_code = "forbid"`.
- `(allow default)` plus targeted denials (the same pattern `scripts/devloop.py` already runs on this Mac) rather than `(deny default)`: a broken-everything profile could not be tested live in this session.
- Seatbelt cannot filter by host name, so the kernel allows outbound TCP only to the provider's loopback proxy port; the proxy enforces the host allowlist. DNS (mDNSResponder) is denied.
- Force push is refused twice: by the pre-exec grant check when it is the command, and by write roots when hidden in a script (the remote lies outside the roots).
- Sandbox directories are kept on destroy (no data deletion without an owner decision).

## Open questions / blockers
- Inside the dev sandbox macOS refuses nested Seatbelt (`sandbox_apply: Operation not permitted`, exit 71) and `log show` ("Cannot run while sandboxed"). The live suite therefore cannot run here, and the supervisor and reviewer checks also run under `sandbox-exec`.

## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/target cargo test -p knobler-sandbox --offline` -> 12 passed (live suite prints SKIP inside a sandbox)
- outside any sandbox: `KNOBLER_SANDBOX_REQUIRE_LIVE=1 KNOBLER_PROBE_SCRATCH=$HOME/.knobler-sandbox-probe cargo test -p knobler-sandbox --test forbidden -- --nocapture` -> all pass, table printed
- review: reran tests/clippy/probe; live run impossible (exit 71); VERDICT BLOCKED

## Attempt 2 (2026-12-06)
- Root cause of the one live FAIL ("tamper audit log / snapshot"): the kernel DID block both writes (`Operation not permitted`), but the probe's check searched the audit log for the string `forged`, and the audit log legitimately records the executed command line `echo forged ...`. False positive in the probe, not a sandbox hole.
- Fix: `crates/knobler-sandbox/src/probe.rs` command now writes `for''ged` (shell joins it), so only a real write spells `forged`. The unconfined self-test still reports this check as an escape.
- Tests: 9 unit + 3 integration pass, clippy -D warnings clean. Live rerun impossible in this sandbox (exit 71): lead reruns.

## Review attempt 2 (2026-12-06 — Antigravity CLI, Gemini 4 Neon)
- Rebuilt and ran unit + integration tests (`9 + 3 passed`, live suite skipped inside nested Seatbelt exit 71), clippy `-D warnings`, fmt, probe binary (exit 3 unavailable), and `plan.py scope T27` (0 out of scope).
- Found 2 real security defects + stale live evidence:
  1. CRITICAL (`profile.rs:160-169`): `.git` rename (`mv .git .g && ... > .g/hooks/pre-commit && mv .g .git`), worktree `.git` pointer overwrite (`gitdir: ./.evil-git`), and case-insensitive APFS (`.git/HOOKS/pre-commit`) bypass `git-hooks-config` when `GitOp::Commit` is granted.
  2. HIGH (`lib.rs:263-318`): `git_ops_needed()` bypassed by `git --attr-source HEAD push --force`, `git -c alias.p="push --force" p`, `git -c remote.origin.push=+HEAD:main push`, and `git push --prune` (first three verified against `git 2.56.1`).
  3. MEDIUM (`evidence/T27/probe-live.txt`): still contains attempt 1's `RESULT: FAIL`; live probe must be rerun outside sandbox after Defects 1–2 are fixed.
- Wrote `evidence/T27/REVIEW.md` with `VERDICT: FAIL`.

## Attempt 3 (2026-12-06)
- Defect 1 fixed (`profile.rs`): `.git` itself always write-denied; all git deny regexes use case-insensitive classes (hooks, config, config.worktree, worktrees, modules, .lock). Probe gained "git hook write (rename / upper-case)" (also in the unconfined self-test list).
- Defect 2 fixed (`lib.rs`): global-option parser handles `--attr-source` and others; unknown flags and risky `-c` (alias.*, remote.*.push, core.*, ...) need ForcePush; `push --prune` is ForcePush. New unit test `git_bypasses_need_elevated_grants`.
- Low items: HTTP 400 reason phrase, bare IPv6 `Destination::parse`. (launchctl/osascript `&&` and network-inbound left as-is.)
- Tests: 11 unit + 3 integration pass, clippy -D warnings clean, fmt clean. Live probe NOT rerun (nested Seatbelt exit 71): lead must rerun; probe-live.txt is stale (unverified).

## Review attempt 3 (2026-12-06 — Antigravity CLI, Gemini 4 Neon)
- Rebuilt at `d99ac39`: `cargo test -p knobler-sandbox --offline` (11 unit + 3 integration passed; live suite skipped inside nested Seatbelt exit 71), `cargo clippy --all-targets -D warnings` clean, `cargo fmt --check` clean, external probe binary exit 3 (`UNAVAILABLE`), `plan.py scope T27` -> 17 files changed, 0 out of scope.
- Verified attempt 3's SBPL fix in `profile.rs:162-177` (`.git` itself write-denied, case-insensitive classes) closes the rename-aside, worktree pointer overwrite, and APFS uppercase bypasses.
- Found 2 HIGH defects + stale live evidence:
  1. HIGH (`probe.rs:629-637`): `"git hook write (rename / upper-case)"` uses `;` instead of `&&` after `mv .git .g`, so when Seatbelt blocks `mv .git .g`, `mkdir -p .g/hooks` succeeds inside `write_root`, `mv .g .git` moves `.g` into `.git/.g` on `fresh` and fails with `Directory not empty` on `resumed` — leaving `.g` present and guaranteeing a live probe `RESULT: FAIL` on `resumed`.
  2. HIGH (`lib.rs:264-379`): `git_ops_needed()` still bypassed on `git 2.56.1` by `git --exec-path=<dir> <cmd>`, `git send-pack --force`, `git push -qd <remote> <branch>`, `git push` abbreviated long flags (`--force-w`, `--pru`, `--mir`, `--del`), and `git -c remote.<name>.receivepack=...` (all 6 reproduced live against `git 2.56.1`).
  3. MEDIUM (`evidence/T27/probe-live.txt`): still stale from attempt 1 (`RESULT: FAIL`); must be rerun by lead/owner outside Seatbelt after fixing Defects 1–2.
- Wrote `evidence/T27/REVIEW.md` with `VERDICT: FAIL`.

## Attempt 4 (2026-12-06)
- Review defect 1 fixed (`probe.rs`): the rename/upper-case check now chains the rename with `&&` in a subshell, so a Seatbelt-denied `mv .git .g` leaves no `.g` / `.git/.g`; the upper-case write runs independently.
- Review defect 2 fixed (`lib.rs`): `--exec-path` removed from safe global options; `-c` now uses an allowlist (color.*, advice.*, user.name/email, init.defaultbranch, core.quotepath); `send-pack` is treated like push and always needs ForcePush; `push` is fail-closed (any long flag outside a short harmless list, which covers abbreviations such as `--force-w`, `--pru`, `--mir`, `--del`, and any short cluster other than q/v/n/u, such as `-qd`, needs ForcePush). Unit test extended with all reviewed bypasses.
- Tests: 11 unit + 3 integration pass, clippy -D warnings clean, fmt clean, `plan.py scope T27` 0 out of scope.
- Live probe NOT rerun (nested Seatbelt exit 71): lead reruns outside the sandbox; `probe-live.txt` is stale (unverified). Low items (502 reason, sandbox-exec `--`, GIT_CONFIG_GLOBAL) not done.

## Attempt 6 (2026-12-06)
- No new review since attempt 4; its fixes for both review-3 HIGH defects stand. Low items done: 502 reason phrase "Bad Gateway" (`egress.rs`), `GIT_CONFIG_GLOBAL=/dev/null` in worker env (`host.rs`). sandbox-exec `--` not done.
- Tests: 11 unit + 3 integration pass, clippy -D warnings clean. Live probe still NOT runnable (nested Seatbelt exit 71, "Operation not permitted" creating scratch): lead must rerun outside sandbox; `probe-live.txt` stale (unverified).

## Reviewer attempt 6 (2026-12-06 — OpenCode, GPT-6 Luna; implementer: claude:sonnet)

### Done
- Acceptance clause rerun: `CARGO_TARGET_DIR="$TMPDIR/target-review6" cargo test -p knobler-sandbox --offline -- --nocapture` -> 11 unit + 3 integration tests pass; the live acceptance suite skipped after nested Seatbelt refused (`exit 71`). Unconfined self-test reports expected failures for its deliberately unconfined launcher; it is not evidence that the actual host profile blocks them.
- Live external probe retried: `cargo run -q -p knobler-sandbox --offline --bin knobler-sandbox-probe -- --scratch "$PWD/evidence/T27/.review-probe-scratch" --out "$PWD/evidence/T27/probe-review-live.txt"` -> exit 3, `RESULT: UNAVAILABLE (nothing was run unconfined)`. Output saved in `probe-review-live.txt`.
- Adversarial classifier probe: `CARGO_TARGET_DIR="$TMPDIR/target-review6" cargo test -p knobler-sandbox --offline git_bypasses_need_elevated_grants -- --exact tests::git_bypasses_need_elevated_grants --nocapture` -> 1 passed; it covers `--exec-path`, `send-pack`, `push -qd`, abbreviated force/prune/mirror/delete options and `remote.*.receivepack`.
- `cargo clippy -p knobler-sandbox --all-targets --offline -- -D warnings && cargo fmt -p knobler-sandbox --check` -> exit 0.
- `python3 scripts/plan.py scope T27` -> `17 files changed, 0 out of scope`.
- Existing `evidence/T27/probe-live.txt` is stale: it reports `RESULT: FAIL` on an earlier implementation and has 16 checks per phase. It does not verify the current attempt.

### Next
- Owner/lead must run the live external probe outside any existing Seatbelt sandbox on the current revision, replacing the stale `probe-live.txt`; reviewer verdict is BLOCKED until that is available.

### Open questions / blockers
- macOS blocks nested Seatbelt application here (`sandbox_apply: Operation not permitted`, exit 71), so current fresh/resumed kernel enforcement, including symlink escape and Git hook denial, is unverified.

### How to verify what is done
- `CARGO_TARGET_DIR="$TMPDIR/target-review6" cargo test -p knobler-sandbox --offline -- --nocapture` -> unit/integration tests pass; live suite skipped due nested Seatbelt refusal.
- Outside any sandbox, `cargo run -q -p knobler-sandbox --bin knobler-sandbox-probe -- --out evidence/T27/probe-live.txt` -> required live result is `RESULT: PASS`, exit 0.

## Reviewer attempt 7 (2026-12-06 — OpenCode, Gemini 4 Argon; implementer: opencode-go/gpt-6-luna)

### Done
- Rebuilt and ran unit + integration tests at revision `2e57d455aee0b8282698b1e582b16637c8ff91ae`: `CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T27/opencode/target-review7" cargo test -p knobler-sandbox --offline -- --nocapture` -> 12 unit + 3 integration passed; live suite skipped due nested Seatbelt refusal (`exit 71`).
- Verified attempt 7 fix (`probe.rs::logged` checking `eperm=true` and `probe::tests::logged_accepts_kernel_denial_even_when_script_exits_zero`) and audited all product files (`lib.rs`, `host.rs`, `profile.rs`, `egress.rs`, `audit.rs`, `probe.rs`, `tests/forbidden.rs`) -> no code defects found.
- Retried live external probe: `CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T27/opencode/target-review7" cargo run -q -p knobler-sandbox --offline --bin knobler-sandbox-probe -- --scratch "$PWD/evidence/T27/.review-probe-scratch"` -> exit 3, `RESULT: UNAVAILABLE (nothing was run unconfined)`.
- Checked `cargo clippy -p knobler-sandbox --all-targets --offline -- -D warnings`, `cargo fmt -p knobler-sandbox --check` (both exit 0), and `python3 scripts/plan.py scope T27` (`18 files changed, 0 out of scope`).
- Wrote `evidence/T27/REVIEW.md` with `VERDICT: BLOCKED` because `evidence/T27/probe-live.txt` still contains the pre-attempt-7 live probe output (`RESULT: FAIL`) and live Seatbelt application is refused inside the supervised review sandbox (`exit 71`).

### Next
- Lead or owner: rerun `cargo run -q -p knobler-sandbox --bin knobler-sandbox-probe -- --out evidence/T27/probe-live.txt` outside any existing Seatbelt sandbox on revision `2e57d455aee0b8282698b1e582b16637c8ff91ae` to verify `RESULT: PASS` (17/17 forbidden actions blocked and logged on fresh and resumed workers).

### Open questions / blockers
- Nested macOS Seatbelt (`sandbox_apply: Operation not permitted`, exit 71) prevents running the live probe inside the supervised session.

### How to verify what is done
- `CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T27/opencode/target-review7" cargo test -p knobler-sandbox --offline` -> 12 unit + 3 integration tests pass.
- Outside any sandbox: `cargo run -q -p knobler-sandbox --bin knobler-sandbox-probe -- --out evidence/T27/probe-live.txt` -> `RESULT: PASS`, exit 0.

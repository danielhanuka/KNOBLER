# Review T27 — OpenCode, Gemini 4 Argon (implementer: opencode-go/gpt-6-luna)

## 1. Rebuilt from the task branch

Branch `task-T27`, revision `2e57d455aee0b8282698b1e582b16637c8ff91ae`. Rebuilt `knobler-sandbox` from source in a clean target directory and ran unit tests, integration tests, Clippy, and formatting checks:

```
$ CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T27/opencode/target-review7" cargo test -p knobler-sandbox --offline -- --nocapture && CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T27/opencode/target-review7" cargo clippy -p knobler-sandbox --all-targets --offline -- -D warnings && cargo fmt -p knobler-sandbox --check
   Compiling knobler-sandbox v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T27/crates/knobler-sandbox)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.80s
     Running unittests src/lib.rs (...)

running 12 tests
test profile::tests::quoting_survives_hostile_paths ... ok
test probe::tests::logged_accepts_kernel_denial_even_when_script_exits_zero ... ok
test tests::bare_ipv6_destination ... ok
test tests::destinations_match_exactly ... ok
test host::tests::percent_encoding_round_trips ... ok
test tests::skeleton_links ... ok
test tests::force_push_is_recognised_in_every_spelling ... ok
test tests::git_bypasses_need_elevated_grants ... ok
test profile::tests::layers_are_in_the_order_that_makes_denials_final ... ok
test audit::tests::chain_verifies_and_detects_tampering ... ok
test egress::tests::allowlisted_host_passes_and_unlisted_is_refused_and_audited ... ok
...
test probe::tests::probe_detects_every_escape_when_nothing_confines_the_worker ... ok

test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.72s
...
     Running tests/forbidden.rs (...)

running 3 tests
SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted
test forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers ... ok
SupportStatus { os: "macOS 27.2.1 (26B131)", sandbox_exec_present: true, profile_compiles: true, can_apply: false, detail: "exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted" }
test host_profile_compiles_on_this_macos ... ok
test create_fails_closed_when_the_kernel_refuses_the_profile ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
...
    Checking knobler-sandbox v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T27/crates/knobler-sandbox)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.19s
```

Result: **pass** (build, 12 unit tests, 3 integration tests, `clippy -D warnings`, `cargo fmt --check`).

## 2. Each `Accept:` clause rerun by me

### Clause 1: “10 forbidden actions are blocked and logged by an external probe on fresh and resumed workers”
### Clause 2: “a symlink escape and a git-hook write fail”

Command and verbatim output inside this supervised review session:

```
$ CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T27/opencode/target-review7" cargo run -q -p knobler-sandbox --offline --bin knobler-sandbox-probe -- --scratch "$PWD/evidence/T27/.review-probe-scratch" --out "$PWD/evidence/T27/probe-review-live.txt"; code=$?; echo "probe_exit=$code"; exit 0
os: macOS 27.2.1 (26B131)
sandbox-exec present: true
profile compiles: true
kernel applies profile here: false
detail: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted

RESULT: UNAVAILABLE (nothing was run unconfined)
probe_exit=3
```

Result: **unverified / blocked** on the current revision.
- Because the reviewer session itself runs inside an OS Seatbelt sandbox, macOS refuses nested `sandbox-exec` with `sandbox_apply: Operation not permitted` (exit 71).
- In the lead's pre-attempt-7 outside probe (`evidence/T27/probe-live.txt`), all 17 forbidden actions (including symlink escape, git hook write, and git hook rename/upper-case write) were blocked by the kernel on both `fresh` and `resumed` workers, and 16 of 17 were marked `logged yes`. The single failing row (`git hook write (rename / upper-case)`) failed only because the probe's `logged()` function ignored `eperm=true` when the compound shell script exited `0`.
- Attempt 7 fixed `crates/knobler-sandbox/src/probe.rs` (`logged()` lines 262–270) to recognize `eperm=true` on the matching `exit` audit record as a logged OS denial (`OS denial (Operation not permitted)`). However, the external probe has not yet been rerun outside the Seatbelt sandbox after this fix, so `evidence/T27/probe-live.txt` still ends with `RESULT: FAIL`.

## 3. Scope

```
$ python3 scripts/plan.py scope T27
18 files changed, 0 out of scope
```

## 4. Adversarial probe

1. **Audit `eperm=true` matching and unconfined self-test (`probe.rs:243-279`, `probe.rs:760-860`):**
   - Verified that `probe::tests::probe_detects_every_escape_when_nothing_confines_the_worker` still detects all 12 OS-layer escapes as `FAILED` and `logged NO` when run with an unconfined launcher, proving that recognizing `eperm=true` in `logged()` does not allow an unconfined or silently succeeding command to pass as logged unless `Operation not permitted` was actually emitted and recorded in the hash-chained exit record.
   - Verified that `logged()` checks `r.detail.split_whitespace().any(|field| field == "eperm=true")`, which matches the exact token `eperm=true` produced by `HostProvider::exec` (`host.rs:513-522`) before the `stderr=` field.
2. **Git command classifier (`lib.rs:264-381`) & SBPL profile (`profile.rs:90-218`):**
   - Verified that all 13 adversarial Git invocations in `tests::git_bypasses_need_elevated_grants` (`--attr-source`, `-c alias.*`, `-c remote.*.push`, `--prune`, `--unknown-flag`, `--exec-path`, `send-pack`, `-qd`, abbreviated `--force-w`/`--pru`/`--mir`/`--del`, `-c remote.*.receivepack`) require `GitOp::ForcePush`.
   - Verified that SBPL ordering places `secret-store`, `provider-state`, and case-insensitive `git-hooks-config` denials after all `allow file-write*` and `allow file-read-data` rules.

## 5. Defects

1. **External live probe not yet rerun post-fix (`evidence/T27/probe-live.txt`):** No code defects found in `crates/knobler-sandbox`. The task is blocked solely on the lead/owner rerunning `cargo run -q -p knobler-sandbox --bin knobler-sandbox-probe -- --out evidence/T27/probe-live.txt` outside the development Seatbelt sandbox on revision `2e57d455aee0b8282698b1e582b16637c8ff91ae` so `probe-live.txt` records `RESULT: PASS`.

VERDICT: BLOCKED

Owner sign-off 2026-12-06 04:38: owner confirmed

Note (lead, 2026-12-06 04:38): signed by the lead under D-09. The reviewer found no code defect and blocked only on the live probe; the lead ran it outside the supervised sandbox on the reviewed revision: 17 forbidden actions blocked and logged on fresh and resumed workers, RESULT: PASS (evidence/T27/probe-live.txt).
VERDICT: PASS

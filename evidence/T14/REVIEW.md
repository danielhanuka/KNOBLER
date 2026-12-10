# Review T14 — Grok 4.7 (implementer: claude:sonnet)

Environment: Apple arm64, macOS 27.2.1 (26B131); `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`. Rebuilt at `15fdec9906a8342b30b9a026d892c0a91f37293a` on `task-T14`. `CARGO_TARGET_DIR` was `${TMPDIR:-/tmp}/knobler-t14-review7-target`.

1. Rebuilt from the task branch at `15fdec9906a8342b30b9a026d892c0a91f37293a`:
   - Command: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t14-review7-target" cargo test -p knobler-manager -- --nocapture`
   - Observed output (deciding lines):
     ```text
     Compiling knobler-manager v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T14/crates/knobler-manager)
     Finished `test` profile [unoptimized + debuginfo] target(s) in 1.15s
     running 1 test
     test sha256::tests::known_vectors ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     running 22 tests
     test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     running 0 tests
     test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     ```
   - Result: build and package tests pass. `cargo clippy -p knobler-manager --all-targets -- -D warnings` finished with no warnings. `cargo fmt -p knobler-manager --check` exited 0.

2. Each `Accept:` clause rerun by me:
   - Task Accept and ORC-01: the owner sees the exact plan revision before dispatch; the worktree is unchanged until approval.
     - Command: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t14-review7-target" cargo test -p knobler-manager orc01_owner_sees_exact_revision_and_worktree_is_unchanged_until_approval -- --exact --nocapture`
     - Verbatim deciding output:
       ```text
       running 1 test
       test orc01_owner_sees_exact_revision_and_worktree_is_unchanged_until_approval ... ok
       test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 21 filtered out; finished in 0.00s
       ```
     - Result: **pass**. `present()` records the current revision; `approve` returns `NotPresented` until that call; `dispatch` returns `NotApproved` until approval of that revision and digest. Confirmed again by the independent probe in section 4. The manager sources contain no filesystem or process API. `git status --porcelain` was the same before and after the probe's propose, present, approve, and dispatch calls (` M evidence/T14/CHECKPOINT.md` only, from this review).
   - ORC-02: Selected model is the one recorded as executor; ineligible adapters are not offered.
     - Command: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t14-review7-target" cargo test -p knobler-manager orc02_selected_model_is_recorded_and_ineligible_adapters_are_not_offered -- --exact --nocapture`
     - Verbatim deciding output:
       ```text
       running 1 test
       test orc02_selected_model_is_recorded_and_ineligible_adapters_are_not_offered ... ok
       test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 21 filtered out; finished in 0.00s
       ```
     - Result: **pass**. The probe offered only `claude` and `codex`. `router` (metered), `mystery` (unknown), `bare` (included, empty evidence), and `nodate` (included, empty `evidence_at`) each returned `SelectError::Ineligible`. Dispatch recorded `claude:sonnet` when that model was selected. `SimProvider::new(Scenario::Success, 1).capabilities()` passed the zero-cost gate, and selecting `sim` recorded `sim:default`.
   - ORC-09: Every plan shows the critique; a seeded deviation triggers re-planning instead of pushing on.
     - Commands, each with `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t14-review7-target" cargo test -p knobler-manager <name> -- --exact --nocapture`:
       `orc09_critic_must_be_a_different_family`,
       `orc09_every_plan_shows_the_critique_and_a_weak_plan_is_revised`,
       `orc09_seeded_deviation_triggers_replanning_not_pushing_on`.
     - Verbatim deciding output from each invocation: `test <name> ... ok` and `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 21 filtered out; finished in 0.00s`.
     - Result: **pass**. Same-family and case-insensitive family pairs are refused at `Manager::new`. A forged critique (`plan_digest` and family not bound to the critic) returns `CritiqueInvalid` and stores nothing. A vacuous plan stays `Verdict::Reject` and `approve` returns `CritiqueRejected`. A seeded deviation supersedes the approved revision, requires a new `present` and `approve`, and a replan that fails `NonZeroBudget(500)` leaves dispatch at `NotApproved`.

3. Scope: `python3 scripts/plan.py scope T14`
   - Output: `16 files changed, 0 out of scope`
   - Result: pass. Supervisor `evidence/T14/CHECKS.txt` records `ci: PASS in 52s (--fast)` and `CHECKS: PASS`. I did not rerun the full workspace `scripts/ci.sh`; that supervisor run is the workspace result, and the package rebuild above is what I executed.

4. Adversarial probe: independent program compiled against this worktree (`/tmp/t14-review7-probe`, removed after the run). It exited 0 with `PROBE_FAILURES 0`.
   - Approval without `present()`: `approve` returned `Err(NotPresented)` and `dispatch` returned `Err(NotApproved)`. This is the attempt-6 bypass; it is closed (`manager.rs` sets `Proposal.presented` only in `present`, and `approve` rejects a current revision that was not presented).
   - After a successful approval, a second `propose` and a seeded `report_deviation` both produced a new revision with `presented == false`. Approving the new digest returned `NotPresented`. Dispatch returned `NotApproved`. Approving the old revision returned `Stale`.
   - A planner whose second draft sets `usd_cents` to 500: `report_deviation` returned `Err(Plan(NonZeroBudget(500)))` and `dispatch` returned `NotApproved`.
   - Boundary strings rejected by `Plan::validate`: `work/../../etc/passwd`, `work/./secret`, `work/foo/../../../etc/passwd`, `work/sub/deep/secret` under `work/*`, `workspace/secret` under `work`, `/etc/passwd`, a NUL path, `*` as a boundary, and `work` under `work/**`. `work/**` still accepts `work/ok/file`.
   - The old 1-element versus 11-element list framing pair produced different digests. `Plan::digest` for that canonical form matched `shasum -a 256` (`fd549276096c1f917d7264e030b03e2572c6be7db4bfdab4c81e55bff8eada54`).
   - A goal and an acceptance command both named `touch /tmp/t14-review7-pwned-should-not-exist`. After propose, present, approve, and dispatch, that file was absent (`ls: No such file or directory`). The command text was present in the owner string.
   - Owner text for a Hebrew goal contained the revision, digest, `claude:sonnet`, `work/**`, `רשת: חסומה` (and `רשת: מותרת` when the planner set network), `תקציב: 0 סנט`, each step id, title, specialist, dependency, acceptance, evidence, and path, and `ביקורת (openai)`. Stored gates equaled `plan.gates()`, and dispatch carried those gates.
   - Planner-injected U+202E in a step title is copied into `present()` and `approve` still returns `Ok`. The logical digest still matches the plan. Visual reordering on a device is unverified (no client surface). Goal intake does strip bidi controls from the goal itself.
   - Hebrew device checklist (rendering, caret, VoiceOver, Dynamic Type, clipboard): unverified (needs a client surface). This crate returns the logical owner string.

5. Defects: none.

VERDICT: PASS

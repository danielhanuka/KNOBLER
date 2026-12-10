# Report T81

BLOCKED: T81's own work and acceptance pass, but `sh scripts/ci.sh --fast` fails in `knobler-policy` (`real_project_corpus_false_positive_rate_reported`), outside T81's write paths and also failing with current `main` underneath. The lead must fix it on `main` (Requests, section 6), then rerun T81's checks. Another implementer attempt on T81 cannot clear it.

## Attempt 3 (Claude Code, claude-sonnet-5-5, 2026-12-06)

Sections 1-7 below are attempt 1's report (OpenCode / Kimi), updated where attempt 3 changed something. Attempt 3 outputs are here.

### Fix: two gaps in the owner-approval guard

`guard.rs` did not require owner approval for a proposal touching the root `evals/` fixtures (it could rewrite the holdout set that judges it) or the planned quota ledger `crates/knobler-manager/src/quota/**`. Now `evals/**`, `crates/knobler-learn/tests/evals*` and `quota`/`quotas` path tokens are sensitive. The assertions were added first and failed:

```text
assertion failed: proposal_requires_owner_approval([path]).unwrap()
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s
```

### Reruns after the fix (in this worktree, default target directory)

`cargo test -p knobler-learn --test evals acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact -- --exact --nocapture` (covers both `Accept:` clauses: pass)

```text
ACCEPT promoted=v2-candidate holdout=2/3 -> 3/3; golden=2/2 -> 2/2
ACCEPT rollback restored=v1-baseline artifact_sha256=sha256:ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b previous_bytes_identical=true
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.14s
```

`cargo test -p knobler-learn`

```text
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.61s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

`cargo clippy -p knobler-learn --all-targets -- -D warnings` finished with no warnings. The rustfmt check from section 3 and `git diff --check` exited 0. `python3 scripts/plan.py scope T81`: `15 files changed, 0 out of scope`. `plan.py validate`: `96 tasks (31 done), 103 requirements, 17 agents, 0 errors`.

### The blocker

`sh scripts/ci.sh --fast` in this worktree (result: **fail**):

```text
ci: ok   cargo build (0s)
false-positive rate too high: 1.4218% of files, 0.0592/1k lines; details: [...]
error: test failed, to rerun pass `-p knobler-policy --test redact_acceptance`
ci: FAIL cargo test
ci: ok   web build (1s)
ci: ok   web test (1s)
ci: ok   plan validate (0s)
ci: FAIL in 35s (--fast)
```

`cargo test --workspace --no-fail-fast` in this worktree: `error: 1 target failed:` `-p knobler-policy --test redact_acceptance`.

The three flagged lines are secret-like test fixtures that T81 does not touch:
`crates/knobler-projects/src/tests.rs:38`, `crates/knobler-providers/tests/contract.rs:308`, `crates/knobler-store/src/tests.rs:369`. The limit is 1.0% of files.

Syncing with `main` does not clear it. In a scratch export of `main` (a60e0e7) with T81's committed files laid over it (before the guard fix):

```text
real-project corpus: files=235 lines=58143 bytes=2086549 files_with_fp=3 findings=3 fp_rate_files=1.2766% fp_per_1k_lines=0.0516
```

Pristine `main` was not run on its own; without T81's files the corpus is smaller, so its rate can only be higher (inferred). The export also failed `ten_seeded_false_success_claims_produce_zero_done` at its `git clone` step; the export is not a git repository, and that test did not fail in the worktree.

## 1. Task, branch, base and tool

- Task: T81 / LRN-02 — eval harness and rollback-safe skill lifecycle.
- Branch: `task-T81` (no commit, merge or push performed by this session).
- Base revision: `bed748cadeaf838036b395539c564c244f703f0e`.
- Implementer: OpenCode, `opencode-go/kimi-k3.1-pro` (Kimi K3.1 Pro).
- Final evidence time: 2026-12-06T02:44:34Z.

## 2. Environment actually used

- Hardware/OS: arm64 Mac, Darwin 27.2.0 (`uname -srm`: `Darwin 27.2.0 arm64`).
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)`; `cargo 1.100.1 (3acc79c0c 2026-11-05)`; `rustfmt 1.11.0-stable (20ddd01716 2026-11-25)`.
- Python: 3.12.16; Git: 2.56.1.
- Build output: `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T81/opencode/target`, the pre-approved external T81 temporary directory.
- All eval execution in tests is deterministic and offline through `ReplayAdapter`; no provider login, network call, API key or paid adapter was used.

## 3. Acceptance

### 3.1 Clause: “a skill change is promoted only after beating baseline on holdout”

Exact command:

```sh
CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T81/opencode/target cargo test -p knobler-learn --test evals acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact -- --exact --nocapture
```

Verbatim deciding output:

```text
running 1 test
ACCEPT promoted=v2-candidate holdout=2/3 -> 3/3; golden=2/2 -> 2/2
ACCEPT rollback restored=v1-baseline artifact_sha256=sha256:ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b previous_bytes_identical=true
test acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.21s
```

Result: **pass**. The test executes draft → shadow → canary → active with a fresh comparison and later independent review at each transition. Promotion follows a strict 2/3 → 3/3 holdout win and golden 2/2 non-regression. Separate integration probes prove that a holdout tie and a holdout win accompanied by golden regression both leave the baseline active.

### 3.2 Clause: “rollback drill restores the prior version”

The same exact command and verbatim output above apply. Result: **pass**.

Before the first forward transition, the test runs `SkillLifecycle::run_rollback_drill` in a newly created isolated store. That drill invokes the same public `SkillLifecycle::rollback` command used in production and verifies the restored baseline bytes. After actual promotion and a store reopen, one `SkillLifecycle::rollback` call restores `v1-baseline`, retires `v2-candidate`, and verifies exact artifact bytes plus SHA-256 `ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b`. `Store::audit_verify()` passes before and after rollback.

### Additional regression and guard verification

Full crate command:

```sh
CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T81/opencode/target cargo test -p knobler-learn
```

Verbatim suite summaries:

```text
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Clippy command:

```sh
CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T81/opencode/target cargo clippy -p knobler-learn --all-targets -- -D warnings
```

Verbatim output:

```text
    Checking knobler-learn v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T81/crates/knobler-learn)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.33s
```

Formatting/whitespace command (no output, exit 0):

```sh
rustfmt --edition 2024 --config skip_children=true --check crates/knobler-learn/src/evals/*.rs crates/knobler-learn/src/lib.rs crates/knobler-learn/tests/evals.rs && git diff --check
```

The 11 eval integration tests additionally cover: owner approval for guarded paths; independent reviewer executor/provider; stale comparison rejection; mandatory rollback drill; nonempty drill-root preservation; proposal-specific worktree and changed-artifact validation; zero invocations for metered/unknown/nonzero-cost adapters; deterministic bounded canary and inert shadow routing; active retirement and rollback; and golden/holdout separation.

Scope command output (before supervisor commit):

```text
0 files changed, 0 out of scope
```

`git status --short` lists only the T81 paths enumerated below; the reviewer should rerun scope after the supervisor records the task branch diff.

## 4. Fixture hashes (SHA-256)

```text
cc8305e44deee8cb4272ffe9eadb13fa86d08604eb6580cd2cc9b3fde495b870  evals/golden.json
f80ae2d7c740a5f22b5f2895779fb67354645bc08bfbdb1311666b789102a479  evals/holdout.json
fc82d0dea288e7c93efdbeaf6d277e283719727483c2c7882a53ec206acc1f15  evals/README.md
```

The acceptance artifact digest is domain-separated skill-content SHA-256, not a fixture-file hash:

```text
sha256:ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b  v1-baseline artifact bytes
```

## 5. Files added or changed

- Changed `crates/knobler-learn/src/lib.rs` — exports the LRN-02 `evals` module.
- Added `crates/knobler-learn/src/evals/mod.rs` — public harness/lifecycle API and module documentation.
- Added `crates/knobler-learn/src/evals/types.rs` — scores, versions, comparisons, reviews, approvals, drills and rollback receipts.
- Added `crates/knobler-learn/src/evals/corpus.rs` — strict fixture parsing, split validation and private holdout boundary.
- Added `crates/knobler-learn/src/evals/harness.rs` — zero-cost adapter gate, offline replay adapter and strict baseline comparison.
- Added `crates/knobler-learn/src/evals/guard.rs` — sensitive-path classification and unsafe-path rejection.
- Added `crates/knobler-learn/src/evals/state.rs` — journal-backed lifecycle snapshots, evidence consumption and deterministic canary routing.
- Added `crates/knobler-learn/src/evals/lifecycle.rs` — isolated proposals, eval/review/owner gates, shadow/canary/active/retire, drill and rollback commands.
- Added `crates/knobler-learn/tests/evals.rs` — acceptance and adversarial integration coverage.
- Added `evals/golden.json` — two tuning-visible golden tasks with hidden assertions.
- Added `evals/holdout.json` — three evaluator-only holdout tasks with hidden assertions.
- Added `evals/README.md` — fixture ownership, lifecycle and verification documentation.
- Added `evidence/T81/CHECKPOINT.md` — resumable implementation and acceptance trail.
- Added `evidence/T81/REPORT.md` — this final implementer report.

`crates/knobler-learn/Cargo.toml` and `src/main.rs` were not changed; no new dependency or binary was needed.

## 6. Requests

- **Lead, blocking:** on `main`, fix `crates/knobler-policy/tests/redact_acceptance.rs` or the three fixtures above (outside T81's paths). Suggested: build those fake secrets from concatenated parts so the source holds no literal match. Raising the 1% limit or padding the file count would only hide it. This probably blocks every task whose checks run the fast CI (inferred).
- No contract change, credential, paid tool or owner decision is needed.
- MEMORY: `ci.sh --fast` fails on any branch while `redact_acceptance` flags literal fake secrets in other crates' tests; assemble fake secrets from parts in fixtures.
- The initial default `cargo check -p knobler-learn` was denied at `targetRPXw00` with `Operation not permitted (os error 1)`. Builds used the pre-approved external target directory above instead.
- The first broad `rustfmt` invocation followed `lib.rs` into out-of-scope `compound/draft.rs` and was denied with `Operation not permitted`. Subsequent formatting was restricted with `--config skip_children=true`; no out-of-scope file was modified.
- MEMORY: For task-scoped Rust work, use the pre-approved external task `CARGO_TARGET_DIR` and `rustfmt --config skip_children=true` to avoid default-target and recursive-module writes outside the task sandbox.

## 7. Open risks and next action

- Holdout confidentiality is enforced by the evaluator API (no holdout iterator, prompts with expected outputs, per-task holdout results or `Debug` corpus dump). Future daemon/context-pack integration must continue to exclude `evals/holdout.json` from proposal generation context.
- `EvalAdapter` integrations must retain the pre-dispatch attestation check and register only sim or verified zero-cost eligible adapters. T81 itself ships only an offline replay implementation and performs no live provider calls.
- The guard classifies the `touched_paths` the caller declares; it cannot see a diff in the artifact bytes. The daemon integration must derive them from the proposal worktree's git diff.
- Adapter manifests under `adapters/**` carry billing evidence but are not classed as sensitive; decide whether they count as budget code.
- Attempt 3 reviewed the guard, not the whole of `lifecycle.rs`; no independent review has run yet.
- Next action: lead fixes the base failure; then independent reviewer should rerun the focused acceptance command, full crate suite, Clippy and post-commit `python3 scripts/plan.py scope T81`, then issue `REVIEW.md`. No unresolved implementation blocker remains inside T81.

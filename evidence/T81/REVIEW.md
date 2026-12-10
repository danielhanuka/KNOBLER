# Review T81 — Grok 4.7 (implementer: manual:claude-api-sonnet)

1. Rebuilt from the task branch at `01e6ca0fac3acee0907205122aa6d020d8f419bb`: commands and result

Environment: Darwin 27.2.0 arm64, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1.

```sh
cargo clean -p knobler-learn --offline
cargo test -p knobler-learn --offline --test evals acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact -- --exact --nocapture
```

`cargo clean` removed the `knobler-learn` artifacts. Cargo then compiled `knobler-learn` and the `evals` integration test (`Finished test profile in 1.79s`). The acceptance test passed (verbatim output in section 2).

Full crate suite, before the clean, on the same sources:

```sh
cargo test -p knobler-learn --offline -- --nocapture
```

```text
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.22s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.56s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Log: `evidence/T81/review-cargo-test.log`. Fixture sha256 matches the implementer report: golden `cc8305e44deee8cb4272ffe9eadb13fa86d08604eb6580cd2cc9b3fde495b870`, holdout `f80ae2d7c740a5f22b5f2895779fb67354645bc08bfbdb1311666b789102a479`, README `fc82d0dea288e7c93efdbeaf6d277e283719727483c2c7882a53ec206acc1f15`.

The implementer report opens with BLOCKED because `redact_acceptance` failed on `main`. That fix is commit `d3c5666`, already merged into this branch. `evidence/T81/CHECKS.txt` records `ci: PASS` and `CHECKS: PASS`. I did not rerun `scripts/ci.sh`.

2. Each `Accept:` clause rerun by me: command, verbatim output, pass | fail

Command (both clauses):

```sh
cargo test -p knobler-learn --offline --test evals acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact -- --exact --nocapture
```

Verbatim:

```text
running 1 test
ACCEPT promoted=v2-candidate holdout=2/3 -> 3/3; golden=2/2 -> 2/2
ACCEPT rollback restored=v1-baseline artifact_sha256=sha256:ae53034b4738e49ba6216817523555da5c57190d23340742fa29c99fbd501b1b previous_bytes_identical=true
test acceptance_promotion_requires_holdout_win_and_one_command_rollback_restores_prior_artifact ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.19s
```

Clause "a skill change is promoted only after beating baseline on holdout": **pass**. The scored comparison is a strict holdout win (2/3 to 3/3) with golden held at 2/2. The same suite's `holdout_tie_cannot_activate_even_with_passing_review_and_canary_history` and `holdout_win_cannot_hide_a_golden_regression` also passed.

Clause "rollback drill restores the prior version": **pass**. The test checks the isolated drill store and, after promotion and a store reopen, one `SkillLifecycle::rollback` restores the baseline artifact bytes and digest. `audit_verify` is part of that test.

3. Scope: `python3 scripts/plan.py scope T81` output

```text
15 files changed, 0 out of scope
```

This compares `main...HEAD` only. Review files added in the worktree (`evidence/T81/probe/`, the two logs, and the checkpoint edit) are under `evidence/T81/**`.

4. Adversarial probe: what I tried to break and what happened

Independent program `evidence/T81/probe` (own workspace, public API only):

```sh
CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T81/review-probe-target cargo run --offline --manifest-path evidence/T81/probe/Cargo.toml --quiet
```

Exit 0. Deciding lines from `evidence/T81/review-probe.log`:

```text
ADVERSARY guard classification holds for policy, gates, budget, quota, evals, pairing, sandbox
ADVERSARY holdout tie cannot activate rejected: invalid skill transition: candidate must beat baseline on holdout and not regress golden tasks
ADVERSARY holdout loss cannot enter shadow rejected: invalid skill transition: candidate must beat baseline on holdout and not regress golden tasks
ADVERSARY golden regression cannot advance rejected: invalid skill transition: candidate must beat baseline on holdout and not regress golden tasks
ADVERSARY no forward transition before rollback drill rejected: rollback drill required: no verified drill matches the candidate and current baseline artifacts
ADVERSARY draft cannot jump to active rejected: invalid skill transition: expected Canary before Active, found Draft
ADVERSARY reviewer sharing executor or provider rejected: independent review required: reviewer executor and provider must both differ from the proposal author
ADVERSARY failed review cannot advance rejected: independent review required: review must pass, follow the comparison, match its target, and be unused
ADVERSARY metered adapter is rejected before any call rejected: eval adapter error: adapter `metered` is not a sim or declared zero-cost eligible adapter
ADVERSARY policy path plus holdout win still needs owner approval rejected: owner approval required: proposal `proposal-safe-rust-2` touches guarded code; canary/eval results alone cannot promote it
ADVERSARY owner approval unblocks a policy proposal; canary results alone do not
ADVERSARY canary hit rate at 1000bp over 20000 tasks: 2186 (0.1093)
ADVERSARY rollback restored 38 bytes identical to the seeded baseline (hebrew prefix kept)
ADVERSARY note: activate trusts the corpus digest recorded at eval time (sha256:052d65771cd2828385144562eac7a6ed5469c0126195720dc9be159a8bfdf2f2); it does not re-load evals/holdout.json
PROBE ok
```

What held:

- Promotion against the repo corpus required a strict holdout win and no golden regression. A tie, a loss, a golden regression, a missing drill, a stage skip, a failed review, and a reviewer who shares the author's executor or provider all left the baseline active.
- `declared_sensitive: false` did not hide `crates/knobler-policy/src/lib.rs`. A holdout win did not advance that proposal. A mismatched proposal id was refused. The matching owner approval unblocked the same comparison.
- Path classification required owner approval for policy, gates, budget, quota, pairing, sandbox, `evals/**`, and the learning-guard sources, including case and backslash variants. `../`, absolute paths, and empty components were rejected. `src/aggregate.rs` and an academy path were not flagged.
- A metered adapter was rejected with `calls() == 0` on both adapters.
- Shadow routing stayed on the baseline for 200 eligible tasks. Canary above 1000 basis points was rejected. At 1000 bp, 2186/20000 eligible tasks (10.93%) selected the candidate; ineligible tasks stayed on the baseline. The active version stayed the baseline during canary.
- Rollback after a real promotion restored the exact baseline string, including `שלום`, and retired the candidate. The isolated drill store did the same.

The shipped `ReplayAdapter` is keyed by task id and does not read the skill artifact. Hidden tests score the adapter's output. I treated that as the sim boundary: a caller who supplies losing output cannot promote, and the comparison is stored against the candidate digest.

`activate` does not open `evals/holdout.json` again. It enforces `beats_baseline` on the comparison `evaluate_candidate` recorded. A one-task corpus can therefore record a win. That does not let a comparison made from the repo holdout promote on a tie.

5. Defects

None that fail either Accept clause.

Non-blocking: `crates/knobler-learn/src/evals/state.rs` `canary_bucket` maps the hash with `u16 % 10_000`. A 1000 bp cap therefore admits 7000/65536 (about 10.68%) of hash values, not 10.00%. The probe measured 10.93% on 20,000 tasks. Shares above 1000 bp are rejected, and the active baseline is unchanged.

Open at requirement level (does not change the verdict): LRN-02's Accept text is the two clauses above. Wiring this lifecycle into the daemon, and any live provider beyond the sim/replay adapter, is outside this task.

VERDICT: PASS

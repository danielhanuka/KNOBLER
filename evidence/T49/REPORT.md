# Report T49

1. **Task / revision / model**
   - Task T49, branch `task-T49`, base revision `8e37d8055922ebbb8e4f6745b371e1463188a7aa`.
   - OpenCode GPT-6 Luna (`opencode-go/gpt-6-luna`).

2. **Environment**
   - macOS 27.2.1, arm64, Apple M3 Pro.
   - `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`.

3. **Acceptance**

   **Same step and repository state yield the same digest.**
   - Command: `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/gpt6-review-release cargo test --release -p knobler-context -- --nocapture`
   - Deciding output:
     ```text
     test pack::tests::same_state_same_digest_and_taint ... ok
     test pack::tests::repository_change_changes_digest_and_budget_holds ... ok
     test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
     ```
   - Result: **pass**.

   **Token comparison on recorded sim sessions is reported, otherwise the feature stays off.**
   - Command: `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/gpt6-review-release cargo test --release -p knobler-context -- --nocapture`
   - Deciding output:
     ```text
     TOKENS sessions=24 recorded=0 baseline=127368 pack=118344 ratio_permille=929 verified 0->0
     test token_comparison_is_reported_and_synthetic_never_enables ... ok
     test caller_claimed_recorded_sessions_do_not_enable_without_authenticated_evidence ... ok
     test feature::tests::caller_fabricated_recorded_summary_cannot_enable ... ok
     ```
   - No authenticated recorded sim-session corpus or ingestion path is available. The comparison above is explicitly synthetic; caller-controlled `SessionSource` labels and fabricated comparison counters cannot enable packs. The feature remains off.
   - Result: **pass via the required fail-closed option**; recorded-session token/completion comparison is unverified.

   **Build time within target.**
   - Command: `CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/gpt6-review-release cargo test --release -p knobler-context -- --nocapture`
   - Deciding output:
     ```text
     P40 files=10001 pack_build_ms=0 (target 300, release)
     test build_time_on_ten_thousand_files ... ok
     test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
     ```
   - Result: **pass**.

   - Full command result: 28 unit tests and 5 integration tests passed; 0 doc tests.
   - Scoped formatting: `rustfmt --edition 2024 --check --config skip_children=true crates/knobler-context/src/bench.rs crates/knobler-context/src/feature.rs crates/knobler-context/src/lib.rs crates/knobler-context/tests/context_pack.rs` -> exit 0.
   - Scope/whitespace: `python3 scripts/plan.py scope T49 && git diff --check` -> `19 files changed, 0 out of scope`; exit 0.
   - `cargo fmt --all -- --check` was also attempted and failed on existing formatting differences across unrelated and untouched files. The task files listed in the scoped formatting command pass.

4. **Fixture hashes**
   - None; tests generate temporary repository fixtures at runtime.

5. **Files changed**
   - `crates/knobler-context/src/bench.rs` — clarify benchmark labels and completion values are caller-provided, unauthenticated diagnostics.
   - `crates/knobler-context/src/feature.rs` — fail closed until authenticated gate-runner evidence exists; cover fabricated comparisons.
   - `crates/knobler-context/src/lib.rs` — document the fail-closed feature state.
   - `crates/knobler-context/tests/context_pack.rs` — assert caller-claimed recorded sessions cannot enable the feature.
   - `evidence/T49/CHECKPOINT.md` — acceptance progress and verification.
   - `evidence/T49/REPORT.md` — this report.

6. **Requests**
   - None. No `Operation not permitted` events.

7. **Open risks / next action**
   - Packs stay off until trusted ingestion of gate-runner-recorded sim sessions is implemented; no recorded-session token/completion measurement was available to report.
   - The repo-wide formatting check remains blocked by pre-existing formatting differences outside this task’s edited files.
   - Supervisor should request independent review; prior `evidence/T49/REVIEW.md` records the defect from the previous attempt, which this change addresses with fail-closed behavior.

# Review T40 — OpenCode GPT-6 Luna (implementer: claude:sonnet)

1. Rebuilt from task branch `task-T40` at `6e376b9d5bb4b8389e6f69aeb0f76a1eb87bd499`.

   Command:

   ```
   CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness -- --test-threads=1 --nocapture
   ```

   Deciding output:

   ```
   Finished `test` profile [unoptimized + debuginfo] target(s) in 4.89s
   running 9 tests
   test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
   running 7 tests
   test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
   ```

2. Acceptance clauses rerun by me:

   - **Effective manifest digest pinned on every dispatch and visible in receipt (HAR-01).**

     Command: full package test above (`receipt_shows_effective_manifest_digest`).

     Verbatim deciding output:

     ```
     schema 1
     harness_manifest_digest 56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde
     receipt_body_digest 56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde
     second_dispatch_digest 56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde
     changed_instruction_digest ba1616f7ac7c837402997f0bc624ceee64d22832137f7902345c9bf71d25fd18
     entries 15
     test receipt_shows_effective_manifest_digest ... ok
     ```

     The test reads the journal receipt, verifies its digest against the effective manifest, verifies another dispatch pins the same digest, and confirms a changed instruction changes the digest. Result: **pass**.

   - **A changed skill without passing tests cannot be activated (HAR-03).**

     Command:

     ```
     CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness changed_skill_without_passing_tests_cannot_activate -- --exact --nocapture
     ```

     Verbatim deciding output:

     ```
     skill_active_before true
     skill_active_after_failed_test false
     failed_test_ran demo-ok
     empty_skill_active false
     test changed_skill_without_passing_tests_cannot_activate ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out
     ```

     Result: **pass**.

   - **Imported instructions cannot enable a hook; hook activation is gated separately (HAR-03).**

     Command:

     ```
     CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo test -p knobler-harness imported_instructions_cannot_enable_a_hook -- --exact --nocapture
     ```

     Verbatim deciding output:

     ```
     hook_allowed_when_structured_enabled live
     hook_allowed_after_failed_test none
     hook_decision_when_text_says_enable disabled
     imported_text_changes_digest false
     symlink_loaded false
     quoted_true_loaded false
     test imported_instructions_cannot_enable_a_hook ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out
     ```

     Result: **pass**.

3. Scope:

   Command: `python3 scripts/plan.py scope T40`

   Output:

   ```
   17 files changed, 0 out of scope
   ```

4. Adversarial probe:

   I added an isolated review-only Rust probe at `evidence/T40/adversarial/`. It activates a hook with a passing declared test but structured `enabled: false`, then passes imported instructions attempting natural-language enable, a YAML list, JSON-like enable, and force-override phrasing. The first run exposed a test-harness setup error (standalone Cargo package needed an empty `[workspace]`); after adding it, I ran:

   ```
   CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo run --manifest-path evidence/T40/adversarial/Cargo.toml --quiet
   ```

   Output:

   ```
   hostile imported formats tried: 4
   hook activation test passed: true
   structured enabled: false
   allowed hooks: []
   decision: [Deny { id: "wipe", reason: Disabled }]
   ```

   No imported phrasing enabled the hook.

5. Additional quality check: `CARGO_TARGET_DIR="$PWD/evidence/T40/review-target" TMPDIR="$PWD/evidence/T40/review-tmp" cargo clippy -p knobler-harness --all-targets -- -D warnings` completed with `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 1.44s`.

6. Defects: none found. No product files were modified during review. Build output was removed after checks; adversarial source and lockfile remain under evidence. Scope remains within the task's evidence-only reviewer write allowance.

VERDICT: PASS

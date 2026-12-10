# Review T99 — OpenCode / opencode-go gpt-6-luna (implementer: claude:sonnet)

1. Rebuilt from task branch `task-T99` at `159ff49c25d40d0991cf94b1c7e3c355c4261243`.

   Environment: macOS 27.2, arm64 MacBook Pro; `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`. `git status --short` produced no output.

   Command:
   `cargo build -p kn -p knoblerd && cargo test -p kn -p knoblerd`

   Observed output (deciding lines; exit 0):
   ```text
   Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.05s
   test project_on_a_real_repository_hebrew_plan_and_untouched_until_approval ... ok
   test review_regressions_stale_create_second_plan_revision_and_retry ... ok
   test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured
   test intent_is_durable_before_any_effect ... ok
   test crash_during_the_effect_pauses_as_outcome_unknown_and_never_repeats ... ok
   test crash_before_the_effect_replays_the_same_intent_once ... ok
   test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured
   test real_rust_analyzer_definition ... ignored, needs rust-analyzer on PATH; run with --ignored
   ```

2. Acceptance clause rerun by me:

   - `kn` creates a project on a real Git repository and displays a Hebrew plan revision:

     Command:
     `cargo test -p kn --test daily project_on_a_real_repository_hebrew_plan_and_untouched_until_approval -- --exact --nocapture`

     Observed output (verbatim excerpts; exit 0):
     ```text
     project.create -> {"rev":1,"seq":2}
     {"digest":"c2c6f8f402d039ae6b2e4d7ab6752a5593d0ab320c8047a7dd959a9b05f8edbf","plan_id":"plan-1","presentation":"תוכנית גרסה 1 ... מטרה: להוסיף בדיקות; לעדכן את התיעוד ...","rev":1,"seq":3,"state":"proposed"}
     תוכנית גרסה 1 (חתימה c2c6f8f402d039ae6b2e4d7ab6752a5593d0ab320c8047a7dd959a9b05f8edbf)
     מטרה: להוסיף בדיקות; לעדכן את התיעוד
     ...
     plan.approve -> {"dispatch_id":"dispatch-0202a9b5ea83914b","outbox_intents":1,"outcome_unknown":[],"plan_id":"plan-1","rev":2,"seq":5,"state":"approved"}
     test project_on_a_real_repository_hebrew_plan_and_untouched_until_approval ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
     ```

     The test creates and commits a real local repository, verifies the registered root with `kn project get`, hashes repository contents including `.git`, and confirms the digest is unchanged before approval. It also checks the digest after sim dispatch. **pass**.

   - A Hebrew message yields a `conversation.answered` event carrying the Hebrew plan presentation:

     Command:
     `cargo test -p kn --test daily review_regressions_stale_create_second_plan_revision_and_retry -- --exact --nocapture`

     Observed output (verbatim; exit 0):
     ```text
     running 1 test
     test review_regressions_stale_create_second_plan_revision_and_retry ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
     ```

     Its assertions query `kn events`, require `conversation.answered` and Hebrew `תוכנית`, require one answered event per proposal, and verify revision 2 is shown for the second proposal. **pass**.

   - Reusing an `op_id` from another operation cannot change the registered repository:

     The same regression command above asserts that reusing the conversation op id in `project.create` with a different real Git root fails and that the second root does not appear in the project's events. It also tests a stale create under a different op id. **pass**.

   - Repository bytes remain identical until approval:

     Command:
     `cargo test -p kn --test daily project_on_a_real_repository_hebrew_plan_and_untouched_until_approval -- --exact --nocapture`

     This independently reran the digest assertions before approval, after a rejected forged-digest approval, and after sim dispatch. Output:
     ```text
     test project_on_a_real_repository_hebrew_plan_and_untouched_until_approval ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
     ```
     **pass**.

   - A test proves dispatch writes intent to the outbox before any effect:

     Command:
     `cargo test -p knoblerd --test daily intent_is_durable_before_any_effect -- --exact --nocapture`

     Observed output (verbatim; exit 0):
     ```text
     running 1 test
     effects seen: [(2, InFlight)]
     test intent_is_durable_before_any_effect ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
     ```
     **pass**. Also reran both `crash_before_the_effect_replays_the_same_intent_once` and `crash_during_the_effect_pauses_as_outcome_unknown_and_never_repeats`; each passed.

3. Scope: `python3 scripts/plan.py scope T99`

   Output (verbatim):
   ```text
   16 files changed, 0 out of scope
   ```

4. Adversarial probe:

   Command:
   `cargo test -p kn --test daily project_on_a_real_repository_hebrew_plan_and_untouched_until_approval -- --exact --nocapture`

   The test attempts to register a non-repository directory and a relative path, then attempts approval with forged digest `deadbeef`. Assertions require all invalid operations to fail, require no engine/outbox state after forged approval, and require repository digest to remain unchanged. Output:
   ```text
   test project_on_a_real_repository_hebrew_plan_and_untouched_until_approval ... ok
   test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out
   ```
   The separate regression probe additionally tries cross-operation `op_id` reuse with a second repository; it is refused without adding that root to the project event history.

5. Defects:

   - None found in the task's stated acceptance clause.

6. Open at requirement level (not part of this task-level verdict): this slice's sim tests do not establish the full CORE-01 logout/reopen lifecycle across every client, the full PRJ-01 discovery/branch/worktree/ADR/resume feature set, or CORE-03 reconciliation against real external providers. The brief explicitly delegates Mac proposal-card display to T102; it is not part of this slice's acceptance.

VERDICT: PASS

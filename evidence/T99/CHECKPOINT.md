# Checkpoint T99 — 2026-12-09 — opencode-go/gpt-6-luna (reviewer)
## Done
- Acceptance clause rerun: `cargo test -p kn -p knoblerd` passed, including three `kn/tests/daily.rs` tests and three `knoblerd/tests/daily.rs` tests. The CLI test confirms real Git repo registration, Hebrew proposal/revision and unchanged tree digest until approval; outbox test asserts the intent is already `InFlight` inside the effect callback.
- Adversarial case: targeted real-repository test passed; it rejects a non-repository, a relative path, and a forged `deadbeef` approval digest without creating the engine journal or changing repository bytes.
- Mac test attempt: `swift test --package-path apps/mac` was blocked saving SwiftPM `.build/repositories` (`Operation not permitted`). Source inspection shows the Mac proposal card does not render `PlanProposal.rev`, so the required displayed plan revision is absent.
## Next
- None; REVIEW.md written with the full rerun, sandbox limitation, defect and verdict.
## Decisions
- The singular task `Accept:` clause is the verdict target; requirement-level acceptance beyond it is context, not additional task acceptance.
- The Mac app part of the task acceptance is not satisfied: app card can show proposal fields, but does not show the proposal revision.
## Open questions / blockers
- SwiftPM package execution is unavailable in this sandbox; report the exact permission failure under Requests. The source-level UI defect is independently visible.
## How to verify what is done
- `cargo test -p kn -p knoblerd` -> all kn and knoblerd suites passed; 1 analyzer-dependent test ignored.
- `cargo test -p kn --test daily project_on_a_real_repository_hebrew_plan_and_untouched_until_approval -- --exact --nocapture` -> 1 passed.
- `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.

## Final status
- Review completed in `evidence/T99/REVIEW.md`; verdict `FAIL` because the Mac proposal card omits the required plan revision.
- Next: lead widens/assigns the out-of-scope Mac UI fix, then requests a fresh review.
- `cargo test -p kn --test daily review_regressions_stale_create_second_plan_revision_and_retry -- --exact --nocapture` -> 1 passed.

# Checkpoint T99 — attempt 3 (claude:sonnet)
## Done
- Rust slice unchanged and reviewed green. Sole REVIEW defect is in apps/mac, outside T99 paths.
## Next
- Lead: widen paths or split the Mac `proposal.rev` display (see REPORT.md Requests).
## Open questions / blockers
- BLOCKED on scope: `apps/mac/Features/Chat/ChatFeatureModule.swift` not writable by this task.

# Reviewer update — 2026-12-09 — opencode-go/gpt-6-luna
## Done
- Reran full Rust suites: `cargo test -p kn -p knoblerd` passed, including CLI daily tests and daemon dispatch/crash tests.
- Focused CLI test confirms project registration on a real Git repository, Hebrew plan revision output, and unchanged repository digest until approval.
- Focused outbox test observed the intent in `InFlight` inside the effect callback. Both before-effect replay and uncertain-after-effect tests passed.
- Mac test command was attempted; SwiftPM is denied writing `apps/mac/.build/repositories` (`Operation not permitted`). Source inspection confirms the native proposal card never renders `proposal.rev`, so the Mac display portion of task Accept fails.
- Adversarial case in focused CLI test rejects non-repository/relative roots and forged approval digest; invalid approval creates no engine journal and leaves repository digest unchanged.
- Scope command: `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.
## Next
- Run the independent stale-revision/retry regression, then finish REVIEW.md.
## Decisions
- The missing Mac plan revision is a task-level acceptance defect; SwiftPM execution limitation does not erase the statically verified omission.
## Open questions / blockers
- None blocking the verdict. Mac test execution limitation and the out-of-task-path code defect will be called out.
## How to verify what is done
- `cargo test -p kn -p knoblerd` -> all Rust tests pass; 1 analyzer test ignored.
- `cargo test -p kn --test daily project_on_a_real_repository_hebrew_plan_and_untouched_until_approval -- --exact --nocapture` -> 1 passed.
- `cargo test -p knoblerd --test daily intent_is_durable_before_any_effect -- --exact --nocapture` -> 1 passed; observed `InFlight`.
- `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.

# Attempt 4
- BLOCKED on scope, unchanged: Mac proposal.rev display needs lead action (see REPORT.md).


# Checkpoint T99 — 2026-12-09 19:15 — Antigravity / Gemini 4 Neon (High) (reviewer, attempt 4)
## Done
- Rebuilt `kn` and `knoblerd` (`cargo build -p kn -p knoblerd`) and ran full Rust suites (`cargo test -p kn -p knoblerd`), focused daily tests (`project_on_a_real_repository_hebrew_plan_and_untouched_until_approval`, `knoblerd --test daily`), and `python3 scripts/plan.py scope T99` (`16 files changed, 0 out of scope`).
- Attempted `swift test --package-path apps/mac` (blocked in nested Seatbelt sandbox: `error: You don’t have permission to save the file “repositories” in the folder “.build”.` / `sandbox-exec: sandbox_apply: Operation not permitted`).
- Ran live adversarial probes against `target/debug/knoblerd` and `target/debug/kn` (subdirectory root, duplicate clone, whitespace goal, simulated Mac `KnoblerKit` Unix-socket session, and cross-operation `op_id` reuse on `project.create`).
## Next
- None; `evidence/T99/REVIEW.md` written with `VERDICT: FAIL`.
## Decisions
- Verdict is `FAIL` (not `BLOCKED`): in addition to the previously reported out-of-scope Mac UI omission (`apps/mac/Features/Chat/ChatFeatureModule.swift:128-184`), live probing reproduced an in-scope data-corruption bug in `crates/knoblerd/src/rpc.rs:528-553` (cross-op `op_id` reuse overwrites a project's manifest) and an in-scope daemon gap (`conversation.send`/`conversation.message` never emits `conversation.answered` for the Mac chat surface), plus live-reproduced `KnoblerKit` wire mismatches on `expected_rev` and `plan.approve` digest.
## Open questions / blockers
- Lead needs to decide whether to widen T99 paths or assign the out-of-scope Mac UI / `KnoblerKit` fixes (`ChatFeatureModule.swift`, `ManagerController.swift`/`KCPClient.swift`), and rerun `swift test --package-path apps/mac` outside the nested Seatbelt sandbox once fixed.
## How to verify what is done
- `cargo build -p kn -p knoblerd && cargo test -p kn -p knoblerd` -> exit 0 (all suites pass; 1 ignored rust-analyzer test).
- `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.
- Cross-op `project.create` probe -> reproduces manifest overwrite (`seq: 6`, `kind: project.updated`, `workspace_root: .../repo2`).

# Attempt 5 reviewer — 2026-12-09 — opencode-go/gpt-6-luna (reviewer; implementer claude:sonnet)
## Done
- Read `AGENTS.md`, evidence instructions, supervisor checks, prior checkpoint, and current task brief.
- Rebuilt and reran `cargo build -p kn -p knoblerd && cargo test -p kn -p knoblerd`: exit 0; CLI daily tests 3/3, daemon daily tests 3/3, all package tests passed except one intentionally ignored rust-analyzer test.
- Reran focused real-Git/Hebrew/byte-identity test, stale/cross-operation `op_id` regression, and all three outbox/crash tests: all passed. Cross-operation reuse from a conversation op on `project.create` is rejected without manifest mutation.
- Live CLI probe: project creation and Hebrew proposal succeeded, but `kn events` returned kinds `project.registered`, `project.created`, `plan.proposed`; no `conversation.answered` event was present. Hebrew presentation did appear in the proposal response/event.
- Scope rerun: `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.
## Next
- None; `evidence/T99/REVIEW.md` is complete with final `VERDICT: FAIL` because no `conversation.answered` event is emitted.
## Decisions
- Evaluate the explicit task `Accept:` statement, including the required `conversation.answered` event; task verdict is FAIL if absent, even if the earlier checkpoint describes another form of the clause.
## Open questions / blockers
- None that block review. No SwiftPM run needed: Mac display is explicitly owned by T102, not this task's acceptance.
## How to verify what is done
- `cargo build -p kn -p knoblerd && cargo test -p kn -p knoblerd` -> exit 0; 1 ignored analyzer-dependent test.
- Live `kn events --project p --from 0` after a Hebrew message -> event kinds do not include required `conversation.answered`.

# Attempt 5 (claude:sonnet)
## Done
- Fixed Defect 1: `project.create` stale guard now uses `replayed_op(..., "project.created")` (crates/knoblerd/src/rpc.rs), so a committed op-id from another operation is refused. Regression assertion added to `kn/tests/daily.rs`.
- `cargo test -p kn -p knoblerd` -> all pass (1 ignored, rust-analyzer).
## Blocked / Requests
- Defect 3 (apps/mac proposal.rev display) and Defect 4 (KnoblerKit expected_rev / approve digest) are outside T99 paths: lead must assign.
- Defect 2 (`conversation.answered` for Mac chat transcript): store has no conversation entity type; emitting it needs a contract/store decision. Not done.

# Attempt 6 (claude:sonnet)
## Done
- Fixed Defect 2: `conversation.message`/`conversation.send` now also appends `conversation.answered` (Hebrew presentation + digest) on a separate conversation entity (`EntityType::EventCursor`, id `conversation:<plan>`), derived op id `<op>:answered`, so plan revisions are unchanged and retries (including replay after a crash between the two appends) never duplicate it. Code: `append_answered` in crates/knoblerd/src/rpc.rs.
- `crates/kn/tests/daily.rs` asserts the event is in `kn events` with Hebrew text and appears exactly once per proposal.
- `cargo test -p kn -p knoblerd` -> all pass (1 ignored, rust-analyzer). Scope: 0 out of scope.
## Blocked / Requests
- Mac proposal.rev display and KnoblerKit expected_rev/digest remain out of paths (T102 / lead).
- Store has no conversation entity type; I reused `EventCursor` as the entity namespace. A proper `Conversation` entity would need a store change (Request).

# Reviewer update — 2026-12-09 — opencode-go/gpt-6-luna (attempt 6)
## Done
- Rebuilt and reran `cargo build -p kn -p knoblerd && cargo test -p kn -p knoblerd` at `159ff49c25d40d0991cf94b1c7e3c355c4261243`: exit 0; all tests passed except the known ignored rust-analyzer test.
- Reran the real-Git/Hebrew proposal test: project creation succeeded; `kn` printed Hebrew plan presentation at revision 1; repo digest remained unchanged before approval and after sim dispatch.
- Reran the proposal/event and operation-id regression: Hebrew `conversation.answered` event exists once per proposal; second revision shows rev 2; reusing the conversation op id for `project.create` with another repository is refused and does not add the second root to project events.
- Reran outbox-before-effect test: effect callback observed durable intent `(2, InFlight)`. Reran before-effect replay and after-effect uncertainty tests; both passed.
- Adversarial probe: the regression test also rejects a non-repository, a relative path, a wrong approval digest, a stale create, and cross-operation `op_id` reuse; invalid approval does not dispatch.
- Scope rerun: `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.
## Next
- None; `evidence/T99/REVIEW.md` is written with `VERDICT: PASS`.
## Decisions
- The singular task `Accept:` is satisfied by the independent runs above. Requirement-level features not requested by this slice are listed as open at requirement level, not counted against task verdict.
## Open questions / blockers
- None for task acceptance.
## How to verify what is done
- `cargo build -p kn -p knoblerd && cargo test -p kn -p knoblerd` -> exit 0; 1 analyzer-dependent test ignored.
- `cargo test -p kn --test daily project_on_a_real_repository_hebrew_plan_and_untouched_until_approval -- --exact --nocapture` -> 1 passed; output shows Hebrew presentation, rev 1, and approved dispatch.
- `cargo test -p kn --test daily review_regressions_stale_create_second_plan_revision_and_retry -- --exact --nocapture` -> 1 passed; assertions cover Hebrew `conversation.answered`, one event per proposal, and cross-operation reuse.
- `cargo test -p knoblerd --test daily intent_is_durable_before_any_effect -- --exact --nocapture` -> `effects seen: [(2, InFlight)]`, 1 passed.
- `python3 scripts/plan.py scope T99` -> `16 files changed, 0 out of scope`.

# Report T99 (attempt 2) — claude:sonnet

Fixes for REVIEW.md defects 1–5, all in `crates/knoblerd/**` plus tests in `crates/kn/tests/daily.rs`.

## Accept clauses
- `kn` creates a project on a real Git repository: `cargo test -p kn --test daily` -> `project_on_a_real_repository_hebrew_plan_and_untouched_until_approval ... ok`; stale create no longer mutates the manifest (`review_regressions_stale_create_second_plan_revision_and_retry ... ok`).
- Hebrew message yields a proposed plan revision shown by `kn`: same tests; second message prints `תוכנית גרסה 2` with store `rev` 2. Mac app: `conversation.send`, `plan_digest` approval and the fields `SessionState` reads are now on the wire. `unverified` against the real Mac app (SwiftPM cannot run in the nested sandbox).
- Repository byte-identical until approval: `tree_digest` over the repo including `.git` is asserted unchanged in the first test (ok).
- Dispatch writes intent before any effect: `cargo test -p knoblerd --test daily` -> `intent_is_durable_before_any_effect ... ok`; plus `failed_dispatch_is_repaired_by_retrying_the_same_operation ... ok` and a second plan on the same project changes the engine journal.

All results: `cargo test -p kn -p knoblerd` -> every suite ok (see /tmp run; 0 failed). `plan.py scope T99` -> 16 files changed, 0 out of scope.

## Requests / known gaps
- `conversation.create` and `conversation.answered` are not implemented in the daemon, so the Mac chat transcript will not show the plan text; the proposal card should render from `plan.proposed`. Needs a follow-up task (not in T99 paths' contract).
- Reviewer's minor test note (`>= 1` count with an extra project) not changed.
- Daily `outbox_intents` counts all intents in the engine journal, not only this plan's.

## Attempt 3 (claude:sonnet) — no code change; blocked by scope
REVIEW.md's only defect is `apps/mac/Features/Chat/ChatFeatureModule.swift:128-184`: `NativeProposalAndApprovalCard` never renders `proposal.rev`. That file is outside T99's write paths (`crates/knoblerd/**`, `crates/kn/**`, `evidence/T99/**`), so per AGENTS.md rule 8 I did not edit it. The daemon already puts `rev` on the wire (`plan.proposed` carries `rev`; `kn` prints `תוכנית גרסה N`). The Rust side is unchanged and its review results stand.

### Requests
- Lead: add a one-line view of `proposal.rev` (Hebrew label, e.g. `גרסה \(proposal.rev)`, in the header HStack next to the state capsule) to `apps/mac/Features/Chat/ChatFeatureModule.swift`. Either widen T99's paths for that file, or assign it to the owner of apps/mac (T102's area, `apps/mac/Features/Shell/**` does not cover Chat either). Alternatively accept the Rust side as PASS and split the Mac display into a separate task.
- `swift test --package-path apps/mac` cannot run in this sandbox (`Operation not permitted` on `.build/repositories`); the Mac part stays `unverified`.

## Attempt 4 (claude:sonnet) — no code change; still blocked by scope
Same sole defect (`apps/mac/Features/Chat/ChatFeatureModule.swift` omits `proposal.rev`), still outside T99 paths. Worktree clean; Rust slice unchanged. Request to lead is unchanged (see Attempt 3 Requests): widen paths for that one file or split the Mac display into its own task. Status: BLOCKED on scope.

## Attempt 5 addendum
- Defect 1 fixed (cross-op op_id reuse on project.create); regression assertion in `crates/kn/tests/daily.rs`. `cargo test -p kn -p knoblerd`: all suites pass, 1 ignored.
- Requests: (a) widen paths or assign a task for `apps/mac/Features/Chat/ChatFeatureModule.swift` (show `proposal.rev`) and `apps/KnoblerKit` (per-entity expected_rev, approve digest); (b) decide whether `conversation.send` must emit `conversation.answered` — the store has no Conversation entity type, so this needs a contract decision. Mac part of Accept remains unverified/unsatisfied.
- Status: BLOCKED on scope for the Mac clause.

## Attempt 6 addendum
- `conversation.answered` is now emitted and persisted with the Hebrew plan presentation: `cargo test -p kn --test daily` passes with the new assertions (event present, Hebrew text, once per proposal).
- Full suite: `cargo test -p kn -p knoblerd` -> pass, 1 ignored (rust-analyzer). `python3 scripts/plan.py scope T99` -> 0 out of scope.
- Request: add a `Conversation` entity type to knobler-store; the event currently uses the `EventCursor` namespace as a stand-in. Mac display remains T102. `swift test` unverified (sandbox).

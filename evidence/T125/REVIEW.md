# Review T125 (attempt 2) — Claude Sonnet 5.5 (implementer: codex:default)

Rebuilt `task-T125` at `25223d1` (macOS, fresh `CARGO_TARGET_DIR`). CHECKS.txt: PASS. The previous review (FAIL, at `60cccf7`) found two defects: a late denial was accepted, and the clock was re-read between the expiry guard and dispatch. I rechecked both against the attempt 2 diff.

## Accept clauses rerun
`cargo test -p knoblerd -p kn` exits 0 (log: review2-suite.log). The daemon RPC binary reports `38 passed; 0 failed; 1 ignored`. Individually:
- `rpc::tests::an_unusable_model_answer_has_its_own_reason_and_runs_nothing ... ok`. The test finds reason `unusable_answer`, the Hebrew presentation, and no sandbox exec or worktree in the audit. PASS.
- `rpc::tests::a_provider_that_fails_during_the_step_keeps_provider_unavailable ... ok`. PASS.
- `rpc::tests::answering_an_ask_after_the_approval_expired_names_the_expiry ... ok`. PASS.
- Package suite: PASS.

## Defect recheck (code and test)
- Late denial: `check_ask_expiry` (`rpc.rs`) now runs for approve and deny alike. The test asserts both answers return `policy_denied` with `APPROVAL_EXPIRED` and that the journal kinds are unchanged, so there is no `step.started` and no `approval.answered`. Fixed.
- Guard-to-dispatch race: the handler samples `now` once and re-checks expiry with it before appending any event. `dispatch_journaled` receives the same `now`. The test installs a clock that reports live for the first two reads and expired afterwards, then asserts the journal is unchanged. Fixed.
- An unexpired denial still works: `a_denied_ask_runs_nothing_and_cannot_be_reversed ... ok`.
- Adversarial: the previous review's probes (late deny, mid-handler expiry) are now part of the committed test and pass.

## Scope
`python3 scripts/plan.py scope T125`: `15 files changed, 0 out of scope`.

## Defects
None found.

## Open at requirement level
- ORC-02: live provider eligibility across adapters and a real Ollama run were not checked.
- HEB-01: Hebrew wording was checked in daemon payloads only. Client rendering, caret, VoiceOver, Dynamic Type and contrast are unverified.

VERDICT: PASS

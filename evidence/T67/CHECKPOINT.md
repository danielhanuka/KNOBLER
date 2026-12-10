# Checkpoint T67 — 2026-12-06 — OpenCode GPT-6 Luna
## Done
- Started task and confirmed the assignment, `task-T67` branch, and current policy crate layout.
- Inspected policy authorization and its acceptance tests; confirmed the baseline asks only for tainted privileged sinks, which must remain ineligible for auto-approval.
- Read the named policy contract clause: decisions must remain hash-chained and tainted privileged sinks remain `Ask`.
- Added an explicit triage API, exact owner-rule matching, fail-closed optional classifier behavior, Hebrew audit explanations, and audited owner-rule revocation in `crates/knobler-policy/src/triage/mod.rs`.
- Added tests for recorded prompt reduction, risky requests, classifier veto/timeout, and revocation in `crates/knobler-policy/tests/triage.rs`.
- `cargo fmt --check` was attempted but stopped on pre-existing formatting drift outside T67's write scope; `cargo fmt -p knobler-policy` could not create the workspace-root target temp directory (`Operation not permitted`).
- Acceptance clause implementation: seeded risk cases and a 12→0 prompt recorded-session test are present; `cargo test -p knobler-policy` remains unverified because its workspace target temp directory was denied (`Operation not permitted`).
- Targeted `rustfmt --edition 2024 --check ...` and `git diff --check` passed with no output.
## Next
- Write the final report with the exact sandbox denial, unverified acceptance test, and targeted formatting result.
## Decisions
- Keep existing `Request` and `authorize` behavior unchanged; add an explicit triage entry point so existing callers cannot silently gain auto-approval.
- Owner rules will match an exact effect set and budget ceiling. Optional model classification can veto but cannot override missing owner rules or any hard safety guard.
## Open questions / blockers
- `authorize` currently emits `Ask` only for tainted privileged sinks; triage must preserve those prompts and model ordinary low-risk asks as an explicit caller-supplied prompt requirement.
- The supervisor must run the policy tests in a context that can write Cargo build output; no alternate target location was used because the sandbox denial must not be bypassed.
## How to verify what is done
- `cargo test -p knobler-policy` -> unverified; observed `error: Operation not permitted (os error 1)` creating a workspace-root target temp path.
- `rustfmt --edition 2024 --check crates/knobler-policy/src/triage/mod.rs crates/knobler-policy/tests/triage.rs crates/knobler-policy/src/lib.rs && git diff --check` -> exit 0, no output.

## Attempt 2
- Fixed test import of ClassifierVerdict; `cargo test -p knobler-policy` passes (triage: 4/4).

## Reviewer run — 2026-12-06 — OpenCode GPT-6 Luna
### Done
- Acceptance clause rerun: `cargo test -p knobler-policy` passed; all policy, injection, review-fix and triage test suites passed, including 4/4 triage tests.
- Adversarial seeded-risk test rerun independently with `cargo test -p knobler-policy --test triage seeded_risky_requests_are_never_auto_approved -- --exact --nocapture`: 1 passed, 0 failed. Cases include tainted, privileged sink, request timeout, classifier timeout/risk, nonmatching rule and expired plan.
- Scope check: `python3 scripts/plan.py scope T67` -> `6 files changed, 0 out of scope`.
### Next
- Finish `evidence/T67/REVIEW.md` with the exact commands/results, scope output, adversarial probe and verdict.
### Open questions / blockers
- None.
### How to verify
- `cargo test -p knobler-policy`
- `cargo test -p knobler-policy --test triage seeded_risky_requests_are_never_auto_approved -- --exact --nocapture`
- `python3 scripts/plan.py scope T67`

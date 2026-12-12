# Report T125

Branch `task-T125`. Original implementation base `455209a`. Attempt 2 resumed at `0219e98` with Codex GPT-6.

Environment: Mac15,6 (arm64), macOS 27.2.1 (Darwin 27.2.0), Cargo 1.100.1, rustc 1.100.1. All Cargo commands used `CARGO_TARGET_DIR=/tmp/knobler-t125-review.Ag5dGGUt`.

## Acceptance

### Unusable provider answer

`cargo test -p knoblerd an_unusable_model_answer_has_its_own_reason_and_runs_nothing`

```text
test rpc::tests::an_unusable_model_answer_has_its_own_reason_and_runs_nothing ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.56s
```

Pass. The stored `step.failed` event has reason `unusable_answer` and Hebrew presentation. The audit has no sandbox execution or placeholder command, and the test finds no worker worktree. [Test log](attempt2-unusable.log)

### Unreachable provider

`cargo test -p knoblerd a_provider_that_fails_during_the_step_keeps_provider_unavailable`

```text
test rpc::tests::a_provider_that_fails_during_the_step_keeps_provider_unavailable ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.54s
```

Pass. The stub disconnects during the step. The persisted reason and RPC error kind remain `provider_unavailable`. [Test log](attempt2-unreachable.log)

### Expired Ask

`cargo test -p knoblerd answering_an_ask_after_the_approval_expired_names_the_expiry`

```text
test rpc::tests::answering_an_ask_after_the_approval_expired_names_the_expiry ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 38 filtered out; finished in 0.49s
```

Pass. The test covers late approval, late denial, and expiry after the initial check. All three return the Hebrew expiry explanation on the existing KCP `policy_denied` error, with no new journal entries or sandbox execution. The final clock sample governs both answer acceptance and dispatch. [Test log](attempt2-expiry.log)

### Package suite

`cargo test -p knoblerd -p kn`

```text
test rpc::tests::a_denied_ask_runs_nothing_and_cannot_be_reversed ... ok
test result: ok. 38 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 4.29s
```

Pass. Exit 0. Across the full suite 122 passed, zero failed, and five were ignored. The excerpt is from the daemon RPC test binary. [Suite log](attempt2-suite.log)

## Fixtures and Hebrew UX

The tests generate their provider scripts and temporary repositories. No static fixture hashes apply.

| Surface | Check | Result |
| --- | --- | --- |
| Daemon step failure event | Plain Hebrew explanation, project preservation and next action | Pass in the provider stub test on macOS 27.2.1 |
| Daemon RPC error | Plain Hebrew expiry explanation and next action | Pass in the Ask regression test on macOS 27.2.1 |
| Client rendering of both messages | Visual order, fixture copy and search, caret and selection, keyboard, VoiceOver, Dynamic Type, contrast | Unverified. RPC tests inspected the message payloads; no client screen or input surface changed. |

## Files

- `crates/knoblerd/src/exec.rs` retains the attempt 1 worker refusal before sandbox execution.
- `crates/knoblerd/src/rpc.rs` retains the provider failure reasons and tests, and adds the Ask expiry checks and regressions.
- `evidence/T125/` contains the attempt 2 checkpoint, report and test logs. The existing review records the prior revision.

## Requests and remaining verification

No contract change or out-of-scope work requested. A live Ollama run and cross-adapter eligibility are unverified. A refused expired Ask remains unanswered. The Hebrew RPC message directs the owner to renew approval before answering. Ready for supervisor checks and independent review.

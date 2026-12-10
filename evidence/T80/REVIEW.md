# Review T80 — Grok 4.7 (implementer: agy:default)

1. Rebuilt from the task branch at `0b430bc18ed82cf79d6356ad939b83134247c26d`: commands and result

Host: macOS 27.2.1 arm64, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1. The implementer report marks `cargo test` and `cargo clippy` as `unverified` (PTY denied). This review compiled the crate from the worktree sources.

```text
$ cargo clean -p knobler-learn && cargo test -p knobler-learn --offline --locked -- --test-threads=8
   Compiling knobler-learn v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T80/crates/knobler-learn)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.55s
     Running unittests src/lib.rs (.../knobler_learn-5ccafdb7e8c58fbf)
running 1 test
test tests::crate_links ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/compounding.rs (.../compounding-d3165b6fc8d3d6be)
running 8 tests
test validation_fails_closed_on_missing_evidence_and_empty_inputs ... ok
test repeated_plan_revision_request_drafts_policy_rule_with_guard_flag ... ok
test hebrew_summary_isolates_values_and_raw_bytes_stay_clean ... ok
test third_occurrence_updates_pending_proposal_without_duplicating ... ok
test approve_edit_idempotency_and_invalid_transitions ... ok
test real_knobler_gates_failure_logs_feed_compounding_loop ... ok
test declined_signature_stays_suppressed_until_new_evidence_appears ... ok
test seeded_repeated_failure_and_seeded_repeated_rejection_each_yield_one_proposal_with_linked_evidence ... ok
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s

   Doc-tests knobler_learn
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Exit 0. `cargo clippy -p knobler-learn --all-targets --offline --locked -- -D warnings` also exited 0 (`Finished dev profile ... in 3.27s`, no warnings).

2. Each `Accept:` clause rerun by me: command, verbatim output, pass | fail

Clause: "a seeded repeated failure and a seeded repeated rejection each yield one proposal with linked evidence." (LRN-01: second occurrence of a seeded failure or rejection yields an owner-reviewable proposal with evidence.)

Command: the `cargo test -p knobler-learn --offline --locked` run above, specifically `seeded_repeated_failure_and_seeded_repeated_rejection_each_yield_one_proposal_with_linked_evidence`, plus the independent probe in section 4 (different seeds than the crate test).

Crate test result: pass. The test records two `build` failures whose details differ by path, line, and field name (`E0451`), asserts one shared signature, `ProposalAction::Drafted`, `ProposalKind::Test`, `PendingReview`, two evidence links and two source records; then two hunk rejections whose Hebrew comments differ by niqqud and line numbers, asserts a second signature, `ProposalKind::Skill`, `PendingReview`, two evidence links; then reopens the store and checks both proposals and `audit_verify()`.

Independent probe (section 4) result: pass. One `Test` proposal `prop-08c3fbbb06a3a4cdadddd8cd` and one `Skill` proposal `prop-f7768b56af4d7b4df50376c4`, each `PendingReview`, each linking both occurrence evidence references inside the proposal and inside the draft artifact. After reopen: 6 records, 2 proposals, 2 pending.

Result: pass.

3. Scope: `python3 scripts/plan.py scope T80` output

Reran after this review file existed (`git status` shows `M evidence/T80/CHECKPOINT.md` and `?? evidence/T80/REVIEW.md`):

```text
13 files changed, 0 out of scope
```

4. Adversarial probe: what I tried to break and what happened

Probe: `/tmp/t80-probe` (`cargo run --offline --manifest-path /tmp/t80-probe/Cargo.toml`), calling the public `CompoundingLoop` API with seeds that are not the crate test's `E0451` fixtures. Exit 0, `PROBE: PASS`. Compile progress trimmed; deciding output:

```text
== seeded repeated failure and rejection ==
first failure action=None count=1 proposal=false
first signature=v1|build_assertion_failed_left_right_at|rs|implement
second failure action=Drafted count=2 kind=Test status=PendingReview evidence=2 id=prop-08c3fbbb06a3a4cdadddd8cd
second signature=v1|build_assertion_failed_left_right_at|rs|implement
reject-1 signature=v1|hunk_rejected_אינ_להשאיר_unwrap_בסופ_הקובצ_שורה|rs|diff_review
reject-2 action=Drafted count=2 kind=Skill status=PendingReview evidence=2 id=prop-f7768b56af4d7b4df50376c4
reject-2 signature=v1|hunk_rejected_אינ_להשאיר_unwrap_בסופ_הקובצ_שורה|rs|diff_review
reopen records=6 proposals=2 pending=2
PROBE: PASS
```

What was tried, and what happened:

- Two `build` failures whose prose differs only by path (`crates/a/src/lib.rs:10` vs `crates/b/src/main.rs:40`) and step-type case (`implement` vs `Implement`). Same signature, first occurrence proposes nothing, second drafts one pending test proposal whose evidence list and draft body both cite `evidence/seed-fail-1.log` and `evidence/seed-fail-2.log`.
- The same prose on `Cargo.toml` stays a different signature and does not attach to that proposal.
- Two hunk rejections, `אֵין להשאיר unwrap בסוף הקובץ (שורה 14)` vs `אין להשאיר unwrap בסופ הקובץ (שורה 88)`, on different `.rs` paths. Niqqud, final pe, and the line number collapse to one signature. Second occurrence drafts one pending skill proposal with both `diff/rej-*` links. A third failure updates the pending test proposal in place (same id, 3 evidence links) and does not mint another id.
- Reopen plus `Store::audit_verify` keeps exactly those two pending proposals.
- Replaying the same `op_id` returns `IdempotentReplay` with occurrence count 1.
- The same `op_id` in a second project is rejected by the store (`operation ID belongs to another project`). Project B does not inherit project A's records or a proposal.
- A different error sentence (`borrow checker rejected the move`) does not collapse onto the first signature and does not propose on its first occurrence.
- `exit status: 9` and `exit status: 3` share `build_exit_failure`. After decline, an identical evidence link is `SuppressedDeclined`. A later record whose reference and digest match but whose summary text changed is treated as new evidence and drafts generation 2.
- After approve, one fresh occurrence does not propose; the second fresh occurrence drafts generation 2 with a new id, `PendingReview`, and only the two fresh evidence links. Replaying that drafting `op_id` still returns that proposal. A second decision on the approved proposal returns `InvalidTransition`. Empty evidence and a whitespace plan-revision comment write no journal records.
- One evidence file with `test PASS ...` plus two `build FAIL exit status:` lines yields two records and one proposal. The proposal digest equals SHA-256 of the file bytes. Re-import with the same op-id prefix is `IdempotentReplay` and leaves a single proposal.
- Two live `knobler_gates::Run::verify` failures (`test FAIL exit status: 7`, `is_done() == false`) produce one proposal linking both logs, and each stored digest matches the file bytes.
- An owner comment that differs only by a trailing U+202E still shares the clean comment's signature. The skill draft contains that comment character and does not add LRI/PDI isolates. Hebrew review strings contain Hebrew and balanced U+2066/U+2069 isolates around the inserted values.
- `parse_gate_evidence` on `test PASS please FAIL closed` also returns a failure (`gate = "test PASS please"`). Current `knobler-gates` logs do not emit that shape; the live log was only `test FAIL exit status: 7`.

The draft is stored on the journal proposal (`target_path`, `artifact_content`, `isolated_worktree_hint` such as `worktrees/proposal-prop-...`). This accept clause asks for the owner-reviewable proposal and its evidence links. Both are present with status `PendingReview` and a Hebrew summary of what failed, what is proposed, and how it was checked.

Hebrew client checklist (rendering, caret, clipboard round-trip, VoiceOver, Dynamic Type, dark mode): unverified (needs device). T80 has no client surface; the checks above are on the journal strings.

5. Defects: file, line, what is wrong, how to reproduce

None that break the accept clause. The summary-fingerprint and `FAIL` substring notes in section 4 stay inside the recorded behavior and the current gate-log format.

VERDICT: PASS

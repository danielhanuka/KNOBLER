# Checkpoint T75 — 2026-12-06 04:10 — Antigravity CLI, Gemini 4 Neon (High) (REVIEW)
## Done
- Clean rebuild at `bd6855d` and reran all acceptance tests (`media`, `notify`, `notify_sim`), full `cargo test -p knoblerd`, `cargo clippy -p knoblerd --all-targets -- -D warnings`, and `python3 scripts/plan.py scope T75`.
- Verified dependency pinning and licenses via `cargo metadata --format-version 1`.
- Ran 7 adversarial probes in an out-of-tree harness against `knoblerd::media` and `knoblerd::notify`.
- Wrote `evidence/T75/REVIEW.md` with verbatim outputs, 6 concrete reproducible defects, and final `VERDICT: FAIL`.
## Next
- Implementer to address Defects 1–6 listed in `evidence/T75/REVIEW.md`, add regression tests, and resubmit for review.
## Decisions
- Verdict is `FAIL` because Defects 1–4 are direct correctness/reliability bugs in the upload and notification outbox guarantees (duplicate `Input::Sent` premature death, deferred LIFO batch persistence, 0-byte upload `NotFound`, non-idempotent `finish` retry), plus replay fidelity (Defect 5) and JWT backward-clock caching (Defect 6).
## Open questions / blockers
- none
## How to verify what is done
- `cat evidence/T75/REVIEW.md` -> ends with `VERDICT: FAIL`
- `git status -s` -> only `evidence/T75/CHECKPOINT.md` and `evidence/T75/REVIEW.md` modified/added

## Attempt 2 (2026-12-06)
Fixed review Defects 1–6 (guard stale `Sent`; FIFO persist-before-next-send in `Notifier::run`; 0-byte finish; idempotent `finish` retry; replay `not_before`; JWT backward clock). Added regression tests in `tests/media.rs` and `tests/notify_sim.rs`. `cargo test -p knoblerd` all pass; clippy clean.

## Attempt 3 review — GPT-6 Luna (2026-12-06)
### Done
- Read `AGENTS.md`, task brief, task-evidence format, supervisor checks, prior review and implementation report. Current revision is `b1c87ae`; working tree reported clean before review.
### Next
- Rerun the three task acceptance clauses, followed by IOS-03, IOS-06, NTF-01 checks, adversarial probes, rebuild/clippy and scope.
### Decisions
- Treat this review independently of the earlier FAIL and retest every reported fix. Device-level checks cannot be established by local Rust tests; record as unverified unless a task-local test measures them.
### Open questions / blockers
- None identified yet.
### How to verify what is done
- `git rev-parse --short HEAD` -> `b1c87ae`
- `cargo test -p knoblerd --test media -- --nocapture` -> upload tests pass or expose defects.

### Acceptance clause 1 — interrupted upload resumes; hash matches
- `cargo test -p knoblerd --test media -- --nocapture` -> exit 0; `4 passed; 0 failed`, including resume/hash match and empty upload.
- Next: verify notification delivery/reconciliation behavior.

### Acceptance clause 2 — each notification is delivered or reconciled once
- `cargo test -p knoblerd --test notify -- --nocapture` -> exit 0; `3 passed; 0 failed` (retry, one accepted push, and reconciliation-once cases).
- `cargo test -p knoblerd --test notify_sim -- --nocapture` -> exit 0; `2 passed; 0 failed`, including 5,000 deterministic seeds.
- Next: verify ciphertext-only wire payload, then the separate requirement acceptance checks.

### Acceptance clause 3 — stub receives only ciphertext
- The `notify` integration test `stub_receives_only_ciphertext_and_delivers_once` passed: output includes `... ok`; full command/output recorded in `REVIEW.md`.
- The observed local stub timing was 21.1875 ms for this single run; it is not a p95/device measurement.
- Next: assess IOS-03, IOS-06 and NTF-01 acceptance claims against their local tests and target definition.

### Requirement IOS-03 — phone file/image appears in task with matching hash
- `cargo test -p knoblerd --test media interrupted_upload_resumes_and_hash_matches -- --exact --nocapture` -> exit 0; `1 passed`; verifies resumed opaque bytes are persisted with matching SHA-256 and read-back.
- Phone-originated file/image through task-visible RPC/client is not demonstrated by this library-level test; marked unverified, not inferred from the CAS test.
- Next: test missed-notice reconciliation.

### Requirement IOS-06 — locked-phone approval delivery and missed notice on open
- `cargo test -p knoblerd --test notify missed_notice_is_reconciled_once_on_open -- --exact --nocapture` -> exit 0; `1 passed`; simulated APNs rejection is returned once at reconcile and the next reconcile is empty.
- Locked-phone delivery and target latency are not established by a local stub; marked unverified.
- Next: compare notification latency against P22 and run a dedicated stub test.

### Requirement NTF-01 — event-to-notification p95 on both devices
- P22 from `docs/PERFORMANCE_TARGETS.md`: median ≤800 ms; p95 must not exceed 2× median, on owner's Mac/iPhone. This task's local stub has no device banner, and Mac local-notification path is not part of this APNs sender.
- `cargo test -p knoblerd --test notify stub_receives_only_ciphertext_and_delivers_once -- --exact --nocapture` -> exit 0; `1 passed`; one local event-to-APNs-accept sample was 16.683875 ms. This is not a p95/device measurement; full requirement remains unverified.
- Next: run adversarial stale-result probe and full rebuild/clippy/scope checks.

### Adversarial case — duplicate stale send results
- `cargo test -p knoblerd --test notify_sim duplicate_sent_does_not_burn_attempts_and_replay_matches_pending -- --exact --nocapture` -> exit 0; `1 passed`. This injects eight repeated transient `Sent` results after the only in-flight send ended and verifies attempts/state are unchanged.
- Next: clean rebuild and rerun full package tests, clippy and scope.

### Clean rebuild
- `cargo clean -p knoblerd && cargo test -p knoblerd -- --nocapture` -> exit 0; clean rebuild, 16 unit/integration tests pass, doc-tests 0; no failures.
- Next: run clippy and task scope checker.

### Review completion
- `cargo clippy -p knoblerd --all-targets -- -D warnings` -> exit 0, no warnings.
- `python3 scripts/plan.py scope T75` -> `14 files changed, 0 out of scope`.
- Repeated scope check after builds returned the same output. Current revision remains `b1c87ae`; only this checkpoint is shown as a tracked working-tree change before replacing `REVIEW.md`.
- Task-level acceptance clauses pass. IOS-03/IOS-06/NTF-01 device-level outcomes (phone-originated upload, locked-device delivery, and Mac/iPhone p95) are not measured by this local stub/library task; recorded as unverified in the review, not claimed.
- Wrote `evidence/T75/REVIEW.md`; verified it ends exactly with `VERDICT: PASS`. Final scope check: `14 files changed, 0 out of scope`.
### Next
- Stop; reviewer evidence is complete.

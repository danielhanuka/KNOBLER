# Checkpoint T129 — 2026-12-12 — Codex GPT-6
## Done
- Implemented daemon export.create with private staging and SEC-13 residual scan; implemented CLI create and offline restore, with Hebrew messages.
- Added daemon export and CLI refusal tests, including project, history, evidence, attachments, restore and scan. All acceptance clauses are unverified: Cargo could not create its target directory.
## Next
- Owner/supervisor: resolve the target-directory permission denial without bypassing the task sandbox, remove the out-of-scope Cargo.lock change, then run the acceptance tests and inspect failures before submission.
## Decisions
- Refuse an export containing detected secrets rather than alter journal or attachment hashes. Store::export and Store::restore retain their existing version and integrity checks.
## Open questions / blockers
- Cargo failed with `Operation not permitted (os error 1)` creating a target directory in the worktree. Cargo changed Cargo.lock outside task paths; it needs supervisor cleanup.
## How to verify what is done
- `cargo test -p knoblerd --test export -- --nocapture` -> unverified; permission denied before build.
- `cargo test -p kn --test export_errors -- --nocapture` -> unverified.
- `cargo test -p knoblerd --bin knoblerd` -> unverified.

## Reviewer pass
- Reran all three new tests and the manual CLI adversarial pass; all clauses verified. REVIEW.md written.

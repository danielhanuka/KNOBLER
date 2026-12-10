# Checkpoint T68 — 2026-12-06 04:15 IST — Grok 4.7 (reviewer)

## Done
- Reviewer rebuilt `knobler-policy` at `d38bbd2e3671335f5668bf9b9eb4e82095609a5c` with `CARGO_TARGET_DIR=/tmp/knobler-T68-review-target`.
- Accept clause, seeded corpus: `cargo test -p knobler-policy --test redact_acceptance -- --nocapture` — `seeded_secrets_corpus_zero_leaks_in_sim_provider_logs_and_export` ok (6/6 redact tests ok).
- Accept clause, false-positive rate: same run printed `files=110 lines=15505 bytes=637302 files_with_fp=1 findings=1 fp_rate_files=0.9091% fp_per_1k_lines=0.0645`. The one hit is `crates/knobler-store/src/tests.rs:369` `[openai-key]`.
- Accept clause, P37: release `one_megabyte_scan_meets_p37_performance_target` printed `samples_ms=[2.18, 2.20, 2.36] median_ms=2.20 max_ms=2.36` against 20 ms. Debug median on the same test was 20.49 ms; the test enforces 20 ms only in release.
- T09 regression: `cargo test -p knobler-policy --test acceptance` — 8 passed.
- Scope: `python3 scripts/plan.py scope T68` — `12 files changed, 0 out of scope`.
- Adversarial probe (separate `/tmp` binary, not part of the tree): ordinary private keys, known tokens, loaded `.env` values, Keychain verbatim/base64/uppercase percent-encoding, and same-line high-entropy assignments return Ask and the redacted preview does not contain the secret. Edge misses are listed in `evidence/T68/REVIEW.md`.
- `evidence/T68/REVIEW.md` written. Verdict PASS.

## Next
- Supervisor merges or returns the task. No implementer work remains for the Accept clauses.

## Decisions
- P37 is judged on the release measurement (median 2.20 ms). The debug binary is over 20 ms and the test allows that.
- Edge-case misses (lowercase percent-encoding, newline-split assignments, truncated PuTTY without `Private-MAC:`, JSON-escaped truncated PEM) are recorded as non-blocking defects. They do not fail the seeded corpus, the reported false-positive rate, or the release 1 MiB budget.

## Open questions / blockers
- none

## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/knobler-T68-review-target cargo test -p knobler-policy --test redact_acceptance -- --nocapture` -> 6 passed; false-positive line present; seeded test ok
- `CARGO_TARGET_DIR=/tmp/knobler-T68-review-target cargo test --release -p knobler-policy --test redact_acceptance one_megabyte_scan_meets_p37_performance_target -- --nocapture` -> median ≤ 20 ms
- `python3 scripts/plan.py scope T68` -> `0 out of scope`

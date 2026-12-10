# Checkpoint T42 — 2026-12-06 — review attempt 1, Grok 4.7
## Done
- Accept clause rerun: `role_contracts.py check` exit 0 (16 PASS); compiler unit tests 3/3 OK; T40 `Registry::dispatch` probe 2 passed (16 active, 16 refused and restored). Logs in `evidence/T42/review-logs/`.
- Adversarial registry probe passed: capability-label edit, deleted test, missing `tests:` list, retargeted test id, and a broken project overlay are all refused. Prefix/suffix edits stay active under T40 `contains`; `role_contracts.py check` refuses those same trees as stale or unexpected files.
- Scope: `114 files changed, 0 out of scope`. D-06 inventory matches all 16 roles. Fixtures 96/96.
- `evidence/T42/REVIEW.md` written. Verdict PASS.
## Next
- Supervisor merges after this PASS. Nested probe lock `harness/probes/t40-registry/Cargo.lock` is missing `knobler-proto` and fails `cargo metadata --locked`; regenerate that lock at merge.
## Decisions
- The implementer's redact-test BLOCKED note is outside this Accept. `CHECKS.txt` is already PASS. `ci.sh` was not rerun here.
- Registry tests ran from `evidence/T42/review-probe` because the sandbox cannot write the product `Cargo.lock`. Activation assertions are the product test; only the harness-root path differs.
## Open questions / blockers
- none
## How to verify what is done
- `evidence/T42/REVIEW.md` last line is `VERDICT: PASS`
- `evidence/T42/review-logs/t40-role-acceptance.txt` ends `EXIT:0` with 2 product tests passed and 1 adversarial test passed

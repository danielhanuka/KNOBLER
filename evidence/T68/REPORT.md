# Report T68 (attempt 2)

1. Task T68, security, phase 2, attempt 2, branch `task-T68`.
2. Attempt 1 could not run commands (PTY denied). Attempt 2 ran everything; verbatim output is in `evidence/T68/test-output.txt`.
3. Fix this attempt: CHECKS.txt showed `real_project_corpus_false_positive_rate_reported` failing at 1.82% of files. Cause: the PuTTY private-key matcher fired on the bare prefix literal `PuTTY-User-Key-File-` in `patterns.rs`. It now requires a real header (`PuTTY-User-Key-File-<digit>: `). Also merged identical clippy `if` branches in the entropy check (behaviour unchanged).

## Acceptance
- Seeded corpus, zero leaks in sim-provider payloads, logs, evidence, attachments and export: `cargo test -p knobler-policy` -> 6 `redact_acceptance` tests and 8 T09 tests pass (`test-output.txt`).
- False-positive rate on the real-project corpus (this repo, 110 files, 15505 lines, 637302 bytes): 1 file with a hit, 1 finding, 0.9091% of files, 0.0645 per 1k lines. The remaining hit is `crates/knobler-store/src/tests.rs:369`, the fixture `sk-knobler-FAKE-credential-...`. It has a real OpenAI-key shape, so I count it a true detection of a secret-shaped string and not a defect. The test limits are <=1% of files and <=0.5 per 1k lines.
- 1 MiB scan, release build: median 2.18 ms, max 2.21 ms (samples 2.15, 2.18, 2.21; the debug build, 20.66 ms, is not the gated build), against the 20 ms P37 target (from `test-output.txt`).
- `cargo clippy -p knobler-policy --all-targets -- -D warnings`: clean.
- `python3 scripts/plan.py scope T68`: 11 files changed, 0 out of scope.
- `sh scripts/ci.sh --fast`: not re-run by me; the supervisor reruns it. `unverified`.

## Files
Unchanged from attempt 1 apart from `crates/knobler-policy/src/redact/patterns.rs` (the two fixes above). See CHECKPOINT.md for the full list.

## Requests
None.

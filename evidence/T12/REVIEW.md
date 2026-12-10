# Review T12

Reviewer: claude-sonnet-5-5 (implementer: claude:opus). Built with CARGO_TARGET_DIR under $TMPDIR.

## Commands and observations
- `cargo test -p knobler-store -- --nocapture` -> `test result: ok. 8 passed; 0 failed` (20.12s), including `core06_export_restore_round_trip`, 50 SIGKILL trials, 50 MB round trip.
- Round trip line: `7 events, head 089ed861..., 2 attachments, table counts [7, 5, 4], Hebrew history readable` (matches REPORT).
- Corruption cases, all rejected: journal byte flip, truncation, attachment flip, attachment missing, extra attachment, extra file, version change, event count edit, rewritten history with forged checksum (`event hash chain`).
- `cargo clippy -p knobler-store --all-targets -- -D warnings` -> clean.
- `python3 scripts/plan.py scope T12` -> `9 files changed, 0 out of scope`.
- CHECKS.txt: PASS.
- Code read of `Store::restore` / `copy_snapshot`: checks layout, manifest, journal sha256, inventory, hash chain, attachment content BEFORE publishing; stages in a temp dir; refuses a non-empty destination (adversarial case reviewed in code, `snapshot destination is not empty`). Export copies only the journal and referenced attachments, so credentials cannot leak by construction; the test plants a fake secret and asserts it is absent.

## Acceptance
- Counts, hashes, readable Hebrew history match: pass.
- Corrupted archive rejected: pass.
- Re-pair list present (`provider-sign-ins, device-keys, device:iphone`), `credentials 0`, none contained: pass.

## Defects
None blocking. Minor: the "attachment missing" case returns a raw I/O error rather than an integrity error (still rejected, destination absent). Not verified by me: the open risk of a failed `Store::open` after publish (REPORT section 7), judged very unlikely.

VERDICT: PASS

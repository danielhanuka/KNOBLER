# Checkpoint T12 — 2026-12-06 — Claude Code, Opus 5.5 (attempt 3)
## Done
- Versioned export: `crates/knobler-store/src/snapshot.rs` writes `manifest.txt` (format line, journal SHA-256, event count, chain head, attachment hashes and sizes, re-pair list, `credentials 0`); `Store::export` returns the parsed `ExportManifest`; `Store::inventory()` added.
- Restore: layout, manifest grammar/version, journal checksum, inventory, hash chain and CAS checks before publishing; restored inventory rechecked.
- Clause "counts, hashes and readable history match": test `tests::core06_export_restore_round_trip` passes.
- Clause "corrupted archive is rejected": 9 corruption cases rejected, destination never created.
- Clause "lists credentials to re-pair and contains none": manifest re-pair list asserted; planted fake secret absent from every exported byte.
## Next
- Supervisor: run checks and independent review.
## Decisions
- Re-pair list = fixed classes `provider-sign-ins`, `device-keys` plus `device:<id>` for each `device.pair` event not followed by `device.revoke` (kinds follow the `device.pair|revoke` command family in docs/CONTRACTS.md).
- Build with `CARGO_TARGET_DIR` under `$TMPDIR` because the sandbox denies `target/` in the worktree.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=$TMPDIR/knobler-T12-target cargo test -p knobler-store -- --nocapture` -> 8 passed
- reviewer: all clauses rerun, PASS

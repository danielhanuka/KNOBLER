# Report T12

## 1. Task
T12 (storage, phase 1, attempt 3), branch `task-T12`, base revision `63af2c3`. Tool: Claude Code, model Opus 5.5 (`claude-opus-5-5`). Kept T07's backup/restore and attempt 1's manifest idea; replaced the manifest with a richer, strictly parsed one and added the CORE-06 test.

## 2. Environment
macOS 27.2.1 arm64; rustc 1.100.1 (20ddd0171 2026-11-25); cargo 1.100.1; bundled SQLite 3.51.3 (rusqlite 0.39.0, `backup` feature). No new dependencies.

Every command below was run with `CARGO_TARGET_DIR=$TMPDIR/knobler-T12-target` because the sandbox denies writes to `target/` in the worktree.

## 3. Acceptance
Test: `crates/knobler-store/src/tests.rs`, `core06_export_restore_round_trip`. It builds a fresh project: a Hebrew project title, a Hebrew step note with niqqud, an evidence receipt (144 033 bytes, so CAS), a 200 000-byte attachment on step completion, two device pairings with one revoked, and a fake credential file planted in the live data root. It exports through the SQLite online backup API (`Store::export`) and restores into an existing empty directory (`Store::restore`).

Command: `cargo test -p knobler-store core06 -- --nocapture` (full log: `evidence/T12/core06.log`)

### Clause: counts, hashes and readable history match. Result: **pass**
Asserted: restored `inventory()` equals the source (event count, chain head hash, attachment hashes and sizes, re-pair list). Row counts of `journal`, `entity_state` and `journal_search` are equal. `events_after(0)` is identical event for event, including every hash. Every payload is byte-equal. The Hebrew `search_text` is byte-equal. Hebrew FTS search (`שלב` finds the niqqud text, and `פרויקט חדש` matches) works on the restored root. The SHA-256 of each attachment file equals its address.
```
Round trip: 7 events, head 089ed86196fa153d009bad189678e4f7692589f744527fad74e9af3b9c2c1f94, 2 attachments, table counts [7, 5, 4], Hebrew history readable
test tests::core06_export_restore_round_trip ... ok
```

### Clause: a corrupted archive is rejected. Result: **pass**
Each case corrupts a fresh copy of the export. In every case restore returns an error and the destination does not exist afterwards:
```
Rejected (journal byte flipped): journal integrity failure: archive journal checksum
Rejected (journal truncated): journal integrity failure: archive journal checksum
Rejected (attachment byte flipped): journal integrity failure: attachment content
Rejected (attachment missing): No such file or directory (os error 2)
Rejected (extra attachment): journal integrity failure: archive attachment inventory
Rejected (extra file in archive): journal integrity failure: archive layout
Rejected (manifest version changed): journal integrity failure: archive version
Rejected (manifest event count edited): journal integrity failure: archive inventory
Rejected (history rewritten with forged checksum): journal integrity failure: event hash chain
```

### Clause: export lists credentials that must be re-paired and contains none. Result: **pass**
```
KNOBLER export v1
sha256 journal.sqlite3 bff96450cbd709a6acfddd2fa87e655672dec873e202bd2e729fefcaca92a3be
events 7
head 089ed86196fa153d009bad189678e4f7692589f744527fad74e9af3b9c2c1f94
attachment 83c0337c11dbab10bbe1617cbf48e3e0b0f29fc7e3532293f56ce261a5338661 144033
attachment fb1d8fabac622cd16fe7b9fb8bc6100515dc417bd56d036e496a49d4c20f63b8 200000
re-pair provider-sign-ins
re-pair device-keys
re-pair device:iphone
credentials 0
```
Asserted: the re-pair list is `[provider-sign-ins, device-keys, device:iphone]`. The revoked `old-mac` is not listed. The export holds exactly `attachments/`, `journal.sqlite3` and `manifest.txt`. The planted fake secret occurs in none of the exported bytes, and `credentials.json` is not present in the restored root.

### Regression and lint
- `cargo test -p knobler-store`: `test result: ok. 8 passed; 0 failed` (`evidence/T12/all-tests.log`). This includes T07's 50 SIGKILL trials and the 50 MB export round trip.
- `cargo clippy -p knobler-store --all-targets -- -D warnings`: exit 0 (`evidence/T12/clippy.log`).
- `cargo fmt -p knobler-store --check`: exit 0.
- `python3 scripts/plan.py scope T12` -> `2 files changed, 0 out of scope`. Why it says 2 rather than 3 is unverified; `git status --short` shows every modified path is inside `crates/knobler-store/**` and `evidence/T12/**`.

## 4. Fixtures
Generated inside the test; no fixture files are used. The fake secret is a non-credential literal (`sk-knobler-FAKE-...`), and it does not appear in the logs.

## 5. Files changed
- `crates/knobler-store/src/snapshot.rs`: `Inventory` and `ExportManifest` (render plus strict canonical parse), `Store::inventory`. `export` now returns the manifest. `restore` checks layout, version, journal checksum and inventory before copying, then rechecks the inventory after restore.
- `crates/knobler-store/src/lib.rs`: re-exports `EXPORT_FORMAT`, `ExportManifest`, `Inventory`.
- `crates/knobler-store/src/tests.rs`: `core06_export_restore_round_trip` and helpers.
- `evidence/T12/*`: this report, the checkpoint and the logs.

## 6. Requests
- `Operation not permitted` when cargo wrote `target/` in the worktree. Worked around legitimately with `CARGO_TARGET_DIR` under `$TMPDIR`; I did not bypass the sandbox.
- Contract note (no change requested): the contracts do not specify re-pair semantics. I chose fixed classes plus non-revoked `device.pair` entities. T28 (pairing) should emit `device.pair` and `device.revoke` journal kinds with the device ID as `entity_id`, or ask to change this.
- MEMORY: in supervised worktrees, cargo needs `CARGO_TARGET_DIR=$TMPDIR/...` because the sandbox denies `target/`.

## 7. Open risks
- If `Store::open` fails after `restore` publishes the destination (very unlikely, since everything is checked before copying), the destination is left populated rather than absent.
- SEC-13 secret scanning of exports belongs to a later task. This export carries no credentials by construction: only the journal and the attachments it references are copied.

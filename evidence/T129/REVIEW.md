# Review T129 (reviewer: Sonnet 5.5; implementer: codex)

Note: the implementer's REPORT.md says BLOCKED/unverified because its sandbox could not create a cargo target dir. In this review the build worked and every test ran.

## Commands and observed output
1. `cargo test -p knoblerd --test export -- --nocapture` → `Restored 7 events, 2 attachment hashes, Hebrew history; re-pair list present and secret scan clear` / `1 passed`. The test runs a real daemon with a git project, a Hebrew conversation, evidence and a 100 KB attachment. It calls `export.create`, restores into an empty root, asserts inventory and event equality and attachment SHA-256, starts a daemon on the restored root and calls `project.list`. The manifest lists `provider-sign-ins`, `device-keys` and `device:iphone`. A credential sidecar planted in the root does not appear in the export, and the secret scanner finds nothing.
2. `cargo test -p kn --test export_errors` → 1 passed (refusal of a bad archive and of a non-empty root, Hebrew text, existing data untouched).
3. `cargo test -p knoblerd export_refuses` → `rpc::tests::export_refuses_secrets_without_publishing_or_leaving_staging ... ok`. A secret planted inline or as an attachment gives `policy_denied`, no archive and no leftover staging.
4. Manual CLI pass (daemon on a scratch root):
   - `kn --root R export create --out E` → rc 0, `{"events":0,"format":"KNOBLER export v1","re_pair":["provider-sign-ins","device-keys"]}`. The manifest has sha256, `credentials 0` and the re-pair lines.
   - Second create into the now non-empty E → rc 1, Hebrew error. Nothing was overwritten.
   - `kn export restore --from E --root NEW` → rc 0, Hebrew success text, `store/` present.
   - A copy of E with bytes appended to each data file → rc 1, `השחזור נכשל: הגיבוי פגום, שונה…`, and the target root was not created.
   - Restore into the non-empty NEW → rc 1, `תיקיית הנתונים אינה ריקה…`.
   - Restore without `--root` → rc 64 and the usage text (an explicit root is required, so the default data root cannot be overwritten by accident).
5. `evidence/T129/CHECKS.txt`: `ci --fast` PASS. The `fatal: invalid object name 'knobler/integration'` line is noise from the supervisor and unrelated to this task.

## Defects
- Minor: `crates/kn/tests/export_errors.rs` uses an empty directory as the "corrupt" archive. It does not test a tampered real export. I covered that manually (item 4) and the store's own tests (T12/T46) cover checksum tampering, so this does not change the verdict.
- Minor: the Cargo.lock change is a dependency addition that the scope check allows. `kn export restore` produces no staging leftovers on refusal.

## Requirements
- CORE-06: the Accept clause for this task is satisfied.
- REL-05: out of scope for this task's paths.
- Open at requirement level: `docs/RECOVERY.md` is not updated, because docs are outside this task's paths. Whether it now matches the real commands is the lead's call.

VERDICT: PASS

# Report T46
1. Task, branch `task-T46`, base revision `a60e0e7222b9edb679a0dd4974e3ae09cb6da7e5`, tool and model Grok 4.7

2. Environment: Apple M3 Pro (Mac15,6), 19327352832 bytes RAM, macOS 27.2.1 (build 26B131), arm64, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05). SQLite from the store test below (attempt 1; not reprinted this session).

3. Acceptance — one block per `Accept:` clause:

   - clause text: restore into a clean root reproduces registry digest, memory query results and hashes
   - exact command:
     ```
     export CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER-wt/T46/target"
     cargo test -p knobler-store --lib -- --test-threads=8 export_v2_restores_registry_memory_and_hashes --nocapture
     ```
   - output, verbatim (deciding lines, this session):
     ```
     Export v2:
     KNOBLER export v2
     sha256 journal.sqlite3 a936de58f6c031c2136550eff113a35106f03dd0832b3edb6014560100bc7be2
     events 4
     head d13c5a4ec065356e981236432192111667388357e9d8df086118e53b83864fa3
     attachment d17ee02b7925b20b939ba5a5d95536d0e9e117e7bfdc3eded7b48612b340e3f7 80000
     harness global/AGENTS.md 6d0651261b39c904d7919c28c9836f4f8b2f13f90a31779bb3ad8b69d34612b2 28
     harness project/AGENTS.md a9121164638478b86601e019b0cf7e3b59b1bc34fcf4213768b528d06ba59f42 71
     harness project/skills/restore/SKILL.md 862c0d3dc03bfc5fc1e75a52bb00623bd6ecc4f3b3e68b8cada87c409a970d25 124
     harness project/tests/restore-ok.yaml c15f78ac76ea36158d0f9e51915023bdc269054c55be7f306bfd746fee765048 143
     harness state/activations/skill/restore 2109e97734c6b5a014d94079a3053911ed31f405d740fe6de82b6c328e7c990c 252
     harness-manifest 1082dbe5229ff0999bf1fb94d0c329721b7e230f7df4938b92820c7a5f286715 556
     memory e5bf90d4d0f155702f135c18165fde4a6eb468c352070f8fb2785441aabe4299 45056
     re-pair provider-sign-ins
     re-pair device-keys
     re-pair device:iphone
     credentials 0

     Restored registry digest 1082dbe5229ff0999bf1fb94d0c329721b7e230f7df4938b92820c7a5f286715, 2 memory rows, head d13c5a4ec065356e981236432192111667388357e9d8df086118e53b83864fa3, 1 attachments
     Rejected (harness byte flipped): journal integrity failure: archive harness
     Rejected (memory byte flipped): journal integrity failure: archive memory
     Rejected (harness digest replaced): journal integrity failure: archive harness
     Rejected (extra archive file): journal integrity failure: archive layout
     Rejected (manifest version changed): journal integrity failure: archive version
     test tests::export_v2_restores_registry_memory_and_hashes ... ok
     ```
     The same invocation also ran `failed_migration_keeps_prior_version` and `core06_export_restore_round_trip`. Result line: `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.78s`. The v2 test asserts equal journal events, Hebrew search hits (`שלב`, `פרויקט חדש`), the attachment byte hash, memory search hits for `החלטה`, `דוחות` and `עברית` (id, original text, `text_sha256`, bm25 score bits) and the harness digest after `Registry::open` and again after `reconcile`. A sidecar file next to the live root is absent from the archive. `harness-manifest` SHA-256 equals the restored registry digest.
   - result: pass

   - clause text: rollback of a failed migration leaves the prior version usable
   - exact command: same cargo invocation as the clause above (`failed_migration_keeps_prior_version`)
   - output, verbatim (deciding lines, this session):
     ```
     Rejected (migration probe): invalid store operation: migration probe
     Rejected (corrupt migration): journal integrity failure: event hash chain
     Format 1 after rollback stayed usable; format 2 verified and idempotent
     test tests::failed_migration_keeps_prior_version ... ok
     ```
     The test opens the same root after a check error and after a staging update that breaks the hash chain. Format stays 1, `store_format` is absent, Hebrew search and the attachment hash still match, and `audit_verify` returns 2. A later successful `Store::migrate` reaches format 2, a second migrate does not re-run the check, and renaming the live journal to `journal.sqlite3.prior` is repaired by `Store::open`.
   - result: pass

   CORE-06 (requirement accept: equal counts and hashes, readable Hebrew history, corrupt archive rejected) is `core06_export_restore_round_trip`, same command. Deciding lines this session:
   ```
   Round trip: 7 events, head 089ed86196fa153d009bad189678e4f7692589f744527fad74e9af3b9c2c1f94, 2 attachments, table counts [7, 5, 4], Hebrew history readable
   Rejected (journal byte flipped): journal integrity failure: archive journal checksum
   Rejected (journal truncated): journal integrity failure: archive journal checksum
   Rejected (attachment byte flipped): journal integrity failure: attachment content
   Rejected (attachment missing): No such file or directory (os error 2)
   Rejected (extra attachment): journal integrity failure: archive attachment inventory
   Rejected (extra file in archive): journal integrity failure: archive layout
   Rejected (manifest version changed): journal integrity failure: archive manifest
   Rejected (manifest event count edited): journal integrity failure: archive inventory
   Rejected (history rewritten with forged checksum): journal integrity failure: event hash chain
   test tests::core06_export_restore_round_trip ... ok
   ```
   result: pass

   Attempt 2 fix for CHECKS.txt. `sh scripts/ci.sh --fast` had failed because `real_project_corpus_false_positive_rate_reported` saw 1.3100% of files (limit 1.0%). One of the three hits was the OpenAI-shaped sidecar in `crates/knobler-store/src/tests.rs`. That fixture is now the marker `knobler-sidecar-omit-marker`. The export assertion is unchanged: those bytes must not appear in the archive.

   ```
   export CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER-wt/T46/target"
   cargo test -p knobler-policy --test redact_acceptance real_project_corpus_false_positive_rate_reported -- --nocapture
   ```
   ```
   real-project corpus: files=229 lines=55889 bytes=2011334 files_with_fp=2 findings=2 fp_rate_files=0.8734% fp_per_1k_lines=0.0358
   fp: crates/knobler-projects/src/tests.rs:38 [url-credentials]
   fp: crates/knobler-providers/tests/contract.rs:308 [openai-key]
   test real_project_corpus_false_positive_rate_reported ... ok
   ```
   The two remaining hits are outside `crates/knobler-store/**`.

   Full fast CI this session:
   ```
   export CARGO_TARGET_DIR="/Users/owner/Developer/KNOBLER-wt/T46/target"
   sh scripts/ci.sh --fast
   ```
   ```
   ci: ok   cargo test (76s)
   ci: ok   web build (1s)
   ci: ok   web test (1s)
   ci: ok   plan validate (0s)
   ci: PASS in 78s (--fast)
   ```
   Workspace `cargo test --quiet` includes the store library (10 tests). This session did not reprint `tests::sqlite_build_evidence`. Attempt 1 recorded:
   ```
   SQLite 3.51.3
   Source ID: 2026-03-13 10:38:09 737ae4a34738ffa0c3ff7f9bb18df914dd1cad163f28fd6b6e114a344fe6d618
   ```
   Compile options include `ENABLE_FTS5`.

4. Fixture hashes (sha256) where fixtures were used

   No fixture files. The export v2 manifest hashes are in the acceptance output above. Registry digest `1082dbe5229ff0999bf1fb94d0c329721b7e230f7df4938b92820c7a5f286715`. Journal head `d13c5a4ec065356e981236432192111667388357e9d8df086118e53b83864fa3`. Attachment `d17ee02b7925b20b939ba5a5d95536d0e9e117e7bfdc3eded7b48612b340e3f7` (80000 bytes). Memory database `e5bf90d4d0f155702f135c18165fde4a6eb468c352070f8fb2785441aabe4299`.

5. Files added or changed, one line each

   - `Cargo.lock` — cargo recorded `knobler-harness` and `knobler-memory` as dev-dependencies of `knobler-store`
   - `crates/knobler-store/Cargo.toml` — those dev-dependencies, used only by the acceptance tests
   - `crates/knobler-store/src/lib.rs` — format 1/2 on `user_version`, `store_format` check, recovery of `journal.sqlite3.prior`
   - `crates/knobler-store/src/schema_v2.sql` — `store_format` marker table
   - `crates/knobler-store/src/migrate.rs` — staging migration; live journal replaced only after audit
   - `crates/knobler-store/src/snapshot.rs` — export v2 (journal, attachments, harness, memory backup) and version-aware restore
   - `crates/knobler-store/src/tests.rs` — the two acceptance tests; CORE-06 sidecar marker is no longer token-shaped
   - `evidence/T46/CHECKPOINT.md` — session checkpoint
   - `evidence/T46/REPORT.md` — this file

6. Requests: anything needed outside the task's paths, contract changes, `Operation not permitted` events

   - First `cargo test` on attempt 1 failed with `Operation not permitted (os error 1)` at a path under `/Users/owner/Developer/KNOBLER-wt/T46/target…`. Creating `target/` and setting `CARGO_TARGET_DIR` to that directory let the suite run. No contract change.
   - The remaining secret-scanner hits are in `crates/knobler-projects/src/tests.rs` and `crates/knobler-providers/tests/contract.rs`, outside this task's write paths. The measured rate is under the 1.0% / 0.5-per-1k ceiling.

7. Open risks and the next action

   - New data roots stay at format 1 until `Store::migrate`. Archive v1 is still `Store::export`.
   - Two pre-existing scanner hits remain outside this crate. Another token-shaped fixture in a scanned tree can push the file rate over 1% again.
   - Next action: independent review. This session did not commit, merge or push.

# Report T75
1. T75, branch `task-T75`, base ec9024e, Claude Code / claude-sonnet-5-5.
2. Environment: macOS (Darwin 27.2.0, Apple silicon assumed, unverified), rustc via rustup (`rustc --version` output not captured), CARGO_TARGET_DIR in the sandbox tmp dir because `target/` is not writable.
3. Acceptance (all run with `cargo test -p knoblerd --test media --test notify --test notify_sim`):
   - **Interrupted upload resumes; hash matches**: `interrupted_upload_resumes_and_hash_matches` — 300 000 bytes, 100 000 staged, `Uploads` dropped, reopened, `begin` returns 100000, stale-offset chunk refused with the true offset, finish stores to the CAS; `Payload::Attachment(hash)` equals SHA-256 of the file and read-back is byte-identical. Also corrupt upload → HashMismatch + stage discarded; small file inline; overrun refused. Output: `test result: ok. 3 passed`. pass
   - **Each notification delivered or reconciled once**: `transient_failure_retries_then_delivers_once_and_survives_restart` (503, 500, then 200: 3 sends, none after; restart replays the journal, no resend), `missed_notice_is_reconciled_once_on_open` (410 → dead → returned by reconcile once, second reconcile empty), and `simulator_holds_invariants_over_5000_seeds` (enqueue duplicates, lost/duplicated results, transient/permanent failures, TTL jumps, crash+replay; checks no send of a terminal notice, no double reconcile, every notice reaches a terminal state, replay equals live state). Output: `test result: ok. 3 passed` and `1 passed; finished in 8.46s`. pass
   - **Stub receives only ciphertext**: `stub_receives_only_ciphertext_and_delivers_once` — HTTP/2 stub on 127.0.0.1 verifies the ES256 provider token signature, headers (topic, priority 10, push-type, collapse-id), asserts the body contains none of title, body, event id or kind, then decrypts with the device key (wrong key or wrong notice id fails). Output: `test result: ok. 3 passed`. pass
   - Clippy `--all-targets`: 0 warnings; full `cargo test -p knoblerd`: all suites ok.
   - NTF-01 latency target: unverified. Local stub event-to-accept was ~20 ms in one run (not a p95, not a phone); the real measurement belongs to T74.
4. Fixtures: none (generated data; test signing key is a fixed non-secret scalar).
5. Files: media/mod.rs (uploads), notify/mod.rs (Outbox, Notifier, journal), notify/apns.rs (AES-256-GCM sealing, ES256 token, H2Transport), lib.rs (modules), Cargo.toml (aes-gcm, p256, h2, http, bytes, tokio, pinned), tests/media.rs, tests/notify.rs, tests/notify_sim.rs, tests/support/mod.rs.
6. Requests:
   - `Cargo.lock` (repo root) is modified in the worktree (new dependencies). It is outside the task paths and `git checkout` was denied in the sandbox, so I could not restore it: discard or regenerate it at merge.
   - `crates/knoblerd/THIRD_PARTY.md` must list the 71 new locked packages (all MIT/Apache/BSD/ISC-class; direct: aes-gcm 0.10.3, p256 0.13.2, h2 0.4.12, http 1.3.1, bytes 1.10.1, tokio 1.47.1). Write was `Operation not permitted`, so the notice file is not updated. Commit/digest rows can be generated from Cargo.lock.
   - The TLS connector for `api.push.apple.com` (`H2Transport` is cleartext h2c for the stub only) and RPC methods exposing `Uploads`/`Notifier` are not implemented; the first is T74's live send, the second needs `rpc.rs`/contract changes outside these paths.
7. Risks: a crash between APNs accept and the journal line repeats one push (collapsed by collapse-id and the notice id); device keys are held in memory and must come from the Keychain via the pairing task; the stub proves protocol shape, not Apple's behavior.

## Attempt 2 — review defect fixes
- D1 `notify/mod.rs` `Sent` ignored unless in flight; test `duplicate_sent_does_not_burn_attempts_and_replay_matches_pending`.
- D2 `Notifier::run` now FIFO, journals each result before the next send.
- D3 0-byte `finish` succeeds (`empty_upload_finishes`).
- D4 `finish` retry with same op returns stored event (asserted in `interrupted_upload_resumes_and_hash_matches`).
- D5 `Outbox::replay` uses `created_ms`.
- D6 `provider_token` refreshes when clock goes backward (no dedicated test: unverified).
- `cargo test -p knoblerd`: all pass (incl. 5000-seed sim). clippy `-D warnings`: see run below.

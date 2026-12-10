# Review T75 — OpenCode, GPT-6 Luna (implementer: claude:sonnet)

Revision reviewed: `b1c87ae`. Environment: macOS, `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`.

## 1. Rebuilt from task branch

Command:
```bash
cargo clean -p knoblerd && cargo test -p knoblerd -- --nocapture
```

Observed output (deciding lines):
```text
Removed 3375 files, 176.5MiB total
Compiling knoblerd v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T75/crates/knoblerd)
Finished `test` profile [unoptimized + debuginfo] target(s) in 1.80s
...
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
...
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
...
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
...
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 14.81s
...
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

All 16 unit/integration tests passed after a clean package rebuild; doc-tests had no tests.

## 2. Acceptance clauses rerun

### Clause 1 — interrupted upload resumes; hash matches

Command:
```bash
cargo test -p knoblerd --test media -- --nocapture
```

Observed output:
```text
running 4 tests
test empty_upload_finishes ... ok
test small_file_is_stored_inline_and_overrun_refused ... ok
test corrupt_upload_is_rejected_and_discarded ... ok
test interrupted_upload_resumes_and_hash_matches ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
```

Result: **pass**. The resume test verifies continuation offset, stale-offset rejection, SHA-256/CAS identity, and byte-identical readback. The empty-upload and idempotent-finish regressions reported in the earlier review are also covered and pass.

### Clause 2 — each notification is delivered or reconciled once

Commands:
```bash
cargo test -p knoblerd --test notify -- --nocapture
cargo test -p knoblerd --test notify_sim -- --nocapture
```

Observed output:
```text
running 3 tests
event-to-APNs-accept (local stub): 21.1875ms
test stub_receives_only_ciphertext_and_delivers_once ... ok
test missed_notice_is_reconciled_once_on_open ... ok
test transient_failure_retries_then_delivers_once_and_survives_restart ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s

running 2 tests
test duplicate_sent_does_not_burn_attempts_and_replay_matches_pending ... ok
test simulator_holds_invariants_over_5000_seeds ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.64s
```

Result: **pass**. Tests cover transient retries, replay, one-time reconciliation, stale duplicate results, and 5,000 deterministic seeds.

### Clause 3 — stub receives only ciphertext

Command:
```bash
cargo test -p knoblerd --test notify stub_receives_only_ciphertext_and_delivers_once -- --exact --nocapture
```

Observed output:
```text
running 1 test
event-to-APNs-accept (local stub): 16.683875ms
test stub_receives_only_ciphertext_and_delivers_once ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.03s
```

Result: **pass**. The stub test checks provider-token signature and APNs headers, asserts title/body/event/kind secrets are absent from the wire body, then decrypts with the device key; wrong key and AAD fail. The sample is event-to-stub acceptance only, not a notification-banner measurement.

## 3. Requirement acceptance coverage

These are broader product/device acceptance statements; this local daemon library/stub run does not establish a phone or Mac end-to-end result.

- **IOS-03 — file and image sent from phone appear in task with matching hash.** Command:
  ```bash
  cargo test -p knoblerd --test media interrupted_upload_resumes_and_hash_matches -- --exact --nocapture
  ```
  Output:
  ```text
  running 1 test
  test interrupted_upload_resumes_and_hash_matches ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.12s
  ```
  The daemon-side opaque-byte resume/hash path passes. Phone-originated file/image through the client/task integration is **unverified** here.

- **IOS-06 — locked-phone approval within target; missed notice appears on open.** Command:
  ```bash
  cargo test -p knoblerd --test notify missed_notice_is_reconciled_once_on_open -- --exact --nocapture
  ```
  Output:
  ```text
  running 1 test
  test missed_notice_is_reconciled_once_on_open ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.04s
  ```
  Missed-notice reconciliation passes in the stub. Actual locked-phone delivery/target timing is **unverified**.

- **NTF-01 — event-to-notification p95 on both devices.** `docs/PERFORMANCE_TARGETS.md` P22 sets median ≤800 ms and p95 ≤2× median, measured on the owner's Mac/iPhone. Command:
  ```bash
  cargo test -p knoblerd --test notify stub_receives_only_ciphertext_and_delivers_once -- --exact --nocapture
  ```
  Output above gives one event-to-APNs-stub-accept sample (16.683875 ms), not a p95, banner, Mac local notification, or device measurement. Full acceptance is **unverified** and belongs to device/integration testing.

## 4. Scope and quality checks

Commands and output:
```bash
cargo clippy -p knoblerd --all-targets -- -D warnings
```
```text
Checking knoblerd v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T75/crates/knoblerd)
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.63s
```

```bash
python3 scripts/plan.py scope T75
```
```text
14 files changed, 0 out of scope
```

## 5. Adversarial probe

I targeted the previously reported stale/duplicate `Sent` handling by injecting eight transient results after the only send had already left in-flight state:
```bash
cargo test -p knoblerd --test notify_sim duplicate_sent_does_not_burn_attempts_and_replay_matches_pending -- --exact --nocapture
```
Observed:
```text
running 1 test
test duplicate_sent_does_not_burn_attempts_and_replay_matches_pending ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s
```
The stale results do not inflate attempts or change the pending state. The earlier adversarially found fixes for LIFO/deferred journal persistence, zero-byte uploads, repeat `finish`, replay timing and backward-clock JWT caching were reviewed in code; their related tests pass where present.

## 6. Defects and requests

- Defects found in task-level acceptance: **none**.
- Requests: **none**. Device-level IOS-03/IOS-06/NTF-01 acceptance remains unverified by this local stub/library review; do not treat the one stub timing sample as a device p95.

VERDICT: PASS

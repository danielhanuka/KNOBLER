# Report T60
1. Task, branch `task-T60`, base revision `3d6917828f7cf0b7b1130a1c6a058282bbe39c2d`, tool and model Grok 4.7. Attempt 2 found no CHECKPOINT, CHECKS, or REVIEW, so the crate was written from the brief.
2. Environment: macOS 27.2.1 (build 26B131), arm64, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05). `CARGO_BIN_EXE_knobler_browser` was unset while compiling the integration test, and the test binary was placed under `target/debug/build/.../out/`. Tests resolve the broker at `automation/browser/target/debug/knobler-browser`.

3. Acceptance — one block per `Accept:` clause:

   - clause: a headless fixture workflow runs, STOP halts it and a revoked grant is honored after reconnect; the live browser run is accepted at G5.
   - command: `cargo test --manifest-path automation/browser/Cargo.toml --offline -- --test-threads=8`
   - output (deciding lines; full log in `evidence/T60/test-output.txt`):
     ```
     test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.13s
     test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     TEST_EXIT:0
     ```
     The 15 integration tests cover the fixture workflow (`workflow-ok`, `second-page`, empty cookie jar), STOP of the worker plus two child processes (in-process and from a second `knobler-browser stop`), revoke on the same broker and after `Broker::open`, a sibling grant that still works, a grant reread between steps, halt until resume, read-only and missing grants, cookie export Ask, tainted page URL Ask, `..` URL denial, refusal of a path that looks like a Chrome profile, and an https grant that returns `live_deferred`.
   - command: `automation/browser/target/debug/knobler-browser accept`
   - output, verbatim (`evidence/T60/accept-output.txt`), exit 0:
     ```
     workflow: pass
     stop: pass
     revoke-reconnect: pass
     live-browser: unverified
     ```
   - command: `cargo clippy --manifest-path automation/browser/Cargo.toml --offline --all-targets -- -D warnings`
   - output: `Finished dev profile [unoptimized + debuginfo] target(s) in 0.49s`, exit 0.
   - result: pass for the fixture workflow, STOP, and revoke-after-reconnect. Live browser run: unverified (accepted at G5). `launch_live_browser` returns `LiveDeferred` and does not start a process.

4. Fixture hashes (sha256):
   - `84ebf3e49701da73e3d2cf0bddb223686c30dd762bf5a50e7d94d9d8d2c533df` `automation/browser/fixtures/site/index.html`
   - `b4bae4c97635942ce369e9754e0f93562b95aaf99e26806ca12fc51abe54cd09` `automation/browser/fixtures/site/next.html`
   - `c084bfda0aee0dbe6268eab7dda1b0669f1dd092e9fc95fc99d2a538004e10b3` `automation/browser/fixtures/other/index.html`

   Hebrew: owner-facing denials state what happened, what was preserved, and what to do next. URLs and ids are wrapped in U+2066 / U+2069. The revoke test checks the isolate, `fixture://site/index.html`, and `בוטלה`. `cookies.json` stays `[]\n`. No screen, clipboard, VoiceOver, or device pass was run: unverified for those checklist rows.

5. Files added or changed, one line each:
   - `automation/browser/Cargo.toml` — standalone package, no dependencies, empty `[workspace]` so the root manifest stays untouched
   - `automation/browser/Cargo.lock` — generated lock of that single package
   - `automation/browser/src/lib.rs` — crate root and CLI dispatch
   - `automation/browser/src/bin/knobler-browser.rs` — `accept`, `run`, `stop`, `resume`, `worker`
   - `automation/browser/src/accept.rs` — the three clauses plus the unverified live line
   - `automation/browser/src/broker.rs` — profile session, spawn, STOP, resume
   - `automation/browser/src/worker.rs` — step loop, grant reload, hold tree
   - `automation/browser/src/grant.rs` — origin grants, Allow / Ask / Deny
   - `automation/browser/src/profile.rs` — disposable profile, host-profile refusal, empty cookie jar
   - `automation/browser/src/fixture.rs` — in-memory fixture pages, no network
   - `automation/browser/src/workflow.rs` — owner-authored steps
   - `automation/browser/src/proc.rs` — process-group signal
   - `automation/browser/src/report.rs` — machine-readable result
   - `automation/browser/src/disk.rs` — atomic fsynced writes
   - `automation/browser/src/text.rs` — Hebrew owner messages
   - `automation/browser/fixtures/site/index.html` — home fixture
   - `automation/browser/fixtures/site/next.html` — second page
   - `automation/browser/fixtures/other/index.html` — second origin
   - `automation/browser/tests/accept.rs` — AUT-01 integration tests
   - `evidence/T60/CHECKPOINT.md` — resume point
   - `evidence/T60/REPORT.md` — this file
   - `evidence/T60/test-output.txt` — full `cargo test` log
   - `evidence/T60/accept-output.txt` — `knobler-browser accept` output

6. Requests: none for this task's paths. Playwright (Apache-2.0, pin in `KNOBLER-3-UPSTREAM.md`) was not adopted: the acceptance path is the offline fixture driver, and a browser-binary license inventory would also need `docs/THIRD_PARTY_NOTICES`, which this task cannot edit. No contract change. No `Operation not permitted`.

7. Open risks and the next action: the fixture driver is not a browser engine, and STOP was proven on `/bin/sleep` children in the worker's process group, not on a Chromium tree. A live driver must use that same group signal and the same disposable profile. The grant ledger is local to the profile; the daemon hash-chained audit is still the policy log when the broker is wired in. Next action: independent review, then the live browser run at G5.

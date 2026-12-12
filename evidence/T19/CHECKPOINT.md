# Checkpoint T19 — 2026-12-10 — Claude Code, claude-sonnet-5-5 (attempt 3)
## Done
- Read LEAD_NOTE (D-17 P-256) and REVIEW (BLOCKED on key type). Built `knoblerd`/`kn` from a read-only snapshot of `main` ac3eff5 (branch lacks T112 until the supervisor syncs).
- Phone side on P-256: `apps/ios/Features/Pairing/*` (keys, certificate, TLS channel, KCP transport, invitation/pairing), runtime and Status-tab pairing UI in `apps/ios/Features/Phone/*`.
- Clause "pair over the T109 TLS listener, same plan/status, revision-bound approve, STOP, refused after revoke, replay refused": `evidence/T19/run-tests.sh` with `KNOBLERD_BIN` -> 14 tests pass (host, loopback, software keys). Output `evidence/T19/test-output.txt`.
- Diff: only empty = empty; the daemon emits no diff event (REPORT request 1).
## Next
- Lead: sync main, run `swift test` and the device steps in REPORT.md section 3, record screenshots.
## Decisions
- No resend of a message whose answer was lost; only a daemon `replayed` hint triggers one re-sign (the approve is revision-bound anyway).
- Phone polls every 2 s because the daemon pushes nothing to phones and closes idle sockets after 5 s.
## Open questions / blockers
- Physical device, Secure Enclave, LAN, non-empty diff: unverified. Daemon requests 1-5 in REPORT.md.
## How to verify what is done
- `KNOBLERD_BIN=<knoblerd> evidence/T19/run-tests.sh` -> `Test run with 14 tests in 3 suites passed`, `iPhone SDK type-check: ok`
- `python3 scripts/plan.py scope T19` -> 0 out of scope

# Checkpoint T19 review — 2026-12-10 — Claude Code, claude-opus-5-5 (reviewer, attempt 4)
## Done
- Branch at 21cb75f contains main d64cfef (T112/D-17 merged). Fresh `cargo build -p knoblerd -p kn` (knoblerd sha256 f26c8e4abb47df48).
- Clause "Swift integration tests over the T109 TLS listener: same plan/diff/status, revision-bound approve, STOP, refused after revoke": rerun, 14/14 pass (`evidence/T19/review-test-output.txt`). Read the test: phone side is the app's own PhoneRuntime/KCPPhoneTransport/MacChannel (Network.framework mTLS) against `knoblerd --lan 127.0.0.1:0`.
- Adversarial (`evidence/T19/adversarial/`): impostor key with stolen record refused; tampered frame refused `bad_signature`; genuine device unaffected.
- Clause "`swift test` outside the sandbox, install on iPhone, approve/STOP/revoke on device": not runnable here (`sandbox_apply: Operation not permitted`).
## Next
- Lead: commands in REVIEW.md section 6.

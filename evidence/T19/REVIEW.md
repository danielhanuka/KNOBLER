# Review T19 — Claude Code, claude-opus-5-5 (implementer: claude:sonnet), attempt 4

1. Rebuilt from the task branch at `21cb75f`; `git merge-base --is-ancestor main HEAD` -> true (main `d64cfef`, includes T109 and T112/D-17 P-256 pairing).
   ```
   CARGO_TARGET_DIR=$TMPDIR/t19rev4-target cargo build -p knoblerd -p kn
   -> Finished `dev` profile [unoptimized + debuginfo] target(s) in 21.46s
   knoblerd sha256 prefix f26c8e4abb47df48
   ```
   Supervisor checks (`CHECKS.txt`): `CHECKS: PASS` (apps/mac SwiftPM skipped in the sandbox).

2. Accept clauses rerun by me

   - **Swift integration tests (`KNOBLERD_BIN` = fresh knoblerd) pair the app's client over the T109 TLS listener** — **pass** (host, loopback, software P-256 keys).
     `KNOBLERD_BIN=$TMPDIR/t19rev4-target/debug/knoblerd evidence/T19/run-tests.sh` -> exit 0 (full output `evidence/T19/review-test-output.txt`, sha256 prefix `c63828de831925d7`):
     ```
     iPhone SDK type-check: ok
     ✔ Test "pair; same plan, diff and status; one dispatch from two approvals; STOP; revoke refuses" passed after 18.699 seconds.
     ✔ Test run with 14 tests in 3 suites passed after 18.700 seconds.
     ```
     I read `apps/ios/Tests/KnoblerIOSTests/RealDaemonTests.swift`, `Features/Pairing/MacChannel.swift` and `PhoneTransport.swift`: the daemon is started with `--lan 127.0.0.1:0`; the "Mac" is a local Unix-socket `ManagerController`; the phone is the app's own `PhoneRuntime` -> `KCPPhoneTransport` -> `MacChannel` (Network.framework, TLS 1.3 only, client identity from the device key, Mac key pinned in the verify block, LAN-only address check). Pairing uses the daemon's `device.pair` answer. Unlike attempt 2 this is the real TLS listener, not a stand-in.
   - **same plan, diff and status as a local client** — pass for plan and status; diff equal but only empty = empty.
     ```
     T19 proposed mac:   planRev=1 events=4 plan=בהצעה rows=["work/S1/x", "COR", "evidence/S1/REPORT.md", "$0"] diffLines=0 run=-
     T19 proposed phone: planRev=1 events=4 plan=בהצעה rows=["work/S1/x", "COR", "evidence/S1/REPORT.md", "$0"] diffLines=0 run=-
     T19 after phone STOP mac:   planRev=2 events=7 plan=לאחר אישור ... run=נעצר
     T19 after phone STOP phone: planRev=2 events=7 plan=לאחר אישור ... run=נעצר
     ```
     `expectSame` compares rows, state label, canApprove, plan rev and digest, diff lines, run state, step count, project name and the non-`device.*` event list. Confirmed the implementer's claim that a non-empty diff cannot be produced: `grep -rn "step.reviewed\|step_reviewed" crates --include=*.rs` -> no output; only `apps/KnoblerKit/.../SessionState.swift:576` consumes it. A daemon change outside this task's paths (REPORT request 1).
   - **revision-bound approve** — pass: `T19 concurrent approve [mac, phone]: ["accepted", "refused stale_revision"]`, with exactly one `plan.approved` in the Mac's history asserted; `T19 phone-only approve: accepted`.
   - **STOP** — pass: `T19 after phone STOP` lines identical, `run=נעצר`, Mac `activeRun.state == .stopped` asserted. Reconnect after a phone drop catches up (`after reconnect` lines identical).
   - **refused request after revoke** — pass:
     ```
     T19 signed STOP after revoke: refused device_revoked
     T19 new TLS connection with the revoked key: refused
     T19 STOP after revoke: failure(KnoblerKit.KCPClientError.notConnected)
     ```
     The test also asserts no extra `run.stopped`, `pairedMac == nil`, the Hebrew revoked notice and that the pairing record is destroyed. Replay: `T19 replay: refused, next_seq=6`.
   - **`swift test` outside the sandbox; install on the paired iPhone; approve, STOP, revoke on the device, with evidence** — **not runnable here**:
     `cd apps/ios && swift test` -> `error: 'ios': Invalid manifest ... sandbox-exec: sandbox_apply: Operation not permitted`. No device evidence (screenshots, logs) exists in `evidence/T19/`. This is the lead's step per the Accept text.

3. Scope: `python3 scripts/plan.py scope T19` -> `20 files changed, 0 out of scope`.

4. Adversarial cases (mine): `evidence/T19/adversarial/AdversarialTests.swift`, runner `evidence/T19/adversarial/run.sh` (run-tests.sh plus this file, filtered), output `evidence/T19/adversarial/output.txt` (sha256 prefix `6cebd1f5dc05aaad`), against the same fresh knoblerd:
   ```
   R19 impostor key with stolen record: refused closed
   R19 tampered frame: refused MacRefusal(kind: "bad_signature", nextSeq: nil)
   R19 genuine device after attacks: accepted
   ✔ Test run with 1 test in 1 suite passed after 6.850 seconds.
   ```
   (1) a copy of the paired record (device id, Mac pin, sequence, address) with a different private key cannot get through TLS; (2) one flipped payload byte in a correctly signed `run.stop` is refused `bad_signature` and no `run.stopped` appears; (3) the genuine device still works afterwards.

5. Defects
   - None in this task's code found by me. Limits (not defects of these paths): diff parity is only shown for empty diffs because `knoblerd` emits no `step.reviewed` (REPORT request 1); every phone poll appends a `device.cursor` event (request 2); approval signatures/Face ID not on the approve path (request 4, T78); Secure Enclave key store, Keychain record store and iOS local-network behaviour are only type-checked, not run.

6. What the lead must run outside the sandbox (the only unchecked part of the Accept)
   ```
   cd /Users/owner/Developer/KNOBLER-wt/T19
   cargo build -p knoblerd -p kn
   cd apps/ios && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test     # expect 14 tests passed
   xcodegen generate
   xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS,id=<owner-iPhone-UDID>' -allowProvisioningUpdates DEVELOPMENT_TEAM=<team> build
   xcrun devicectl device install app --device <UDID> <KnoblerIOS.app>
   ```
   Then on the Mac `knoblerd --root ~/.knobler --lan <Mac LAN IP>:4733`; on the phone pair from the Status tab (`kn device pair ...` as in REPORT.md section 3), approve a plan proposed on the Mac, press STOP, run `kn device revoke --project P --device <id>`, confirm the phone's next refresh shows the revoked notice; record screenshots/logs under `evidence/T19/`. If all pass, this review becomes PASS.

Open at requirement level: IOS-01 non-empty diff parity (daemon diff event) and physical install; IOS-02 two physical devices; SEC-06 stolen-phone and approval-spoofing drills with Secure Enclave approval signatures (T78).

VERDICT: BLOCKED

Owner sign-off 2026-12-10 15:03: owner confirmed
VERDICT: PASS

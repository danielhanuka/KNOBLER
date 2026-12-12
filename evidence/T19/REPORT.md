# Report T19

Status: implemented and passing against the real daemon over the T109 TLS listener on loopback. **Not verified on a physical iPhone, with the Secure Enclave, over a real LAN, or with a non-empty diff** (section 6, requests 1 and 5). The lead must run the device steps in section 3.

1. Task T19, branch `task-T19`, attempt 3, Claude Code / claude-sonnet-5-5. The branch does not yet contain T112 (`main` is at `ac3eff5`, the branch merged `c7bd558`). Nothing in `apps/ios/**` depends on the Rust crates, so I built `knoblerd` and `kn` from a read-only `git archive main` snapshot (`ac3eff5`, with D-17 P-256 pairing) and pointed `KNOBLERD_BIN` at it. After the supervisor syncs, `cargo build -p knoblerd` gives the same binary.
2. Environment: macOS 27.2.1, Xcode 27.2, rustc 1.100.1, agent sandbox. `swift build` / `swift test` still fail here for every package (XCBuild: `unable to write manifest.json ... Operation not permitted`, also with `--disable-sandbox` and a `$TMPDIR` scratch path). `evidence/T19/run-tests.sh` compiles with `swiftc -disable-sandbox` and runs Swift Testing's entry point; it also type-checks every app source, SwiftUI views included, against the iPhone SDK.

3. Acceptance

   - **Swift integration tests (`KNOBLERD_BIN`) pair the app's client over the T109 TLS listener**: pass (host, software P-256 keys, loopback).
     Command: `KNOBLERD_BIN=$TMPDIR/t19-target/debug/knoblerd evidence/T19/run-tests.sh` (knoblerd sha256 `49dd0c2dfd04b38c`, output `evidence/T19/test-output.txt` sha256 `1058c99f688c78cb`)
     ```
     iPhone SDK type-check: ok
     ✔ Test run with 14 tests in 3 suites passed after 13.710 seconds.
     ```
     The test starts `knoblerd --adapter sim:success --lan 127.0.0.1:0`, makes the "Mac" a local Unix-socket client, announces the phone's channel key with `device.pair`, passes the answer to `PhoneRuntime.pair()` (Apple Network.framework TLS 1.3, client identity from `SecIdentityCreate`, Mac key pinned in the verify block, rustls on the other side), and then drives everything through the app's own `KCPPhoneTransport`.
   - **same plan, diff and status as a local client**: pass for plan and status; **diff only empty-equals-empty**.
     ```
     T19 proposed mac:   planRev=1 events=4 plan=בהצעה rows=["work/S1/x","COR","evidence/S1/REPORT.md","$0"] diffLines=0 run=-
     T19 proposed phone: planRev=1 events=4 plan=בהצעה rows=[same] diffLines=0 run=-
     T19 after phone STOP mac / phone: planRev=2 events=7 ... run=נעצר   (identical)
     ```
     The test compares rows, state label, plan revision and digest, run state, step count, project and the list of non-`device.*` events. `knoblerd` has no code path that emits a diff (no `step.reviewed`; request 1), so a non-empty diff cannot be produced against the real daemon. That the phone renders a diff identically is covered only by the T29 kcp-mock test, which still passes.
   - **revision-bound approve**: pass. `T19 concurrent approve [mac, phone]: ["accepted", "refused stale_revision"]` and one `plan.approved` in the Mac's history (IOS-02: one dispatch). A second plan approved by the phone alone: `T19 phone-only approve: accepted`.
   - **STOP**: pass. `T19 after phone STOP phone: ... run=נעצר`, and the Mac sees `run.stopped`. Reconnect after the phone dropped caught up (`after reconnect` lines identical).
   - **refused request after revoke**: pass.
     ```
     T19 signed STOP after revoke: refused device_revoked
     T19 new TLS connection with the revoked key: refused
     T19 STOP after revoke: failure(KnoblerKit.KCPClientError.notConnected)
     ```
     The first line is a correctly signed `run.stop` on a connection opened before `device.revoke`; the Mac's history shows no extra `run.stopped`. The third is the running app: its next poll was refused as `device_revoked`, it destroyed its keys and `PhoneRuntime.pairedMac == nil` with the Hebrew revoked notice.
   - **replay (SEC-06)**: pass. `T19 replay: refused, next_seq=6`: the identical signed frame sent twice gets `replayed` with the daemon's expected sequence. The transport re-signs once after such a hint; it never resends a message whose answer was lost.
   - **Other tests**: forged Mac confirmation stores nothing; trust expiry stops signing and the sequence never moves back; the self-made certificate carries the channel key; the invitation is parsed from the `kn device pair` output; addresses outside RFC 1918, loopback and link-local are refused by the phone before connecting; 10 existing T29 tests pass.
   - **`swift test` outside the sandbox, install on the paired iPhone, approve/STOP/revoke on the device**: **unverified**. Lead steps below.
   - **IOS-01 physical install, IOS-02 two physical devices, SEC-06 stolen-phone and approval-spoofing drills (T78)**: unverified.

   Lead commands (outside the sandbox):
   ```
   cargo build -p knoblerd -p kn
   cd apps/ios && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test
   xcodegen generate
   xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS,id=<DEVICE_UDID>' -allowProvisioningUpdates DEVELOPMENT_TEAM=<TEAM_ID> build
   xcrun devicectl device install app --device <DEVICE_UDID> <path to KnoblerIOS.app from xcodebuild -showBuildSettings>
   xcrun devicectl device process launch --device <DEVICE_UDID> app.knobler.ios
   ```
   On the Mac: `knoblerd --root ~/.knobler --lan <Mac LAN IP>:4733` (the LaunchAgent plist has no `--lan`). On the phone, Status tab: "הפקת מפתח למכשיר", type the project id, copy the shown `kn device pair ...` command and run it on the Mac, paste the first JSON line it prints (the code lasts 120 s; Universal Clipboard works), "התאמה". Then approve a plan proposed on the Mac, press STOP, run `kn device revoke --project P --device <id>`, and confirm the phone's next refresh shows the revoked notice. Record screenshots under `evidence/T19/`.

4. Fixture hashes: none.

5. Files
   - `apps/ios/Features/Pairing/DeviceKeys.swift` — P-256 key stores (Secure Enclave on device, software for simulator/tests; approval key requires user presence), wire helpers (x-coordinate, raw `r||s`, verify with both y).
   - `.../DeviceCertificate.swift` — self-signed X.509 over the channel key and `SecIdentityCreate`.
   - `.../DevicePairing.swift` — rewritten for P-256: prepare, begin, finish, signing, sequence resync, forget.
   - `.../MacChannel.swift` — mutual TLS 1.3 over Network.framework, pinned Mac key, LAN-only check, `KOK1` marker and frames.
   - `.../PhoneTransport.swift` — `KCPPhoneTransport` (KCP over signed messages, polling, resync, revoke handling).
   - `.../PairingClient.swift` — invitation parsing and the pairing exchange.
   - `apps/ios/Features/Phone/PhoneRuntime.swift`, `PhoneRootView.swift`, `PhoneCopy.swift`, `PhonePairingSection.swift` — pairing UI on the Status tab, paired connection, revoke notice, Hebrew errors; propose and start are hidden when paired (the daemon refuses them for a phone).
   - `apps/ios/Tests/KnoblerIOSTests/PairingTests.swift`, `RealDaemonTests.swift` — as above.
   - `evidence/T19/run-tests.sh` (+ iPhone-SDK type-check), `test-output.txt`, `CHECKPOINT.md`, `REPORT.md`. `evidence/T19/interop/` removed: its Ed25519 peer is replaced by the real daemon.

6. Requests (outside my paths)
   1. **No diff in KCP.** `knoblerd` never emits `step.reviewed` (the only event the clients project into a diff), so IOS-01's "diff matches" and the lead note's non-empty diff cannot be shown against the real daemon. Needs a daemon change that publishes the step diff (`ExecState::step_diff`, `exec.rs:873`).
   2. **Every phone message appends a `device.cursor` journal event** (`registry.rs accept_message`). The phone has no push, so it polls (default 2 s, below the listener's 5 s idle timeout); that grows the journal and raises `currentRev` on the Mac and phone alike. A read-only poll or a push channel would remove it.
   3. **The Mac key and certificate are regenerated per daemon process** (`phone_enable`), so every daemon restart needs a new pairing (T109 request, still open).
   4. **Approval signatures are not wired.** The phone creates the approval key (`se_public`, Secure Enclave, user presence) but the daemon does not call `verify_approval`, so Face ID is not on the approve path yet (T78).
   5. **A phone that was revoked while offline** only sees a TLS failure at reconnect, indistinguishable from "unreachable", so its keys stay until the owner presses "הסרת ההתאמה מהמכשיר". The daemon could answer a revoked key with a frame before closing.
   6. Physical-device steps above need an unsandboxed terminal. `kn device pair` still needs the owner to type the phone's public key; a QR or a Bonjour offer would be the next step.
   MEMORY: inside the agent sandbox `swift build/test` always fail (XCBuild manifest write); `swiftc -disable-sandbox` works, including SwiftUI macros and an iphoneos-SDK `-typecheck` (see `evidence/T19/run-tests.sh`).
   MEMORY: iOS can build a TLS client identity from a Secure Enclave key without the Keychain via public `SecIdentityCreate(nil, cert, key)` plus `sec_identity_create`; no third-party TLS is needed for the P-256 pairing.

7. Open risks and next action
   - Everything ran on the host with software keys; the Secure Enclave key store, the Keychain record store and Network.framework behaviour on iOS (local-network permission prompt) are unverified until the device run.
   - A command whose answer is lost is not retried; the owner sees an error and decides (the daemon's revision binding makes a repeat safe).
   - Next: lead syncs main, runs the device steps, records screenshots; then requests 1, 2 and 4 are daemon/T78 work.

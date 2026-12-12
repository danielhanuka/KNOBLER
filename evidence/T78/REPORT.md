# Report T78

BLOCKED (end to end only): the phone side is done and proven against the real T28 verifier, but a phone approval is **not yet enforced** in the running product, because the daemon's `plan.approve` for a paired phone never calls `verify_approval` and the Plan screen does not call the new approver. Both are outside `apps/ios/Features/Approve/**`. Exact changes in section 6.

1. Task T78, branch `task-T78`, base `eed17a4`, attempt 2 (no earlier evidence existed), Claude Code / claude-sonnet-5-5.
2. Environment: macOS 27.2 arm64, Xcode 27.2, Swift 6.4.2, cargo 1.100.1, agent sandbox. `swift build` fails here (`.build` write and manifest sandbox: "Operation not permitted"), so `evidence/T78/run-tests.sh` compiles with `swiftc -disable-sandbox` and runs Swift Testing, as T19 did. Software P-256 keys on the host; **no Secure Enclave, Face ID or device run** (unverified).
3. Acceptance
   - **approval without biometric fails**: pass on host. `ApprovalSigner` calls the gate first; a failing gate throws `biometricFailed`, signs nothing and keeps the pairing. The real verifier also refuses a proof flagged non-biometric and an unsigned one.
     Command: `TMPDIR=<writable> evidence/T78/run-tests.sh` (output `evidence/T78/test-output.txt`, sha256 `b38516c63acbb1b0`)
     ```
     T78 no biometric: signer throws biometricFailed; verifier: ERR BiometricRequired; unsigned: ERR Unsigned
     ```
     Hardware side (unverified): `BiometricDeviceKeyStore` creates the approval key with `.biometryCurrentSet`, so the Secure Enclave itself refuses to sign without Face ID/Touch ID and without passcode fallback. The existing `SecureEnclaveKeyStore` (T19) uses `.userPresence`, which accepts the passcode; it must be replaced (6c).
   - **a replayed signature fails**: pass (verifier).
     ```
     T78 accepted: OK; replayed identical signature: ERR Replayed
     T78 other digest: ERR Stale; other revision: ERR Stale; expired: ERR Expired; tampered: ERR BadSignature
     T78 revoked device: ERR Revoked
     ```
     The Swift bytes are accepted by `knobler-policy` `PairingRegistry::verify_approval` over a real pairing (Swift made the pair request, Rust confirmed, Swift verified it). A 120 s cap on lifetime is enforced by the signer; the verifier does not cap it (6a).
   - **key loss requires re-pairing**: pass on host.
     ```
     T78 key lost: keyLost, pairing record deleted, further signing: notPaired
     ```
     A missing or invalidated approval key (`errSecItemNotFound`, `errSecAuthFailed`, biometric set changed under `.biometryCurrentSet`) destroys the record and keys; the Hebrew notice says to pair again. A transient failure (locked device) keeps the pairing. Behaviour of the real Secure Enclave on enrollment change: unverified.
   - Device steps (Face ID prompt, enrollment change, STOP unaffected): unverified. Lead command outside the sandbox: `cd apps/ios && T78_VERIFIER=<built t78-verifier> swift test`, then `xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS,id=<device id>' -allowProvisioningUpdates build` and install as in `evidence/T19/REPORT.md`.
4. Fixtures: none. Verifier harness `evidence/T78/interop` (path deps on `knobler-policy`, own workspace, `Cargo.lock` copied from the repo).
5. Files
   - `apps/ios/Features/Approve/ApprovalSigning.swift` — `ApprovalWire.message` (matches `codec.rs approval_bytes`), `ApprovalSigner`, errors, key lookup that tells "lost" from "unavailable".
   - `.../BiometricGate.swift` — `LocalAuthenticationGate` (biometrics only), `ScriptedGate`, `BiometricDeviceKeyStore`.
   - `.../PhoneApproval.swift` — `PhoneApprover` (sign, then `plan.approve` with `se_device_id`, `se_expires_at`, `se_signature`), Hebrew `ApproveCopy`.
   - `.../ApproveButton.swift` — SwiftUI control.
   - `evidence/T78/tests/ApprovalTests.swift`, `run-tests.sh`, `interop/`, `test-output.txt`, `CHECKPOINT.md`.
6. Requests (outside my paths)
   a. **Daemon must verify** (`crates/knoblerd/src/rpc/phone.rs`, `phone_message`, T112/T109 owner): for a device session and `plan.approve` whose plan is `proposed` at the given `expected_rev`, require `se_signature`/`se_expires_at`, build `ApprovalProof { plan_digest: stored digest, revision: expected_rev, expires_at, device_id: message.device_id, biometric: true, signature }` and call `registry.verify_approval(store, &proof, stored_digest, current.rev, now, op)` before `handle`; answer `policy_denied` otherwise; refuse `expires_at - now > 120`. Without this an unsigned phone approval is still accepted today (also T19 request 4). The daemon's own `plan.approve` ignores the extra payload fields, so the phone change is safe to ship first.
   b. **Wire the UI** (`apps/ios/Features/Phone/PhoneRootView.swift`, `PhoneRuntime.swift`): when `pairedMac != nil`, `PhonePlanView` shows `ApproveWithBiometricButton(controller:approver:enabled:)` instead of the confirmation-dialog approve; `PhoneRuntime` builds `PhoneApprover(signer: ApprovalSigner(pairing: pairing, gate: LocalAuthenticationGate()))`.
   c. **Key store** (`apps/ios/App/KnoblerApp.swift` or the `PhoneRuntime` default): `DevicePairing(store: KeychainPairingStore(), keys: BiometricDeviceKeyStore())`. Phones paired before this change hold a `.userPresence` key and must pair again.
   d. **Info.plist** (`apps/ios/Support/Info.plist`, `project.yml`): add `NSFaceIDUsageDescription` (Hebrew); without it Face ID is refused on device.
   e. `PairingError.storage` from `SecureEnclaveKeyStore.load` for any failure is too coarse; Approve uses its own lookup and does not depend on it.
7. Open risks and next action
   - The `biometric` flag in `ApprovalProof` is self-asserted by the phone; the real guarantee is the Secure Enclave access control, which only the device run can show.
   - A retry within the same second reproduces the same signed message and is refused as a replay; the next second works.
   - Next: lead or the T19/T112 owners apply 6a–6d, then run the device steps and record screenshots in `evidence/T78/`.

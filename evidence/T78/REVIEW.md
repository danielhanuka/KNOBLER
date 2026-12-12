# Review T78 — Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch at c432762

`evidence/T78/CHECKS.txt` (supervisor): `sh scripts/ci.sh --fast` exit 0, `CHECKS: PASS`.

My own rebuild, run from a clean scratch TMPDIR so nothing the implementer built was reused:

```
TMPDIR=/private/tmp/claude-501/s/648748911875/scratchpad/t78 bash evidence/T78/run-tests.sh
```

The script builds the `knobler-policy` verifier harness (`evidence/T78/interop`, offline), type-checks KnoblerKit plus every `apps/ios/Features/**` file and `App/KnoblerApp.swift` against the iPhone SDK (`arm64-apple-ios17.0`), then compiles and runs the Swift Testing suite on the macOS host. Result:

```
✔ Test run with 6 tests in 1 suite passed after 0.510 seconds.
```

`swift build`/`swift test` cannot run in this sandbox (SwiftPM `.build` writes are denied), so the run uses `swiftc -disable-sandbox` in the same way as T19. The keys are software P-256 keys. Nothing ran on a device, and the Secure Enclave and Face ID were not exercised (**unverified**).

## 2. Accept clauses, rerun by me

The tests drive the real T28 verifier (`PairingRegistry::verify_approval`) over a real pairing. Swift made the pair request, Rust confirmed it, and Swift verified the confirmation. I read `tests/ApprovalTests.swift` and `interop/src/main.rs`. The harness passes the proof unmodified to `verify_approval` and does not stub any result.

- **Approval without a biometric fails: pass (host).**
  ```
  T78 no biometric: signer throws biometricFailed; verifier: ERR BiometricRequired; unsigned: ERR Unsigned
  ```
  `ApprovalSigner.sign` calls `gate.authenticate` before it looks up the key. `LocalAuthenticationGate` uses `.deviceOwnerAuthenticationWithBiometrics` with no passcode fallback. On a device, the approval key is created with `[.privateKeyUsage, .biometryCurrentSet]` (`BiometricGate.swift:57`). Hardware enforcement is unverified.
- **A replayed signature fails: pass.**
  ```
  T78 accepted: OK; replayed identical signature: ERR Replayed
  T78 other digest: ERR Stale; other revision: ERR Stale; expired: ERR Expired; tampered: ERR BadSignature
  T78 revoked device: ERR Revoked
  ```
- **Key loss requires re-pairing: pass (host).**
  ```
  T78 key lost: keyLost, pairing record deleted, further signing: notPaired
  ```
  A transient `keyUnavailable` error keeps the pairing, and the test asserts this. On a device, key loss is detected through `errSecItemNotFound`/`errSecAuthFailed` or a failed `SecKeyCreateSignature`. This was not observed on hardware (**unverified**).

## 3. Scope

```
$ python3 scripts/plan.py scope T78
12 files changed, 0 out of scope
```

## 4. Adversarial probes

These ran in a scratch copy at `/private/tmp/claude-501/s/648748911875/scratchpad/mut`. The worktree was not changed.

- **Mutation: skip the biometric gate.** I replaced `try await gate.authenticate(...)` with `BiometricProof(context: nil)`. The test caught it:
  `✘ Test "approval without a biometric signs nothing" ... Expectation failed: an error was expected but none was thrown`.
- **Mutation: do not destroy the pairing on key loss.** I replaced `try? pairing.forget()` with a no-op. The test caught it with 3 issues: the record is not nil, `keyLost` is thrown instead of `notPaired`, and `pairing.sign` succeeds.
- **Replay with a fresh ECDSA signature over the same message.** I signed twice in the same second. The two signatures differed, and the verifier accepted only the first: `PROBE resign: sigs differ=true first=OK second=ERR Replayed`. Replay protection is keyed on the message, not on the signature bytes.
- **Signature presented under another device id:** `ERR UnknownDevice`.
- **Long-lived approval.** I signed a message with a 1-year `expires_at` directly with the key, bypassing the signer's 120 s cap. The verifier answered `OK`. The phone signer caps the lifetime, but the T28 verifier does not. This is outside T78's paths, and the implementer disclosed it in REPORT 6a.

## 5. Defects

1. **The REPORT and CHECKPOINT claim a file that does not exist.** `evidence/T78/REPORT.md` §5 and `CHECKPOINT.md` "Done" list `apps/ios/Features/Approve/ApproveButton.swift` ("SwiftUI control"). The file is not in the tree, and `git log --all -- apps/ios/Features/Approve/ApproveButton.swift` is empty. Request 6b refers to `ApproveWithBiometricButton(...)`, which is not defined anywhere. This is an inaccuracy in the evidence and does not affect any Accept clause. Before 6b is applied, the lead must either have the control written or change 6b to use `PhoneApprover` directly.
2. **Not enforced in the product yet (outside paths, disclosed).** `PhoneApprover`, `ApprovalSigner` and `BiometricDeviceKeyStore` are not referenced outside `Features/Approve`. In the daemon, phone `plan.approve` does not call `verify_approval`. Until REPORT requests 6a–6d are applied, a paired phone can still approve without a signature. The lead must route these requests (daemon `crates/knoblerd/src/rpc/phone.rs`, Phone UI wiring, key store default, `NSFaceIDUsageDescription`).
3. **The verifier does not cap lifetime (T28 side).** See §4. It needs a lifetime cap (≤120 s), either in `verify_approval` or in the daemon call site (6a).

## Open at requirement level (SEC-12)

- Run on a device: Face ID prompt, refusal without a biometric enforced by the Secure Enclave, and key invalidation after an enrollment change. These are outside this sandbox. The lead command, from REPORT §3: `cd apps/ios && T78_VERIFIER=<built t78-verifier> swift test`, then `xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS,id=<device id>' -allowProvisioningUpdates build`.
- Daemon-side rejection of unsigned or expired phone approvals, and the UI wiring (requests 6a–6d).

On the host, all three Accept clauses within `apps/ios/Features/Approve/**` hold against the real verifier, and the tests catch both mutations. The defects above are in the evidence text or outside this task's paths.

VERDICT: PASS

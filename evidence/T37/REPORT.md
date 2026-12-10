# Report T37
1. Task T37, branch `task-T37`, base `cbaca9d2f4dfde2bfc7b5182191e9c3057c91e1a`, HEAD `679d8365f4985712c6aede02fc0c9de94fe7867c` plus the uncommitted expiry fix, tool Grok 4.7. Attempt 5, after review FAIL.

2. Environment: Apple M3 Pro, 18 GB, arm64, macOS 27.2.1 (26B131). Swift 6.4.2 (swiftlang-6.4.2.1.9), SDK `/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk`, target `arm64-apple-macosx14.0`. This session compiled with `swiftc`. `swift build` was not rerun.

3. Acceptance

### Event-to-notification p95 within `docs/PERFORMANCE_TARGETS.md` (NTF-01, Mac)
- Clause: P22 median ≤ 800 ms. The same file says p95 must not exceed 2× the median target, so p95 ≤ 1600 ms. iPhone APNs is outside `apps/mac/Features/Notify/**` (T74).
- Command: rebuild `KnoblerMac` and `T37Harness` with `swiftc` (commands below), copy the binary into `.build/t37-manual/T37Harness.app/Contents/MacOS/T37Harness`, then run it. Exit 0. Full output is `evidence/T37/acceptance.log`. A second run of the same binary also exited 0; the numbers below are the logged run.
- Deciding lines:

```
CLAUSE PASS: event-to-notification p95
repetition 1 median_ns=2875 p95_ns=3125 median_ms=0.0029 p95_ms=0.0031
repetition 2 median_ns=2667 p95_ns=3000 median_ms=0.0027 p95_ms=0.0030
repetition 3 median_ns=2625 p95_ns=2917 median_ms=0.0026 p95_ms=0.0029
median_of_medians_ns=2667 median_of_medians_ms=0.0027 worst_p95_ns=3125 worst_p95_ms=0.0031
budget_median_ms=800 budget_p95_ms=1600 source=P22 and p95<=2x median target in docs/PERFORMANCE_TARGETS.md
CLAUSE UNVERIFIED: UserNotifications banner delivery
authorizationStatus=0. Requesting authorization would prompt. In-process delivery is the measured p95 clause.
```

- Result: pass for the in-process handoff (classify, draft, recording poster, `CLOCK_UPTIME_RAW`, 3×(20 warmup + 200 samples)). Median of medians 0.0027 ms, worst p95 0.0031 ms. Banner delivery is unverified: `UNAuthorizationStatus` is 0 (`notDetermined`). Requesting authorization would prompt.

### Approval from a notification is bound to the plan digest and signed after Touch ID (SEC-12)
- Clause: high-risk approval is signed after Touch ID over plan digest, revision, and expiry. Unsigned, replayed, or expired approval is rejected. Approval without biometric fails.
- Review defect fixed: `MenuBarHelper.approve` used the clock from before `biometric.evaluate`. It now reads `clock.unix()` again after that await and returns `.rejected(.expired)` before `signer.sign` and `plan.approve` when `now >= draft.expiresAt`. `sign` and `verify` take that post-await instant. The pre-prompt check remains, so an already-expired plan does not ask for Touch ID.
- Same command and log.
- Deciding lines:

```
CLAUSE PASS: approval is bound to that notification's plan digest and revision
digest=3232323232323232323232323232323232323232323232323232323232323232 rev=12 replay=Optional(Swift.Result<(), KnoblerMac.ApprovalVerifyError>.failure(KnoblerMac.ApprovalVerifyError.replayed))
CLAUSE PASS: approval without biometric fails and does not sign
outcome=rejected(KnoblerMac.ApprovalVerifyError.biometricRequired) keySigns=0 enclaveSigns=0 commands=0
CLAUSE PASS: unsigned, replayed, expired and mismatched approvals are rejected
unsigned=failure(KnoblerMac.ApprovalVerifyError.unsigned) biometricFlag=failure(KnoblerMac.ApprovalVerifyError.biometricRequired) bad=failure(KnoblerMac.ApprovalVerifyError.badSignature) stale=failure(KnoblerMac.ApprovalVerifyError.stale) expired=failure(KnoblerMac.ApprovalVerifyError.expired) first=success() replayed=failure(KnoblerMac.ApprovalVerifyError.replayed) expiredAction=rejected(KnoblerMac.ApprovalVerifyError.expired)
CLAUSE PASS: approval that expires during Touch ID is rejected before signing
outcome=rejected(KnoblerMac.ApprovalVerifyError.expired) clock=1700000500 expires=1700000050 sent=0 keySigns=0 enclaveSigns=0
CLAUSE PASS: canonical approval bytes match KNOBLER se-approval v1
hex=4b4e4f424c45522073652d617070726f76616c207631000000000000000020abababababababababababababababababababababababababababababababab000000000000000800000000000000070000000000000008000000006553f100000000000000000b6d61632d6d656e75626172
CLAUSE UNVERIFIED: Touch ID and Secure Enclave probe (no prompt)
canEvaluate=false biometryType=1 error=com.apple.LocalAuthentication -4 secureEnclaveAvailable=true. Live Touch ID was not prompted; the production gate is TouchIDBiometricGate and the enclave signer is AppleSecureEnclaveSigner.
```

- Result: pass for binding, replay, pre-prompt expiry, expiry during the biometric await, stale digest, unsigned, and biometric refusal. The during-await case starts the clock at `1700000000`, sets `expires_at` to `1700000050`, and moves the clock to `1700000500` inside `ScriptedBiometricGate.duringEvaluation`. Outcome is `rejected(.expired)`, `plan.approve` is not sent, and both sign counts stay 0.
- Live `LAContext.evaluatePolicy` was not run. This session's probe returned `canEvaluate=false` with LocalAuthentication error `-4` (`LAError.systemCancel`) and `SecureEnclave.isAvailable` true. A prior session's probe reported `canEvaluate=true`; the probe code was not changed. Production types remain `TouchIDBiometricGate`, `KeychainApprovalKey`, and `AppleSecureEnclaveSigner`.

### Menu-bar presence: Approve, Stop, and Open with the main window closed (MAC-11)
- Same command and log.
- Deciding lines:

```
CLAUSE PASS: login item inside the app bundle and menu-bar-only launch
choice=Optional(KnoblerMac.LoginItemChoice.embedded(bundleIdentifier: "app.knobler.mac.notify", relativePath: "Contents/Library/LoginItems/KnoblerNotify.app")) mounted=true windowOpen=false
CLAUSE PASS: subscription stays up and delivers while the main window is closed
arrived=true active=true cancelled=false windowOpen=false
CLAUSE PASS: Approve, Stop and Open work from a notification with the window closed
opened=opened stopped=stopped approved=approved(KnoblerMac.ApprovalProof(planDigest: 32 bytes, revision: 8, expiresAt: 1700000120, deviceId: "mac-menubar", biometric: true, signature: Optional(64 bytes), secureEnclaveSignature: Optional(64 bytes))) digest=1111111111111111111111111111111111111111111111111111111111111111 windowOpen=false
CLAUSE PASS: AppKit status item
mounted=true
CLAUSE PASS: registry install keeps the menu-bar slot and builds a view
before=Optional(KnoblerMac.FeatureAvailability.planned(taskID: "T37")) activeBefore=["chat", "diff", "history"] after=Optional(KnoblerMac.FeatureAvailability.active) placement=Optional(KnoblerMac.FeaturePlacement.menuBar)
```

- Result: pass for the helper once `start` has been called. `--knobler-menu-bar` forces `mainWindowOpen=false`, the subscription task stays active, and Approve / Stop / Open run from that state. `SMAppService.register()` was not called. The embedded login-item bundle is not in the app yet (Requests). `apps/mac/App` does not call `NotifyIntegration.startIfNeeded()`.

### Existing Mac tests
- Command:

```
swiftc -typecheck -enable-testing -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -F /Library/Developer/CommandLineTools/Library/Developer/Frameworks -framework Testing \
  -load-plugin-library /Library/Developer/CommandLineTools/usr/lib/swift/host/plugins/testing/libTestingMacros.dylib \
  -I .build/t37-manual -L .build/t37-manual -lKnoblerMac -lKnoblerKit \
  apps/mac/Tests/KnoblerMacTests/*.swift
```

- Output: `TYPECHECK_EXIT:0`
- Result: typecheck pass. `swift test` execution is unverified.

### Hebrew (HEB-01) on the menu, notifications, and rejection copy
- Copy was not changed in this attempt. Harness: `staticClean=true approvalBodyIsolated=true`.
- Caret, selection, VoiceOver, Dynamic Type, dark mode, and a physical screenshot: unverified.

Build and run command (the shell that produced `acceptance.log`):

```bash
SDK="$(xcrun --sdk macosx --show-sdk-path)"
OUT="/Users/owner/Developer/KNOBLER-wt/T37/.build/t37-manual"
MAC_SRCS=($(find apps/mac/Features -name '*.swift' | sort))
swiftc -module-name KnoblerMac -enable-testing -emit-module -emit-library \
  -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerKit -O -g -wmo \
  -o "$OUT/libKnoblerMac.dylib" -emit-module-path "$OUT/KnoblerMac.swiftmodule" \
  "${MAC_SRCS[@]}"
swiftc -parse-as-library -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit \
  -Xlinker -rpath -Xlinker "$OUT" -O -g \
  -o "$OUT/T37Harness" evidence/T37/harness/Sources/main.swift
mkdir -p "$OUT/T37Harness.app/Contents/MacOS"
cp "$OUT/T37Harness" "$OUT/T37Harness.app/Contents/MacOS/T37Harness"
DYLD_LIBRARY_PATH="$OUT" "$OUT/T37Harness.app/Contents/MacOS/T37Harness"
```

`libKnoblerKit.dylib` in `$OUT` was left from the earlier session. KnoblerKit sources were not changed. Both `swiftc` commands printed exit 0 (`KNOBLERMAC_EXIT:0`, `HARNESS_COMPILE_EXIT:0`).

4. Fixture hashes: none. No fixture file was an input. The during-await vector is computed in the process: digest `0x11`×32, revision 3, start `1700000000`, `expires_at` `1700000050`, clock after evaluate `1700000500`. The canonical vector (digest `0xab`×32, revision 7, expires `1700000000`, device `mac-menubar`) is also computed in the process. Hex is in the log above.

5. Files changed in this attempt:
- `apps/mac/Features/Notify/MenuBarNotifier.swift` — second clock read after Touch ID, before sign and `plan.approve`.
- `apps/mac/Features/Notify/ApprovalBinding.swift` — `ScriptedBiometricGate.duringEvaluation`, so a test can move the clock inside `evaluate`.
- `apps/mac/Features/Notify/NotifyFeatureModule.swift` — acceptance clause for expiry during Touch ID.
- `evidence/T37/acceptance.log`, `evidence/T37/CHECKPOINT.md`, `evidence/T37/REPORT.md`.

Files already on the branch, unchanged this attempt: `NotifyCopy.swift`, `evidence/T37/harness/**`, `evidence/T37/CHECKS.txt`, `evidence/T37/REVIEW.md`, `evidence/T37/review-harness.log`, `evidence/T37/review-adversarial.log`.

6. Requests:
- `apps/mac/App/KnoblerApp.swift` must call `NotifyIntegration.startIfNeeded()` (or `knobler_notify_bootstrap`) on launch. Grep of `apps/mac` shows the call only inside `apps/mac/Features/Notify/NotifyFeatureModule.swift`.
- `apps/mac/project.yml` must embed `Contents/Library/LoginItems/KnoblerNotify.app` with bundle id `app.knobler.mac.notify`, and that helper must launch the same binary with `--knobler-menu-bar`. Until the bundle exists, `LoginItemLocator` selects `SMAppService.mainApp`.
- MEMORY: SwiftPM `Features/` cannot contain ObjC beside Swift; menu-bar autostart has to be an explicit call from the app entry.
- MEMORY: `UNUserNotificationCenter.current()` aborts when the process bundle is not an `.app`.
- MEMORY: `NSApp.setActivationPolicy` traps in a headless non-app process; call it only for a real login-item launch.

7. Open risks and the next action
- The helper does not run in Knobler until the app calls `startIfNeeded`. A missing menu bar on a normal launch is that missing call.
- Banner latency and a real Touch ID approval are unverified. The passing p95 is the in-process handoff.
- `se_p256_signature` is produced here. Daemon acceptance of the Ed25519 proof stays in T28.
- Next action: reviewer reruns the harness. The expiry-during-biometric line must show `sent=0` and `keySigns=0` with `clock` past `expires`.

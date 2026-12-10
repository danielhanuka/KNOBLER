# Review T37 (second review, after attempt 5)

The earlier FAIL defect (expiry passing during the Touch ID await still signed and sent `plan.approve`) is fixed. Everything else holds.

1. Defect confirmed fixed: `apps/mac/Features/Notify/MenuBarNotifier.swift` `approve` (about lines 586-600) now rereads `clock.unix()` after `biometric.evaluate`, rejects with `.expired` when `now >= expiresAt`, and signs and verifies with that later `now`.

2. Rebuild: fresh `swiftc` of `apps/mac/Features` into `.build/t37-review` (arm64-apple-macosx14.0, -O, -enable-testing) and the harness; both exit 0. Run: `DYLD_LIBRARY_PATH=.build/t37-review .build/t37-review/T37Harness.app/Contents/MacOS/T37Harness`, exit 0. Output lines:

```
CLAUSE PASS: Approve, Stop and Open work from a notification with the window closed
CLAUSE PASS: approval is bound to that notification's plan digest and revision
CLAUSE PASS: approval without biometric fails and does not sign
CLAUSE PASS: unsigned, replayed, expired and mismatched approvals are rejected
CLAUSE PASS: approval that expires during Touch ID is rejected before signing
CLAUSE PASS: production path is Touch ID, Keychain and Secure Enclave
CLAUSE PASS: canonical approval bytes match KNOBLER se-approval v1
CLAUSE PASS: event-to-notification p95
median_of_medians_ms=0.0027 worst_p95_ms=0.0041   (budget P22 800 ms median, 1600 ms p95)
CLAUSE UNVERIFIED: Touch ID and Secure Enclave probe (no prompt)
CLAUSE UNVERIFIED: UserNotifications banner delivery
```

The p95 number is the in-process ingest-to-post path (systemPoster nil), not OS banner delivery; banner delivery is unverified (needs notification authorization prompt).

3. My own probe (`evidence/T37/review-probe-expiry.swift.txt`, not written by the implementer): clock moves inside `evaluate` to exactly `expiresAt` and to `expiresAt - 1`.

```
at_expiry rejected(expired) signs 0 sent 0
one_before approved(...) (signed, plan.approve sent)
```

Boundary is correct on both sides. Earlier review probes (replay, wrong digest, non-approval notification, nil LAContext refusing to sign, canonical bytes equal to Rust `approval_signing_bytes`) are logged in `review-adversarial.log` and unaffected.

4. Scope: `python3 scripts/plan.py scope T37` reports 0 out of scope. `CHECKS.txt` ends `CHECKS: PASS`.

## Unverified
- Live Touch ID `evaluatePolicy` and a real Secure Enclave signature (cannot answer the prompt here). Lead command on a Mac with the app: run the T37Harness with a signed bundle and approve once from a notification.
- Real banner delivery and Hebrew caret/VoiceOver/Dynamic Type.

## Open at requirement level
- NTF-01 iPhone/APNs is T74; SEC-12 iPhone Secure Enclave is T78.
- `apps/mac/App` does not call `NotifyIntegration.startIfNeeded()` and the embedded `KnoblerNotify.app` login item is not in the bundle; both are outside this task's paths (T95).

VERDICT: PASS

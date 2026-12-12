# Review T121 — Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch at b06d978
- `cd apps/ios && swift test` -> fails in this sandbox before compiling: `error: You don’t have permission to save the file “repositories” in the folder “.build”.` ... `sandbox-exec: sandbox_apply: Operation not permitted`. This matches what the report says (it is the environment, not the code).
- `TMPDIR=<scratchpad>/ bash evidence/T121/run-tests.sh` (builds KnoblerKit and Features/** with swiftc, type-checks every app source against the iPhone SDK, then runs Swift Testing):
  ```
  iPhone SDK type-check: ok
  ✔ Test "a dropped paired connection comes back on the scene-active signal with no user action" passed after 0.444 seconds.
  ✔ Test "a revoked device does not retry, now or on later signals" passed after 0.367 seconds.
  ✔ Test "a revocation found in the middle of a backoff round stops the round" passed after 0.368 seconds.
  ✔ Test "retries are bounded by the backoff policy and the next signal starts a fresh round" passed after 0.369 seconds.
  ✔ Test "an empty project field names the missing field in Hebrew and shows no command" passed after 0.001 seconds.
  ✔ Test "the command holds the typed project id and never a placeholder" passed after 0.001 seconds.
  ✔ Test "owner scenario against kcp-mock shows the same plan, diff and status as the Mac at the same revision" passed after 0.455 seconds.
  ✔ Test run with 23 tests in 6 suites passed after 0.456 seconds.
  ```
- Supervisor `CHECKS.txt`: `sh scripts/ci.sh --fast` exit 0, `CHECKS: PASS` (apps/mac SKIP because of the nested sandbox).

## 2. Accept clauses
- **A. A paired runtime whose connection dropped reconnects on a scene-active signal with no user action, and a revoked device does not retry.** `PhoneReconnectTests.reconnectsOnSceneActive` drops the fake channel, waits until `controller.isConnected == false` (the state the Status tab shows as `מנותק`), calls `sceneBecameActive()` and expects a connection with `connects == 2`. `revokedDoesNotRetry` expects one connect, no backoff sleeps, `pairedMac == nil`, the Hebrew revoked notice, and no further connects on later scene or network signals. Both pass (above). **pass**
- **B. Missing-field notice for an empty project, and the command holds the typed project id.** `emptyProject` ("" and spaces): `missingNotice == PhoneCopy.missingProject` (Hebrew, names `מזהה פרויקט`), `command == nil`, `canPair == false`. `commandHoldsProject`: the command equals `kn device pair --project knobler-test-project-3fc3c9441fde397 --device-public <key>` and contains no `PROJECT`. In `PhonePairingSection.swift` the project `TextField` now comes before the command, the command is rendered only when `form.command != nil`, and the notice is shown. **pass**
- **C. The existing package tests still pass.** All 14 earlier tests pass in the same run (23 = 14 + 9 new). `RealDaemonTests` is skipped without `KNOBLERD_BIN`, as in T19. Plain `swift test` cannot run here (see 1). **pass** (through the harness; `swift test` itself is for the lead, see below)
- **D. REPORT.md names the exact `swift test` and `xcodebuild` commands for the lead, including the device check of the title.** REPORT §3 clause D gives `cd apps/ios && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test`, `xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS' ... build`, the `devicectl` install and launch commands, and device step (5), which scrolls Status and checks that the title does not touch the clock. **pass**

## 3. Scope
`python3 scripts/plan.py scope T121` -> `KeyError: 'T121'`. The ledger on this branch predates the T121 row (main has it at line 160), so the tool cannot check it. Manual check with `git diff --name-only main...HEAD`: every changed file is under `apps/ios/Features/Phone/**`, `apps/ios/Tests/KnoblerIOSTests/Phone/**` or `evidence/T121/**`. No file outside these paths changed. **pass**

## 4. Adversarial probes (run in a scratch copy of `apps/`, worktree untouched)
- Made `sceneBecameActive()` a no-op. The scene-active test failed (`Expectation failed: runtime.controller.isConnected && !runtime.connectionFailed`, `mac.connects == 2`). The test does detect a missing scene hook.
- Removed both `reconnectBlocked = true` assignments (the revoke flag and the permanent-error flag) and kept everything else. Both revoke tests **still passed**. With no endpoint configured, the device is kept from retrying by `pairedMac = nil` (`revokedByMac`) and `pairing.forget()` (`PhoneTransport.swift:173-176`), not by the flag. The flag only matters when an endpoint is also configured, and no test covers that case. On the device (paired, no endpoint) the asserted behaviour is still real, so this is a coverage weakness, not a failure.
- Review of the concurrency in `reconnectIfNeeded`: a second signal during a round wakes the backoff sleep instead of starting a second round. The cancel reaches `Task.sleep` inside the child task. The manual control (`connectIfConfigured`) is still in place at `PhoneRootView.swift:242`.

## 5. Defects (none block the Accept)
- nit, test coverage: see the second probe. No test covers a revoked device that also has a configured endpoint (`reconnectBlocked`).
- nit, Hebrew copy: `PhoneCopy.missingInvitation` says `הדביקו אותה בשדה למטה` ("in the field below"), but the notice is rendered *after* the invitation field (`PhonePairingSection.swift`), so the field is above it. Its register (plural imperative) also differs from `missingProject` (`יש להקליד`). For the hebrew-check pass on the device.
- tooling: `plan.py scope T121` fails on this branch because its ledger is stale (lead note, not this task's defect).

## Open at requirement level (do not change the verdict)
- IOS-01 / HEB-01 on the physical device: auto-reconnect after a lock or a Wi-Fi change, the title no longer overlapping the clock (the fix is inferred, not reproduced), and the pairing form layout. The lead runs these outside the sandbox:
  - `cargo build -p knoblerd -p kn && cd apps/ios && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test`
  - `cd apps/ios && xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS' CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates -skipPackagePluginValidation build`, then install with `devicectl` and run device steps 1 to 5 in REPORT.md.

VERDICT: PASS

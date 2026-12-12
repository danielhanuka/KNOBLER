# Report T121
1. Task T121 (apple-ios), branch `task-T121`, base 5664883, Claude Code / claude-sonnet-5-5.
2. Environment: macOS 27.2, Xcode 27.2 toolchain, agent sandbox. `swift build`/`swift test` fail in this sandbox for every package (XCBuild `unable to write manifest.json ... Operation not permitted`, also with `--disable-sandbox` and other scratch paths; same as T19). `evidence/T121/run-tests.sh` (copy of T19's) compiles with `swiftc -disable-sandbox`, type-checks all app sources against the iPhone SDK and runs Swift Testing.
3. Acceptance
   - Clause A: a paired runtime whose connection dropped reconnects on scene-active with no user action; a revoked device does not retry.
     Command: `bash evidence/T121/run-tests.sh` (output in `evidence/T121/test-output.txt`).
     Output: `✔ Test "a dropped paired connection comes back on the scene-active signal with no user action" passed`, `✔ Test "a revoked device does not retry, now or on later signals" passed`, also bounded backoff and revoke-during-backoff tests pass.
     Result: pass (fake daemon channel, not a real device).
   - Clause B: missing-field notice for an empty project; command text holds the typed project id.
     Output: `✔ Suite "Phone pairing form (IOS-01, HEB-01)" passed` (3 tests).
     Result: pass.
   - Clause C: existing package tests still pass.
     Output: `✔ Test run with 23 tests in 6 suites passed after 0.570 seconds.` (14 earlier tests + 9 new). `RealDaemonTests` is skipped without `KNOBLERD_BIN` (as in T19).
     Result: pass in the agent harness; `swift test` itself unverified here (sandbox).
   - Clause D: commands for the lead (outside the sandbox):
     - `cd apps/ios && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test` (build the daemon first: `cargo build -p knoblerd -p kn`). Unverified here.
     - `cd apps/ios && xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS' CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates -skipPackagePluginValidation build`, then `xcrun devicectl device install app --device <DEVICE_UDID> <path>/KnoblerIOS.app` and `xcrun devicectl device process launch --device <DEVICE_UDID> app.knobler.ios`. Unverified.
     - Device checks: (1) pair, lock the phone 30 s, unlock: Status shows `מחובר` without a tap; (2) switch Wi-Fi off and on: it reconnects; (3) `kn device revoke`: phone shows the revoked notice and does not keep retrying; (4) Status tab, create key, project field empty: the orange Hebrew notice shows, no command, button disabled; type the id: the command shows it; (5) scroll the Status list up and down: the inline title does not touch the status bar clock. Item 5 is unverified: the fix (inline title, opaque bar) is inferred, not reproduced.
4. Fixtures: none.
5. Files
   - `apps/ios/Features/Phone/PhoneRuntime.swift`: reconnect policy, scene/network entry points, injectable transport factory and sleeper, permanent-failure stop.
   - `apps/ios/Features/Phone/PhoneNetworkMonitor.swift`: new, reports network return.
   - `apps/ios/Features/Phone/PhoneRootView.swift`: scene-phase hook, monitor start, inline title modifier.
   - `apps/ios/Features/Phone/PhonePairingForm.swift`: new, form state.
   - `apps/ios/Features/Phone/PhonePairingSection.swift`: project field first, notice, command only when typed.
   - `apps/ios/Features/Phone/PhoneCopy.swift`: new Hebrew notices; `announceCommand` returns nil without a project and quotes odd ids.
   - `apps/ios/Tests/KnoblerIOSTests/Phone/PhoneReconnectTests.swift`: 9 new tests.
   - `evidence/T121/{run-tests.sh,test-output.txt,CHECKPOINT.md,REPORT.md}`.
6. Requests: none. The brief says `swift test` works in the sandbox; it does not (see 2).
   MEMORY: none new (the T19 note on `swiftc -disable-sandbox` still applies).
7. Open risks: the title fix is unproven on the device; after the retry round is spent the phone waits for the next scene or network signal or the manual control; a drop while the app stays in the foreground is not retried automatically (not asked).

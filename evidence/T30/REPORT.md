# Report T30

BLOCKED: the production app still does not call/install the Service integration and the signed app project does not embed the launch-agent plist/daemon. The required call sites are in `apps/mac/App` or `apps/mac/Features/{Shell,Registry}` and the resource configuration is `apps/mac/project.yml`, all outside T30's writable paths. Live logout/login, System Settings, app-launch, and power-assertion checks also require execution outside this sandbox. The lead must apply the integration in §6 and run §7; the in-process harness is not evidence of live acceptance.

## Attempt 6 — response to the latest review

- Preserved the prior Service implementation and D1–D4 fixes. Reproduced the latest review's blocking D1: only the acceptance self-test calls `ServiceFeatureModule.install`; there is no production `ServiceIntegration.startIfNeeded`/`ServiceEndpoint.resolve` call or project embedding.
- Made `ServiceIntegration.startIfNeeded(controller:)` and `ServiceEndpoint` public. The app is a separate SwiftPM target, so the old internal API made the previously requested lead wiring fail access control. `IntegrationCompileProbe.swift` now proves that an importing target can call all three integration APIs.
- Did not inject startup behavior with dynamic replacement, loaders, or other scope workarounds. D1 remains open until the owning app/project files are edited by the lead.

1. **Task and revision**

   Task T30, branch `task-T30`, attempt-6 base `ecaad42293227f7d178265f2b223c323a9d5bc91`; original task base recorded by the first attempt: `7723e1dbe58a2d6747be0c8824fe8185af72266b`. Tool/model: OpenCode Go / Kimi K3.1 Pro, role `apple-mac`. No commit, merge, push, or ledger edit was made.

2. **Environment**

   Apple arm64; macOS 27.2.1 (26B131); Apple Swift 6.4.2 (`swiftlang-6.4.2.1.9`, `clang-2100.4.1.1`), target `arm64-apple-macosx14.0`; SDK from `xcrun --sdk macosx --show-sdk-path` (Xcode 27.2). Direct `swiftc` was used after SwiftPM was denied by the OS sandbox.

3. **Acceptance and requirement evidence**

### 3.1 Build/test evidence used by the clauses below

SwiftPM was attempted, not assumed to work:

```sh
swift build --package-path apps/mac --scratch-path "$PWD/evidence/T30/attempt6/swiftpm"
swift test --package-path apps/mac --scratch-path "$PWD/evidence/T30/attempt6/swiftpm-test"
```

Both exited 1 before compiling, with the deciding output:

```text
sandbox-exec: sandbox_apply: Operation not permitted
SWIFT_BUILD_EXIT:1
SWIFT_TEST_EXIT:1
```

Full logs: `attempt6-swift-build.log` and `attempt6-swift-test.log`. SwiftPM test execution is therefore **unverified**. The equivalent direct build run was:

```sh
OUT="$PWD/evidence/T30/attempt6"
mkdir -p "$OUT"
SDK="$(xcrun --sdk macosx --show-sdk-path)"
KIT_SRCS=( $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift' | sort) )
swiftc -module-name KnoblerKit -emit-module -emit-library \
  -target arm64-apple-macosx14.0 -sdk "$SDK" -O -g \
  -o "$OUT/libKnoblerKit.dylib" -emit-module-path "$OUT/KnoblerKit.swiftmodule" "${KIT_SRCS[@]}"
MAC_SRCS=( $(find apps/mac/Features -name '*.swift' | sort) )
swiftc -module-name KnoblerMac -enable-testing -emit-module -emit-library \
  -target arm64-apple-macosx14.0 -sdk "$SDK" -I "$OUT" -L "$OUT" -lKnoblerKit -O -g \
  -o "$OUT/libKnoblerMac.dylib" -emit-module-path "$OUT/KnoblerMac.swiftmodule" "${MAC_SRCS[@]}"
```

Output:

```text
KIT_BUILD_EXIT:0
MAC_BUILD_EXIT:0
```

The existing app and test sources, the external-target integration probe, and the harness were then checked:

```sh
swiftc -typecheck -parse-as-library -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit apps/mac/App/*.swift
swiftc -typecheck -enable-testing -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -F "$(xcode-select -p)/Platforms/MacOSX.platform/Developer/Library/Frameworks" \
  -framework Testing \
  -load-plugin-library "$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing/libTestingMacros.dylib" \
  -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit apps/mac/Tests/KnoblerMacTests/*.swift
swiftc -typecheck -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit evidence/T30/IntegrationCompileProbe.swift
swiftc -parse-as-library -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit \
  evidence/T30/harness/Sources/main.swift -o "$OUT/T30Harness"
DYLD_LIBRARY_PATH="$OUT" "$OUT/T30Harness"
```

Deciding output:

```text
APP_TYPECHECK_EXIT:0
TESTS_TYPECHECK_EXIT:0
INTEGRATION_PROBE_TYPECHECK_EXIT:0
HARNESS_BUILD_EXIT:0
HARNESS_RUN_EXIT:0
RESULT pass
```

`RESULT pass` covers recording doubles and local logic only. Its last clause is explicitly `UNVERIFIED` for the live system. Complete verbatim output is `attempt6/acceptance.log`.

### 3.2 Accept: “after logout/login exactly one service runs and the app reconnects” (CORE-01)

The implementation retains `SMAppService.agent(plistName: "com.knobler.knoblerd.plist")`, `RunAtLoad`, `KeepAlive`, and `BundleProgram = Contents/MacOS/knoblerd`. The daemon's data root/socket match `KNOBLER_HOME`/`~/.knobler`, and `ManagerController.connect` subscribes from persisted `state.lastSeq`.

Exact local check:

```sh
plutil -lint evidence/T30/com.knobler.knoblerd.plist
DYLD_LIBRARY_PATH="$PWD/evidence/T30/attempt6" "$PWD/evidence/T30/attempt6/T30Harness"
```

Deciding output:

```text
evidence/T30/com.knobler.knoblerd.plist: OK
CLAUSE PASS: launch agent plist names the daemon, runs at load and keeps alive
label=com.knobler.knoblerd program=Contents/MacOS/knoblerd escaped=true
CLAUSE PASS: registration status mapping and recording
afterRegister=enabled afterUnregister=notRegistered registerCount=1
CLAUSE PASS: one instance and one socket: health reflects the daemon lock and socket
running=running stopped=stopped stale=unreachable socket=unixSocket(path: "/Users/x/.knobler/daemon.sock")
CLAUSE PASS: data root parity with knoblerd (KNOBLER_HOME else ~/.knobler)
CLAUSE UNVERIFIED: live SMAppService agent status and daemon launch
```

The review's production-integration probe was rerun:

```sh
rg -n 'ServiceIntegration\.startIfNeeded|ServiceFeatureModule\.install|ServiceEndpoint\.resolve' \
  apps/mac/App apps/mac/Features -g '*.swift'
rg -n 'ServiceLaunchAgent\.plistName|com\.knobler\.knoblerd\.plist|ServiceIntegration' apps/mac/project.yml
```

Output:

```text
apps/mac/Features/Service/ServiceFeatureModule.swift:214:        ServiceFeatureModule.install(into: registry)
WIRING_RG_EXIT:0
PROJECT_RG_EXIT:1
```

The sole result is the acceptance self-test. No real logout/login, signed-app launch, process count, or reconnect was run.

**Result: BLOCKED / live acceptance unverified.** The registration and state/resume logic passes locally, but the production call/embedding is absent and cannot be added within T30's paths. Required lead actions and acceptance commands are in §6–7.

### 3.3 Accept: “disabling in System Settings is reported honestly”

`ServiceHealthModel.ensureRegistered()` registers only `.notRegistered`; `.requiresApproval` is left as the owner's System Settings decision. `recover()` returns `blockedByUser` without registration or launch for that state, and the Hebrew Service view offers `SMAppService.openSystemSettingsLoginItems()`.

Harness output:

```text
CLAUSE PASS: recovery never relaunches a user-disabled service and starts it otherwise
blocked=blockedByUser(KnoblerMac.ServiceRegistrationStatus.requiresApproval) firstRun=started(socketPath: "/tmp/knobler/daemon.sock") registers=1 started=started(socketPath: "/tmp/knobler/daemon.sock") already=alreadyRunning launchesAfterBlocked=0 launchesAfterStarted=1 launchesAfterAlready=1
```

**Result: pass for the status/recovery model; live clause BLOCKED / unverified.** Real System Settings was not changed and the production Service view is not installed. The lead must observe the real status and Hebrew UI using §7.

### 3.4 CORE-11: power assertion, completion, sleep and wake

`ServicePowerController` holds `ProcessInfo.beginActivity(options: [.idleSystemSleepDisabled])` only when the owner preference is enabled and a run is `running` or `verifying`; it releases on completion/disable and observes `NSWorkspace.didWakeNotification` to reconcile after wake. Duplicate-step prevention relies on the daemon-owned event sequence and the existing client resume from persisted `lastSeq`; this task does not add a second run executor.

Harness output:

```text
CLAUSE PASS: power assertion held only while enabled and a run is active, released on completion
disabledHeld=false enabledHeld=true acquires=2 releasedOnDone=true reacquired=true releasedOnDisable=true
CLAUSE PASS: wake re-acquires the assertion only when a run is still active
heldBeforeSleep=true reacquiredOnWake=true idleHeld=false
```

**Result: pass for controller logic; real assertion/sleep/wake and no-duplicate-steps behavior unverified.** Use the owner steps in §7.4.

### 3.5 REL-01: signing and expiry

The launch-agent plist is bundle-relative so the daemon can be signed inside the app without an absolute build path. No signed clean install, tagged-revision launch, signing-expiry observation, or iPhone install was performed here; app launching and `xcodebuild` are sandbox-unavailable and iPhone signing is outside this Mac Service task.

**Result: unverified.** Exact Mac build/signing inspection commands are in §7.1–7.2. This report makes no iPhone acceptance claim.

### 3.6 Hebrew surface and scope

The retained Hebrew audit clause passed:

```text
CLAUSE PASS: Hebrew chrome has no bidi controls and complete wording
staticClean=true disabledCopyClean=true strings=28
```

No user-facing strings changed in attempt 6. Scope and whitespace checks:

```sh
python3 scripts/plan.py scope T30
git diff --check
```

Output:

```text
30 files changed, 0 out of scope
```

`git diff --check` exited 0. `CHECKS.txt` contains the supervisor's earlier `ci: PASS`; the full CI script was not rerun in attempt 6 and is not claimed as a fresh result.

4. **Fixture hashes (SHA-256)**

```text
93752e705fd6adbac333ead39e14332fe6fcb6637ae1ce23b8fc6568d259c373  evidence/T30/com.knobler.knoblerd.plist
3a04d2e03cabf27219b25dee62b837c40f8165d19ebaa1bf422cbc921629aa14  evidence/T30/harness/Sources/main.swift
ef660f200d665553bb0417811548b8c3c37c2f24ce066b969fdeeecc5bb3521b  evidence/T30/IntegrationCompileProbe.swift
```

5. **Files added or changed**

Retained task implementation:
- `apps/mac/Features/Service/ServiceCopy.swift` — Hebrew copy and runtime bidi isolation.
- `apps/mac/Features/Service/ServiceLaunchAgent.swift` — plist generation, `SMAppService` registrar, status mapping, recording registrar.
- `apps/mac/Features/Service/ServiceHealth.swift` — health/recovery and daemon launcher; attempt 6 makes `ServiceEndpoint` public with an optional root so no internal type appears in a public default argument.
- `apps/mac/Features/Service/ServicePower.swift` — owner preference, assertion lifecycle, run observation, wake observer.
- `apps/mac/Features/Service/ServiceFeatureModule.swift` — module/view/integration/acceptance; attempt 6 makes the enum and `startIfNeeded` public.
- `evidence/T30/harness/Package.swift` and `evidence/T30/harness/Sources/main.swift` — retained acceptance harness.
- `evidence/T30/com.knobler.knoblerd.plist` — retained reference launch-agent plist.

Attempt-6 evidence:
- `evidence/T30/IntegrationCompileProbe.swift` — compile-only importing-target integration proof.
- `evidence/T30/attempt6/` — direct-build products, harness, acceptance output, typecheck logs, and wiring-search output (generated, reproducible from §3.1).
- `evidence/T30/attempt6-swift-build.log`, `evidence/T30/attempt6-swift-test.log` — SwiftPM sandbox failures.
- `evidence/T30/CHECKPOINT.md`, `evidence/T30/REPORT.md` — current handoff and final report.

6. **Requests (required outside T30's paths)**

1. **Install/start from production, not from the self-test.** In `KnoblerMacRuntime.init` (`apps/mac/Features/Shell/MainShellView.swift`), after properties are initialized, add:

   ```swift
   ServiceFeatureModule.install(into: registry)
   ServiceIntegration.startIfNeeded(controller: controller)
   ```

   Equivalent wiring from `apps/mac/App/KnoblerApp.swift` using `runtime.registry`/`runtime.controller` is acceptable. `IntegrationCompileProbe.swift` verifies that these now-public APIs are callable across the module boundary.

2. **Reconnect the actual client to the local daemon.** In `KnoblerMacRuntime.connectIfConfigured`, resolve a missing configured endpoint with `ServiceEndpoint.resolve(configuration.endpoint)` instead of returning without connecting. Preserve explicit endpoint behavior. After the Service start, use the existing health/recovery path and retry while launchd is bringing up the local socket; a single immediate socket connect can race `RunAtLoad` and is not sufficient evidence of recovery.

3. **Embed and sign both resources.** Update `apps/mac/project.yml`/the owning resource files so the final app contains:

   ```text
   Contents/MacOS/knoblerd
   Contents/Library/LaunchAgents/com.knobler.knoblerd.plist
   ```

   Use `target/release/knoblerd` and the reference `evidence/T30/com.knobler.knoblerd.plist`; do not register a plist that points outside the signed app.

4. **Sandbox denials:** attempt-6 SwiftPM failed at `sandbox-exec: sandbox_apply: Operation not permitted`. The previous review also recorded `launchctl: Operation not permitted`. No workaround was attempted. Run the commands below outside the agent sandbox.

5. MEMORY: SwiftPM may fail before manifest compilation in this OS sandbox with `sandbox_apply: Operation not permitted`; direct `swiftc` can verify compilation/typechecking, but the lead must run real SwiftPM and live app acceptance outside.

7. **Exact outside-sandbox lead procedure (not run here)**

### 7.1 Embed, generate, and build the signed Mac app

First apply §6.1–6.3, including the project resource entries, then run from the repository root:

```sh
cargo build --release -p knoblerd
mkdir -p apps/mac/embed
cp target/release/knoblerd apps/mac/embed/knoblerd
cp evidence/T30/com.knobler.knoblerd.plist apps/mac/embed/com.knobler.knoblerd.plist
xcodegen generate --spec apps/mac/project.yml
xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler \
  -destination 'platform=macOS' -configuration Release \
  -derivedDataPath apps/mac/.build/xcode build
swift build --package-path apps/mac
swift test --package-path apps/mac
```

The exact `xcodebuild` command above is the required out-of-sandbox app build; no `simctl` command applies to this Mac-only Service task.

### 7.2 Record signing route and expiry

```sh
codesign -dvv --verbose=4 \
  apps/mac/.build/xcode/Build/Products/Release/Knobler.app 2>&1 \
  | grep -Ei 'Authority|Signed Time|Expires'
security find-certificate -a -c 'Apple Development' -p \
  | openssl x509 -noout -subject -enddate
```

Record the actual authority and `notAfter` date in the release evidence. A clean tagged-revision Mac/iPhone install remains a separate REL-01 release check.

### 7.3 Live registration, logout/login, one instance, reconnect, and System Settings honesty

```sh
open apps/mac/.build/xcode/Build/Products/Release/Knobler.app
launchctl print "gui/$(id -u)/com.knobler.knoblerd"
pgrep -x knoblerd
test "$(pgrep -x knoblerd | wc -l | tr -d ' ')" = 1
```

Confirm the Service view is enabled/running and the app shows Hebrew connected state. Close every client, reopen, then log out/in and repeat the three service commands: exactly one PID must remain, the data root must be unchanged, and the app must reconnect/resume from its persisted sequence without a manual daemon launch.

Then disable **Knobler / knoblerd** in **System Settings → General → Login Items**, relaunch the app, and run:

```sh
launchctl print "gui/$(id -u)/com.knobler.knoblerd"
```

The Service view must honestly show `השירות הושבת בהגדרות המערכת` (or the actual live `SMAppService` status if different), offer System Settings, and must not kickstart/spawn the daemon. Re-enable and repeat recovery. Save the verbatim outputs and UI evidence; the current harness does not establish these facts.

### 7.4 Real power assertion and wake

Enable the Service view's keep-awake toggle, start an active run, and run:

```sh
pmset -g assertions | grep -E 'PreventUserIdleSystemSleep|pid|Knobler'
```

An assertion owned by Knobler must be present while the run is active and absent after completion or after disabling the preference. Sleep/wake the owner Mac during an active run, confirm wake re-acquires the assertion only if the run remains active, and inspect the daemon event sequence/run steps to confirm the client resumes without duplicate steps. These device steps and their outputs are **unverified** here.

8. **Open risks and next action**

- Blocking D1 remains: no production call/install or resource embedding exists. Applying only the access-control patch does not make the signed app register or reconnect.
- A launch/connect race must be handled by the production integration; live `SMAppService` status semantics and System Settings behavior must be observed rather than inferred from recording doubles.
- Live one-instance behavior, signing/expiry, power assertions, sleep/wake, and duplicate-step absence are unverified.
- Next action: the lead applies §6 in the owning paths and executes §7 outside the sandbox; an independent reviewer should then rerun the build/harness and evaluate the live evidence. Do not mark T30 accepted from `RESULT pass` alone.

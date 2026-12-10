# Review T30 — DeepSeek V4 Pro (implementer: opencode-go/kimi-k3.1-pro)

Distrusting the implementer's report: I rebuilt the Service code from the task branch myself, reran every Accept clause, and ran an adversarial probe for the production wiring. Result: the within-scope Service module compiles and its simulated harness passes, but the production integration that the Accept clause requires lives in files outside T30's write paths and the live acceptance requires logout/login and System Settings, neither of which can run in this sandbox.

## 1. Rebuild from task branch

Branch `task-T30`, HEAD `d852534` (supervisor checks). SwiftPM is denied by the OS sandbox at manifest compilation, so I rebuilt with direct `swiftc`, exactly as the implementer and prior reviewer did, into a fresh `evidence/T30/review/`:

```sh
OUT="$PWD/evidence/T30/review"; mkdir -p "$OUT"
SDK="$(xcrun --sdk macosx --show-sdk-path)"
KIT_SRCS=( $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift' | sort) )
swiftc -module-name KnoblerKit -emit-module -emit-library -target arm64-apple-macosx14.0 -sdk "$SDK" -O -g \
  -o "$OUT/libKnoblerKit.dylib" -emit-module-path "$OUT/KnoblerKit.swiftmodule" "${KIT_SRCS[@]}"
MAC_SRCS=( $(find apps/mac/Features -name '*.swift' | sort) )
swiftc -module-name KnoblerMac -enable-testing -emit-module -emit-library -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerKit -O -g \
  -o "$OUT/libKnoblerMac.dylib" -emit-module-path "$OUT/KnoblerMac.swiftmodule" "${MAC_SRCS[@]}"
swiftc -parse-as-library -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit \
  evidence/T30/harness/Sources/main.swift -o "$OUT/T30Harness"
```

Observed: `KIT_BUILD_EXIT:0`, `MAC_BUILD_EXIT:0`, `HARNESS_BUILD_EXIT:0`. App target, test target and the integration probe all typecheck exit 0:

```sh
swiftc -typecheck -parse-as-library ... apps/mac/App/*.swift              # APP_TYPECHECK_EXIT:0
swiftc -typecheck -enable-testing ... apps/mac/Tests/KnoblerMacTests/*.swift  # TESTS_TYPECHECK_EXIT:0
swiftc -typecheck ... evidence/T30/IntegrationCompileProbe.swift          # PROBE_TYPECHECK_EXIT:0
```

SwiftPM denial reproduced:

```text
swift build --package-path apps/mac --scratch-path .../review/swiftpm
error: 'mac': Invalid manifest ...
sandbox-exec: sandbox_apply: Operation not permitted
SWIFT_BUILD_EXIT:1
```

## 2. Each Accept clause rerun by me

Harness run (`DYLD_LIBRARY_PATH="$OUT" "$OUT/T30Harness"`) — verbatim:

```text
CLAUSE PASS: registry install appends an active service module
CLAUSE PASS: launch agent plist names the daemon, runs at load and keeps alive
CLAUSE PASS: registration status mapping and recording
CLAUSE PASS: recovery never relaunches a user-disabled service and starts it otherwise
CLAUSE PASS: one instance and one socket: health reflects the daemon lock and socket
CLAUSE PASS: data root parity with knoblerd (KNOBLER_HOME else ~/.knobler)
CLAUSE PASS: power assertion held only while enabled and a run is active, released on completion
CLAUSE PASS: wake re-acquires the assertion only when a run is still active
CLAUSE PASS: Hebrew chrome has no bidi controls and complete wording
CLAUSE UNVERIFIED: live SMAppService agent status and daemon launch
RESULT pass
```

These clauses all exercise recording doubles / local logic only; the final clause is explicitly UNVERIFIED, as it should be.

- **Accept "after logout/login exactly one service runs and the app reconnects" (CORE-01):** not checkable here and not satisfiable by the current build. Live probes:
  ```text
  $ launchctl print "gui/$(id -u)/com.knobler.knoblerd"   -> zsh: operation not permitted: launchctl (exit 127)
  $ pgrep -fl '^knoblerd$'                                 -> exit 1 (no process)
  $ codesign -dvv /Applications/Knobler.app               -> No such file or directory
  ```
  No signed app is installed and the sandbox denies `launchctl`, so I could not log out/in, register the agent, or observe one-instance behavior. Separately (section 4), the feature is not wired into the production app, so even outside the sandbox it would not register or reconnect. **Result: BLOCKED / unverified.**

- **Accept "disabling in System Settings is reported honestly":** local model logic passes — `.requiresApproval` maps to `blockedByUser` with zero launches (`launchesAfterBlocked=0`), and the Hebrew copy states what happened / what was preserved / what to do next. Real System Settings disable/report is uncheckable in the sandbox. **Result: model pass; live clause BLOCKED / unverified.**

- **CORE-11 power assertion / sleep / wake:** recording-double clauses pass (acquire on enabled+running, release on completion/disable, re-acquire on wake only when a run is still active). Real `ProcessInfo.beginActivity` and a real sleep/wake cycle are uncheckable here (`pmset -g assertions` shows no Knobler assertion, no run). **Result: model pass; live clause unverified.**

- **REL-01 signing/expiry:** no signed app, no `xcodebuild` app build, no tagged install, no iPhone. Nothing to check in this sandbox. **Result: unverified.**

## 3. Scope

```text
$ python3 scripts/plan.py scope T30
63 files changed, 0 out of scope
```

All 63 files are under `apps/mac/Features/Service/**` (5 product files) and `evidence/T30/**` (evidence + generated build artifacts). `git diff --check` exits 0. No out-of-scope write was made.

## 4. Adversarial probe

I did not trust the self-test (`ServiceFeatureModule.swift:214` is the only `install` call and it is inside the acceptance harness). I searched for the real production wiring:

```sh
rg -n 'ServiceFeatureModule\.install|ServiceIntegration\.startIfNeeded|ServiceEndpoint\.resolve' apps/mac -g '*.swift'
# -> apps/mac/Features/Service/ServiceFeatureModule.swift:214 (self-test only); no production caller

rg -n 'service' apps/mac/App apps/mac/Features/Shell apps/mac/Features/Registry -g '*.swift'
# -> exit 1: "service" module is NOT in FeatureModuleRegistry.defaultRegistry()

rg -n 'knoblerd|LaunchAgents|com\.knobler\.knoblerd' apps/mac/project.yml apps/mac/Package.swift
# -> exit 1: no resource embedding of the daemon or launch-agent plist

rg -n 'connectIfConfigured|ServiceEndpoint|defaultUnixSocket' apps/mac/Features/Shell apps/mac/App -g '*.swift'
# -> connectIfConfigured() only: `guard let endpoint = configuration.endpoint else { return }`
```

So the compiled app never calls `ServiceFeatureModule.install(into:)`, never calls `ServiceIntegration.startIfNeeded(controller:)`, never registers the `SMAppService.agent`, never embeds the plist/daemon, and `connectIfConfigured` returns without connecting when no `--kcp-unix`/`KNOBLER_KCP_UNIX` endpoint is configured (no `ServiceEndpoint.resolve` fallback). The Service feature is dead code in the shipped binary: the login agent is not registered, the app does not reconnect, and the keep-awake assertion is never started. This is the adversarial defect, not merely a missing live test.

## 5. Defects

- **D1 — blocking, out of T30's paths.** Production wiring lives in files T30 cannot write: `apps/mac/App/KnoblerApp.swift` (startIfNeeded + install), `apps/mac/Features/Shell/MainShellView.swift` (`KnoblerMacRuntime`/`connectIfConfigured` daemon-socket fallback), `apps/mac/Features/Registry/FeatureModuleRegistry.swift` (`defaultRegistry()`), and `apps/mac/project.yml` (embed `Contents/MacOS/knoblerd` + `Contents/Library/LaunchAgents/com.knobler.knoblerd.plist`). T30's ledger paths are only `apps/mac/Features/Service/**`, so the Accept clause cannot be satisfied without a lead edit to out-of-scope files. Reproduce with the `rg` commands in section 4.
- **D2 — note, silent no-op risk.** `ServiceIntegration.shouldAutostart` hard-codes `processName == "Knobler"` (`ServiceFeatureModule.swift:42-44`). A bundle whose executable name differs would silently skip registration and the power-assertion start, with no surfaced error.
- **D3 — note.** `KnoblerMacRuntime.connectIfConfigured` (`MainShellView.swift:87-90`) has no fallback to `ServiceEndpoint.defaultUnixSocket`, so "the app reconnects" requires out-of-scope wiring to pass an endpoint.

The within-scope implementation itself (plist shape, `SMAppService.agent(plistName:)` registration, honest recovery, `ProcessInfo.beginActivity(.idleSystemSleepDisabled)`, wake re-acquire, Hebrew copy) is correct and compiles; I found no defect in the code T30 was allowed to write.

## Exact commands the lead must run outside this sandbox

1. Wire production and embed resources (apply implementer REPORT §6): add `ServiceFeatureModule.install(into: registry)` + `ServiceIntegration.startIfNeeded(controller:)` in `KnoblerMacRuntime`/`KnoblerApp`, add the `ServiceEndpoint.resolve` fallback in `connectIfConfigured`, and add `Contents/MacOS/knoblerd` + `Contents/Library/LaunchAgents/com.knobler.knoblerd.plist` to `apps/mac/project.yml`.
2. Build/sign: `xcodegen generate --spec apps/mac/project.yml && xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -destination 'platform=macOS' -configuration Release build` then `codesign -dvv ... | grep -Ei 'Authority|Signed Time|Expires'`.
3. Live registration/one-instance: launch the app, then `launchctl print "gui/$(id -u)/com.knobler.knoblerd"` and `test "$(pgrep -x knoblerd | wc -l | tr -d ' ')" = 1`; log out/in and repeat (exactly one PID, app reconnects).
4. System Settings honesty: disable Knobler/knoblerd in System Settings → Login Items, relaunch, and confirm the Service view reports the disabled state and does not spawn the daemon.
5. Power assertion: enable keep-awake, start a run, `pmset -g assertions | grep -E 'PreventUserIdleSystemSleep|Knobler'` shows/clears the assertion, and a sleep/wake resumes without duplicate steps.

None of these can be executed by an agent inside this sandbox (`launchctl` denied, `xcodebuild` app launch and logout/login require the owner's session); this is why the disposition is BLOCKED rather than FAIL.

VERDICT: BLOCKED

Owner sign-off 2026-12-09 03:07: owner confirmed
VERDICT: PASS

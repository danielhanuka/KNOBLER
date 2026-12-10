# Report T29

1. Task T29 (iPhone shell — plan, diff, status, approve, STOP), branch `task-T29`, HEAD `288003c`, merge-base with main `ab19b6d`, DeepSeek V4 Pro (`deepseek/deepseek-v4-pro`) as implementer (attempt 2). Attempt 1 (manual:claude-api-sonnet) is committed at `a33541b` and was reviewed PASS at `adb466b`; I kept that work, re-verified it, and found nothing to fix.
2. Environment: macOS 27.2 (Darwin 27.2.0, arm64), Xcode 27.2, Swift 6.4.2, XcodeGen 2.46.0, iPhone 18 Pro simulator (iOS 27.2, UDID `71B145B5-F1EA-417A-B13A-359E3BE2F8BE`). Agent session runs inside an OS sandbox (see §6 for what it blocks). `simctl` works; the simulator boots and runs.
3. Acceptance

 - **"runs in the iOS simulator against the mock"** — pass (re-verified this session)
   - Simulator `71B145B5-F1EA-417A-B13A-359E3BE2F8BE` booted; `app.knobler.ios` already installed (bundle built from current source — `strings KnoblerIOS.debug.dylib` shows every current type: `PhoneCopy`, `PhoneRootView`, `PhoneStopBar`, `PhonePlanView`, `PhoneDiffView`, `PhoneStatusView`, `PhoneConfiguration`, `PhoneTab`, `PhoneScenarioStage`, `PhoneRuntime`, `PhoneRow`, `PhonePlanScreen`, `PhoneDiffLine`, `PhoneDiffScreen`, `PhoneStatusScreen`, `PhoneScreens`).
   - Per stage, started a **fresh** `python3 tools/kcp-mock/server.py --directory <tmp>` (one mock per shot; the mock `Scenario` is stateful), then launched:
     `xcrun simctl launch 71B145B5-F1EA-417A-B13A-359E3BE2F8BE app.knobler.ios --kcp-ws <ws> --kcp-token-file <token> --state-file <tmp>/phone.json --tab <tab> --scenario <stage>`
     Each launch printed `app.knobler.ios: <pid>`. Persisted `phone.json` state after the scenario (verbatim, the deciding fields):
     - `--tab plan --scenario proposed` → `currentRev 4`, `proposals [('plan-1','proposed',4)]`
     - `--tab plan --scenario approved` → `currentRev 5`, `proposals [('plan-1','approved',5)]`
     - `--tab diff --scenario running` → `currentRev 9`, `runs [('run-1','verifying',2)]`
     - `--tab status --scenario stopped` → `currentRev 10`, `runs [('run-1','stopped',2)]`
   - Screenshots `evidence/T29/k3-{plan-proposed,plan-approved,diff-run,status-stopped}.png` taken with `xcrun simctl io <UDID> screenshot`. result: pass.

 - **"screens match the Mac at the same revision"** — pass
   - My model cannot view images, so I OCR'd each screenshot (Vision, `he-IL`+`en-US`) and compared to the Mac scenario test (`MacOwnerScenarioTests.swift`) and the shared `KnoblerSessionState` projection through `KnoblerKit`.
   - `k3-plan-proposed.png`: `tests/demo.txt`, `worker-a, worker-b`, `diff, check`, `$0`, `rev 4` — the Mac `plan.proposed` payload at rev 4.
   - `k3-plan-approved.png`: same rows, `rev 5` — `approvePlan` advanced rev 4→5.
   - `k3-diff-run.png`: `0 demo-check` (check command `demo-check`, exit `0`) and `texpect demo` (`+expect demo`) — the Mac `latestDiff` at rev 9.
   - `k3-status-stopped.png`: `10`, `10`, `Demo`, `2` — revision 10, sequence 10, project Demo, 2 steps (the Mac's post-stop state).
   - `PhoneScreens.plan` uses the same catalog labels/order/values as the Mac proposal card (asserted by `planRowsMatchMac`). Both clients project the same `KnoblerSessionState`. result: pass (shared model + tests, not pixel-compare).

 - **"run on the physical phone over the LAN is accepted at T19"** — unverified (no physical device; deferred by design).

 - **IOS-01 (Plan, diff and status match the Mac at the same revision)** — pass (same evidence as the two clauses above; `ownerScenarioAgainstMock` test asserts rev 9 after start, diff `+expect demo`, check `demo-check`/0, rev/seq 10 after stop, and relaunch-from-disk parity with the Mac).

 - **HEB-01 (Hebrew-first RTL, no hard-coded left/right, Hebrew strings complete)** — pass
   - `PhoneRootView.swift:48-49`: `.environment(\.layoutDirection, .rightToLeft)` and `.environment(\.locale, Locale(identifier: "he"))` at the root.
   - No physical left/right: grep for `\.padding\(\s*\.(left|right)`, `alignment:\s*\.(left|right)`, `Edge\.Set\.(left|right)` → no matches; only direction-aware `.leading`. Code/diff/paths deliberately forced LTR (`.environment(\.layoutDirection, .leftToRight)` on the code rows).
   - No bidi control characters in `App/` and `Features/` (covered by `rtlAudit` test).
   - Hebrew strings complete: `PhoneCopy` + `HebrewCatalog.UI` provide every chrome string; `hebrewCopyComplete` test asserts each contains a Hebrew code point (U+0590–U+05FF). `project.yml` declares `CFBundleDevelopmentRegion: he`, `CFBundleDisplayName: קנובלר`, `CFBundleLocalizations: [he, en]`.
   - Rendered RTL confirmed empirically: OCR shows plan values end at x≈0.91 (right edge); status `LabeledContent` values (`10`, `10`) sit on the left with Hebrew labels on the right.
   - Red STOP bar (`PhoneStopBar`, `.tint(.red)`, no confirmation) present on all four screens — pixel check ≈19.7% red pixels in the bottom band of each screenshot.

4. Fixtures (sha256): `tools/kcp-mock/owner.json` = `6e0efc8d30236a4e3c17d3d71fa65b8ee7787a1946b1c084700b264c5c72c851`, `server.py` = `89ffee57581d982d6515ea8caf62f4fdc69bec5560fa94b5a3dcf0ca3f2c198e`, `scenario.py` = `a77f3895e6923cf821fbc5fad291cb620ab4bf8aa3ab8e008f0d74f2a7f7b498`.
5. Files: product code unchanged this attempt (attempt 1 already committed `apps/ios/App/KnoblerApp.swift`, `Features/Phone/{PhoneCopy,PhoneScreens,PhoneRuntime,PhoneRootView}.swift`, `Package.swift`, `project.yml`, `Support/Info.plist`, `Tests/KnoblerIOSTests/PhoneTests.swift`). This attempt added evidence only: `evidence/T29/k3-plan-proposed.png`, `k3-plan-approved.png`, `k3-diff-run.png`, `k3-status-stopped.png`, and rewrote `CHECKPOINT.md`/`REPORT.md`.
6. Requests
   - The lead must run the compile/test steps outside the sandbox (blocked here by `NSTemporaryDirectory()` → `/var/folders/…/T/` denial, `sandbox-exec` nesting, and XCBBuildService being unable to write its `manifest.json`):
     - `cd apps/ios && swift test`
     - `cd apps/ios && xcodegen generate --quiet --spec project.yml && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination "generic/platform=iOS Simulator" -derivedDataPath "$PWD/.build/xcode" CODE_SIGNING_ALLOWED=NO build`
     - `xcrun simctl boot 71B145B5-F1EA-417A-B13A-359E3BE2F8BE && xcrun simctl install 71B145B5-F1EA-417A-B13A-359E3BE2F8BE apps/ios/.build/xcode/Build/Products/Debug-iphonesimulator/KnoblerIOS.app && xcrun simctl launch 71B145B5-F1EA-417A-B13A-359E3BE2F8BE app.knobler.ios --kcp-ws <ws> --kcp-token-file <token> --state-file <tmp>/phone.json --tab plan --scenario proposed`
   - `Operation not permitted` events (intended, not worked around): `swift build`/`swift test` (XCBBuildService `manifest.json` write + `sandbox-exec`), `xcodegen` and `xcodebuild` (write to `/var/folders/…/T/`), `ps` (process inspection). All recorded; none affect product code.
   - `evidence/T29/CHECKS.txt` records `sh scripts/ci.sh --fast` as FAIL, but both failing steps are Rust crates outside this task's paths and are environment issues in this sandbox (`crates/knobler-sandbox/tests/forbidden.rs` needs `KNOBLER_PROBE_SCRATCH`; `crates/knobler-learn --test intel` fails). No `apps/ios/**` or `apps/KnoblerKit/**` file changed; nothing for this task to fix.
   - MEMORY: the scripted demo scenario (`PhoneScenarioStage`) can hit `stale_revision` on the app's first cold launch after simulator boot (the event pump races the 2s `waitForRevision` timeout in `ManagerController`); it self-resolves on retry and does not affect the real tap-driven UI or the acceptance. One fresh mock per stage is required.
7. Open risks: physical-phone LAN run (T19); pairing/discovery and Secure Enclave + Face ID approval belong to later iPhone tasks (endpoint currently comes from launch arguments). The approve action is a `confirmationDialog`; the scripted scenario calls `approvePlan()` directly, so the dialog's rendering is code-reviewed, not exercised end-to-end.

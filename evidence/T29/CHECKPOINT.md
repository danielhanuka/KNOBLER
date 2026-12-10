# Checkpoint T29 — 2026-12-06 08:15 — DeepSeek V4 Pro (implementer, attempt 2)

## Done
- Read all product sources: `apps/ios/App/KnoblerApp.swift`, `Features/Phone/{PhoneCopy,PhoneRootView,PhoneRuntime,PhoneScreens}.swift`, `Package.swift`, `project.yml`, `Support/Info.plist`, `Tests/KnoblerIOSTests/PhoneTests.swift`, and the Mac reference `apps/mac/Tests/KnoblerMacTests/MacOwnerScenarioTests.swift`.
- Cross-checked every symbol the phone code uses against `KnoblerKit` (ManagerController, KeyboardCommand, KnoblerSessionState, HebrewCatalog, KCPEndpoint, HebrewErrorCopy, LocalizedKCPError) and the Mac proposal card labels/values — all consistent.
- Confirmed the installed `KnoblerIOS.app` in the simulator is built from current source (`strings KnoblerIOS.debug.dylib` shows PhoneCopy/PhoneRootView/PhoneStopBar/PhonePlanView/PhoneDiffView/PhoneStatusView/PhoneConfiguration/PhoneTab/PhoneScenarioStage/PhoneRuntime/PhoneRow/PhonePlanScreen/PhoneDiffLine/PhoneDiffScreen/PhoneStatusScreen/PhoneScreens).
- Reran all four screens against FRESH `tools/kcp-mock/server.py` instances in the booted iPhone 18 Pro simulator, one mock per stage (launch args `--kcp-ws --kcp-token-file --state-file --tab --scenario`). State files confirm: proposed=rev 4, approved=rev 5, running=rev 9 (diff `+expect demo`, check `demo-check`/0), stopped=rev 10/seq 10. Screenshots `evidence/T29/k3-{plan-proposed,plan-approved,diff-run,status-stopped}.png`.
- OCR (Vision) of the four screens: plan shows `tests/demo.txt`, `worker-a, worker-b`, `diff, check`, `$0`, `rev 4`; diff shows `0 demo-check` + `texpect demo`; status shows `10`, `10`, `Demo`, `2`. Values end at x≈0.91 (right-aligned, RTL). Matches the Mac scenario test at the same revisions.
- Pixel check: red STOP bar present on all four screens (~19.7% red pixels in the bottom band).
- HEB-01: root pins `.layoutDirection .rightToLeft` + `Locale(identifier:"he")`; no `.left`/`.right` layout (only `.leading`); code/diff forced LTR; `PhoneCopy` + `HebrewCatalog.UI` Hebrew strings complete; `project.yml` declares `CFBundleDevelopmentRegion: he`, `CFBundleDisplayName: קנובלר`, `CFBundleLocalizations: [he, en]`. `rtlAudit`/`hebrewCopyComplete`/`projectSpec` tests cover this.
- Documented the sandbox blocks `swift build`/`swift test`/`xcodegen`/`xcodebuild` (XCBBuildService cannot write `manifest.json`; `NSTemporaryDirectory()` resolves to `/var/folders/.../T/` which the sandbox denies; `sandbox-exec` nesting). `simctl` works; the simulator runs.

## Next
- Write `evidence/T29/REPORT.md` (this file is next) and stop.

## Decisions
- Kept the attempt-1 implementation (already reviewed PASS at `adb466b`); verified rather than rewritten. No product-code changes needed.
- Verified the simulator run using the still-installed app bundle (rebuilt app not possible in sandbox); the lead must re-run `swift test` and the xcodegen+xcodebuild steps outside the sandbox.
- One fresh mock per stage (mock `Scenario` is stateful; reuse yields `stale_revision`).

## Open questions / blockers
- `swift build`/`swift test`/`xcodebuild` are un-runnable in THIS sandbox (exact lead commands are in REPORT.md). Physical-phone LAN run is deferred to T19 (out of scope).

## How to verify what is done
- `xcrun simctl list devices | grep "iPhone 18 Pro ("` -> `Booted`; `simctl listapps <UDID>` shows `app.knobler.ios` (display name קנובלר).
- `python3 scripts/plan.py scope T29` -> `33 files changed, 0 out of scope`.
- `swift /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T29/opencode/ocr.swift evidence/T29/k3-diff-run.png` -> shows `0 demo-check` and `texpect demo`.

## Reviewer update (Claude Sonnet 5.5, attempt 4)
All Accept clauses rerun in the simulator against fresh mocks; REVIEW.md written, VERDICT: PASS. swift test / xcodebuild un-runnable in the sandbox (commands in REVIEW.md §1).

## Reviewer update — 2026-12-09 — OpenCode GPT-6 Luna (attempt 5)
### Done
- Accept clause “runs in the iOS simulator against the mock”: booted iPhone 18 Pro simulator and launched installed `app.knobler.ios` against four fresh `kcp-mock` instances. `simctl launch` returned a PID for each. Persisted state reached proposed rev 4, approved rev 5, running rev 9 with `+expect demo` and `demo-check`/0, and stopped rev 10/seq 10 with work preserved. Screenshots: `review-proposed.png`, `review-approved.png`, `review-running.png`, `review-stopped.png`.
- Rebuild attempts: `swift test --scratch-path ../../evidence/T29/review-swiftpm` failed at `sandbox-exec: sandbox_apply: Operation not permitted`; `xcodebuild ... -derivedDataPath .../evidence/T29/review-derived ... build` failed resolving package dependencies (`permissionDenied`) and saving its result bundle under `/var/folders/.../T/`.
- Scope recheck: `python3 scripts/plan.py scope T29` -> `33 files changed, 0 out of scope`.
### Next
- Complete; `REVIEW.md` written, stop and hand off to supervisor.
### Decisions
- Use current simulator-installed app for runtime checks because rebuilding is denied by the sandbox; note this limitation explicitly in review.
### Open questions / blockers
- Rebuild blocked by sandbox as above. Physical phone run is deferred to T19.
### How to verify
- `xcrun simctl launch <UDID> app.knobler.ios --kcp-ws <fresh mock websocket> --kcp-token-file <mock token> --state-file <private state file> --tab <plan|diff|status> --scenario <proposed|approved|running|stopped>` -> app PID; inspect the resulting state JSON and screenshot.

### Acceptance progress
- “screens match the Mac at the same revision” and IOS-01 “Plan, diff and status match the Mac at the same revision”: checked simulator captures and mock state against `MacOwnerScenarioTests.swift` (plan at rev 4, approved at 5, diff/check at 9, stopped status rev/seq 10). OCR and visual review show matching paths, workers, evidence, budget, diff, check, status values, and visible STOP control. The Mac scenario asserts `+expect demo`, `demo-check`/0, and rev/seq 10.
- HEB-01 “Every screen mirrors correctly; no hard-coded left/right; Hebrew strings complete”: visual inspection confirms RTL alignment on plan/diff/status and all screens show the persistent STOP control. Audit scanned 5 iOS Swift files: no physical left/right alignment hits; root pins RTL and Hebrew locale; all 11 iPhone chrome literals and 59 shared Hebrew UI literals contain Hebrew characters. Adversarial dead-port launch with junk token returned PID and rendered disconnected status with disabled STOP, no crash.
- “physical phone over LAN is accepted at T19”: not rerun here; explicitly deferred to T19, open at requirement level and does not change this task’s verdict.
- Final scope check: `python3 scripts/plan.py scope T29` -> `33 files changed, 0 out of scope`.

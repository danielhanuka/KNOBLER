# Review T72 — Claude Sonnet 5.5 (implementer: codex:default)

## 1. Rebuild
- Task branch `task-T72` at b2e8627. CHECKS.txt: `ci.sh --fast` PASS (apps/ios and apps/mac are not exercised by it; the mac step was skipped in the sandbox).
- `swift build --package-path apps/ios` -> `error: You don't have permission to save the file "repositories" in the folder ".build"` and `sandbox-exec: sandbox_apply: Operation not permitted`. Could not build with SwiftPM here.
- KnoblerKit and `OfflineSyncStore.swift` plus `SyncProbe.swift` compile and link with the swiftc commands from REPORT.md (no compiler errors).

## 2. Accept clauses
### Offline draft accepted or rejected with reason
- I ran the probe built from REPORT.md. I also ran a copy pointed at the scratchpad instead of /tmp.
- Both exit with `Fatal error: ... ProbeError.storageUnavailable`. The store's atomic write is denied inside the sandbox, as the implementer reported.
- Result: not verified at runtime; no behaviour assertion executed.
- Code reading: the logic looks sound. The draft is bound to the original plan id and revision. A newer confirmed plan revision gives a local `.stale`. Otherwise the original revision is sent and daemon `staleRevision`, `notAuthorized` and `outcomeUnknown` map to distinct outcomes, each with Hebrew copy. A `.submitting` marker is persisted before sending and is turned into `.unknown` on relaunch, so nothing is replayed.
- Production limit: `crates/knoblerd/src/phone.rs:32` allows only `project.get | events.subscribe | plan.approve | plan.reject | run.stop` for paired phones. A paired phone's draft therefore ends as `unauthorized` (refused with a reason) and never as accepted. That satisfies "accepted or rejected with reason" only via the rejection path. The implementer flagged this.
### UI shows last confirmed state and age
- `OfflineSyncView` shows revision, run state, a relative age from a 1 s `TimelineView` and the Mac-asleep/off/offline explanation in Hebrew. I only read it.
- It is not executed anywhere. `apps/ios/App/KnoblerApp.swift:13` still presents `PhoneRootView`. `OfflinePhoneRootView` is not wired in (the file is outside T72's paths), so the shipped app does not show this UI.
- Result: not verified (needs xcodebuild and a device).

## 3. Scope
`python3 scripts/plan.py scope T72` -> `7 files changed, 0 out of scope`.

## 4. Adversarial probe
- I tried the persistence-dependent probe, including a relocated storage path, to see whether the failure was a /tmp quirk. It is not: atomic replacement is denied in the sandbox generally.
- I checked the production allowlist against the draft send path. It leads to the unauthorized outcome, as the report says.

## 5. Defects and open items
- No defect found in the code read. Nothing failed an assertion; nothing ran.
- Open: the entry-point swap in `KnoblerApp.swift`, and the decision about authorizing `conversation.send` for paired phones.
- No unit tests exist under `apps/ios/Tests` for the store. The only coverage is the evidence probe.

## Needed from the lead, outside the sandbox
1. Change `PhoneRootView(runtime: runtime)` to `OfflinePhoneRootView(runtime: runtime)` in `apps/ios/App/KnoblerApp.swift`.
2. Run the probe: commands in `evidence/T72/REPORT.md`, section "Offline draft is accepted or rejected with reason". It should print four lines and exit 0.
3. Run `swift build --package-path apps/ios && swift test --package-path apps/ios`, then `cd apps/ios && xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build`.
4. Do the on-device steps in REPORT.md: sleep the Mac, check that revision, run state and age stay fixed while the age grows, then save a draft, relaunch and reconnect.

Open at requirement level (IOS-05): device behaviour, VoiceOver, Dynamic Type, and the paired `conversation.send` authorization decision.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 18:16: owner confirmed
VERDICT: PASS

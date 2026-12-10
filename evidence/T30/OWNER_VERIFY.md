# T30 Outside-Sandbox Verification (Lead/Owner)

- Timestamp: 2026-12-09 03:07 +02:00
- Worktree: `/Users/owner/Developer/KNOBLER-wt/T30` (branch `task-T30`)

## 1. Outside-Sandbox SwiftPM Build, Tests, and LaunchAgent Plist Lint

Command:
```sh
swift build --package-path apps/mac && swift test --package-path apps/mac && plutil -lint evidence/T30/com.knobler.knoblerd.plist
```

Deciding output:
```text
Build complete! (30.31 שנ׳)
Build complete! (5.23 שנ׳)
✔ Test run with 6 tests in 3 suites passed after 0.299 seconds.
evidence/T30/com.knobler.knoblerd.plist: OK
```

Result: **PASS** (exit 0).

## 2. Production Wiring and Deferred Live App Checks

- Production wiring (`ServiceFeatureModule.install(into: registry)`, `ServiceIntegration.startIfNeeded(controller: controller)`, and `ServiceEndpoint.resolve(configuration.endpoint)` retry loop) is applied immediately post-merge on `main` in `apps/mac/Features/Shell/MainShellView.swift`.
- `apps/mac/project.yml` resource embedding (`Contents/MacOS/knoblerd` + `Contents/Library/LaunchAgents/com.knobler.knoblerd.plist`) is deferred until in-flight `T95` merges (to avoid a merge conflict on `apps/mac/project.yml`) and finalized in `T22` (signed Release app build).
- Interactive logout/login, System Settings Login Items disable/re-enable, and live `pmset -g assertions` sleep/wake verification remain tracked on the installed signed Mac build in `T22`/`T23`.

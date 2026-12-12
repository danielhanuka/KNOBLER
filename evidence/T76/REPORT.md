# Report T76
1. Task T76, branch `task-T76`, attempt 12, Claude Code claude-sonnet-5-5. The branch does not yet contain T123 (on main); the supervisor syncs at merge.
2. Environment: macOS Darwin 27.2.0, Xcode 27.2. `swift build`/`swift test` fail here with `sandbox-exec: sandbox_apply: Operation not permitted` (manifest compile), so only `swiftc -parse` ran on the new and changed files (exit 0, no output).

3. Acceptance
   - Clause A: Swift test pairs over the TLS listener (`KNOBLERD_BIN`), reads a running test's output line by line, Hebrew intact; typing without a daemon grant is refused by the daemon, zero bytes reach the PTY.
     - Test: `apps/ios/Tests/KnoblerIOSTests/Terminal/PhoneTerminalDaemonTests.swift`. It starts the PTY and issues `device.grant` from the Mac's local socket, pairs `PhoneRuntime`, reads through `PhoneTerminalModel` over the paired transport, checks `test one: ok` appears before `test two: שלום ok`, then `sendLine` with no grant throws `noGrant` (daemon `not_authorized`) and the text is absent from phone and local reads. Then a 2 s grant lets typing echo, and after expiry it is refused again.
     - Command: `KNOBLERD_BIN=<cargo target>/debug/knoblerd swift test --package-path apps/ios --filter PhoneTerminalDaemonTests`
     - Result: **unverified** (SwiftPM cannot run in the sandbox). The daemon side is verified by T123: `cargo test -p kn --test phone_pty` passed.
   - Clause B: the phone root shows the terminal entry only when paired.
     - `PhoneRootView.swift` adds the terminal tab under `if runtime.showsTerminal` (`pairedMac != nil`). The test asserts `showsTerminal` false before pairing and after `unpair()`, true after pairing.
     - Result: **unverified** (same reason).
   - Clause C: commands for the lead (outside the sandbox):
     - `cargo build -p knoblerd` (main or the synced branch), then `KNOBLERD_BIN=<target>/debug/knoblerd swift test --package-path apps/ios`
     - `cd apps/ios && xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS Simulator,name=iPhone 16' build` (project and scheme names as in `apps/ios/project.yml`; check them there) and `xcrun simctl` for a launch; `unverified`.
4. Fixtures: none.
5. Files
   - `apps/ios/Features/Terminal/PhoneTerminalModel.swift`: grant logic removed; the daemon decides; `TerminalInputError` lives here.
   - `apps/ios/Features/Terminal/TerminalInputGrant.swift`: deleted.
   - `apps/ios/Features/Terminal/PhoneTerminalSource.swift`: source can use a closure or the shared `ManagerController`.
   - `apps/ios/Features/Terminal/PhoneTerminalView.swift`, `TerminalCopy.swift`: Hebrew copy and UI follow the daemon-owned grant.
   - `apps/ios/Features/Phone/PhoneTerminalEntry.swift` (new), `PhoneRootView.swift`, `PhoneRuntime.swift`: terminal tab only when paired.
   - `apps/ios/Tests/KnoblerIOSTests/Terminal/PhoneTerminalDaemonTests.swift` (new).
6. Requests: none outside paths. The branch lacks T123 until the supervisor syncs with main. `device.grant` is owner-only, so the phone cannot request a grant itself; the Mac owner issues it (`kn device grant`). If the owner wants an in-app "ask the Mac" flow, that needs a new contract method.
7. Open risks: nothing Swift was compiled in this session, so compile errors are possible. If the test sandbox forbids PTYs the test prints SKIPPED (set `KNOBLER_REQUIRE_PTY` to fail instead). Hebrew/RTL/VoiceOver audit and a device run are still open.

## Attempt 13 fixes (after review attempt 16 FAIL)
- D1: `PhoneTerminalDaemonTests.swift` binds `localText` with `let` before `#expect` (the `#expect` macro mis-expanded the chained `??`/`contains`).
- D2: `.phoneNavigationBar()` moved from `PhoneRootView` into `PhoneTerminalTab` (`PhoneTerminalEntry.swift`), so `PhoneTitleTests` sees 3 again.
- Command: `KNOBLER_REQUIRE_PTY=1 KNOBLERD_BIN=$PWD/target/debug/knoblerd evidence/T76/review/run-tests.sh <out>`
- Result: the terminal test passes against the real daemon ("T76 phone read: [test one: ok, test two: שלום ok]", no-grant refused, grant echoed). `PhoneTitleTests` passes. Only `RealDaemonTests` (IOS-01/02, `policyDenied` at req-10) fails; it fails the same way on main, so it is pre-existing. Not run by me: SwiftPM `swift test` (blocked in the sandbox) and `xcodebuild`.
- Lead commands: `KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios`; `xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS` (as in section 3, clause C).

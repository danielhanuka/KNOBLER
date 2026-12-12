# Review T76 — Claude Code claude-opus-5-5 (implementer: claude:sonnet), review attempt 17

## 1. Rebuilt from the task branch at 1f9e128
- The branch already contains main at c08288b (merge 5f8b99b), so T123 is in.
- `cargo build -p knoblerd` → `Finished dev profile ... in 0.06s` (up to date).
- `KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios --scratch-path <scratch>` → `sandbox-exec: sandbox_apply: Operation not permitted` (manifest compile). SwiftPM cannot run inside this sandbox.
- So I used the reviewer harness `evidence/T76/review/run-tests.sh`. It builds KnoblerKit, the `apps/ios/Features` module and every file in `apps/ios/Tests` with plain `swiftc`, then runs them through Swift Testing's entry point.
- I also type-checked for iOS. I built the KnoblerKit module for `arm64-apple-ios17.0-simulator`, then ran `swiftc -typecheck` with the same target on `apps/ios/Features` + `apps/ios/App`. Result: exit 0, and the only diagnostic is a warning (`KnoblerApp.swift:4` ModuleSelfImport).

## 2. Accept clauses, rerun by me
Command: `KNOBLER_REQUIRE_PTY=1 KNOBLERD_BIN=$PWD/target/debug/knoblerd sh evidence/T76/review/run-tests.sh <out>` (all 24 tests in 7 suites)
```
T76 phone read: ["test one: ok", "test two: שלום ok"]
T76 typing without a grant: refused by the daemon, nothing echoed
T76 typing under a grant: echoed
✔ Test "paired phone reads a running test line by line, Hebrew intact; typing needs the daemon's grant" passed after 9.055 seconds.
✔ Suite "Phone terminal against the real daemon over TLS (IOS-07)" passed after 9.056 seconds.
✔ Test "tab titles are inline with an opaque bar, set on every tab" passed after 0.002 seconds.
✘ Test "pair; same plan, diff and status; one dispatch from two approvals; STOP; revoke refuses" ... RealDaemonTests.swift:12:6: Caught error: .rpcError(... id: "req-10", ... kind: policyDenied ...)
✘ Test run with 24 tests in 7 suites failed after 11.285 seconds with 2 issues.
```
The only failure is `RealDaemonTests`, and it is not from T76. I exported main (c08288b) with `git archive main apps/ios apps/KnoblerKit` and ran the same harness on main's `RealDaemonTests.swift`. It fails identically:
```
✘ ... RealDaemonTests.swift:97:9: Expectation failed: results.filter { ... }.count == 1
✘ ... RealDaemonTests.swift:12:6: Caught error: .rpcError(... id: "req-10" ... kind: policyDenied ...)
```
T76 does not touch that file or the code it drives.

**A. Swift test under `Tests/KnoblerIOSTests/Terminal/` pairs over TLS (`KNOBLERD_BIN`), reads a running test line by line with Hebrew intact; typing without a daemon grant is refused by the daemon, zero bytes reach the PTY: pass**
- File: `apps/ios/Tests/KnoblerIOSTests/Terminal/PhoneTerminalDaemonTests.swift`.
- The daemon runs with `--lan 127.0.0.1:0`, and the phone pairs through `PhoneRuntime.pair` (mutual TLS).
- The test checks that line one is present before line two arrives (the `sleep 2` in the PTY command keeps them apart), and that the Hebrew line comes through intact.
- The write without a grant raises `noGrant`, which the client maps from the daemon's `not_authorized`. The Mac's local `workspace.pty.read` then shows no trace of the typed text.
- `KNOBLER_REQUIRE_PTY=1` was set, so the test could not take its SKIP path.

**B. The phone root shows the terminal entry only when paired: pass**
- `PhoneRootView.swift` adds the terminal tab only `if runtime.showsTerminal`, which is defined as `pairedMac != nil` in `PhoneTerminalEntry.swift:6`.
- The test checks it is false before pairing, true after pairing, and false after `unpair()`.

**C. REPORT.md names the `swift test` and `xcodebuild` commands for the lead: pass**
- REPORT §3 clause C and the "Attempt 13" block name `KNOBLERD_BIN=… swift test --package-path apps/ios` and `cd apps/ios && xcodegen generate && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS …`.
- The scheme and project name `KnoblerIOS` match `apps/ios/project.yml`.

Both defects from review attempt 16 are fixed:
- **D1:** the `let localText` binding is at line 106.
- **D2:** `.phoneNavigationBar()` is now inside `PhoneTerminalTab`, and `PhoneTitleTests` passes.

## 3. Scope
`python3 scripts/plan.py scope T76` → `17 files changed, 0 out of scope`

## 4. Adversarial probe
File: `evidence/T76/review/AdvPtyScopeTests.swift`. It uses the same setup, but the phone calls `workspace.pty.write` directly on its paired TLS controller. That skips `PhoneTerminalModel`, so a client-side gate could not hide anything. The test also starts a second PTY B (`/bin/cat`), and the Mac grants the phone access to PTY A only.
```
ADV raw write A without grant: refused: ... code: -32003, message: "אין הרשאת הקלדה במסוף הזה. הבעלים צריך לאשר אותה ב-Mac. דבר לא נשלח למסוף.", ... kind: notAuthorized
ADV raw write B with grant only on A: refused: ... code: -32003 ... kind: notAuthorized
ADV raw write A with grant: ACCEPTED
ADV PTY A text: "test one: ok\r\nrawA-granted\r\n"
ADV PTY B text: ""
✔ Test run with 1 test in 1 suite passed after 2.555 seconds.
```
- The refusal comes from the daemon, not the client.
- The grant covers one PTY only: zero bytes reached PTY B, and the write refused on A without a grant never appears in A.
- The refusal is in Hebrew.

One side note: my first draft sent the wrong payload key (`text` instead of `data`). Without a grant, that request was still answered `not_authorized`, so the daemon checks authorization before it validates the payload. That order is good.

## 5. Defects
None in T76's paths.

Notes for the lead (do not change the verdict):
- `RealDaemonTests` (IOS-01/02) fails on main with `policyDenied` at req-10. This was already failing before T76; file it separately.
- The work statement says "request the grant from the daemon". Here the phone has no in-app grant request: the owner issues `device.grant` on the Mac, and the daemon enforces it. REPORT §6 records this and the contract method a phone-side request would need. The Accept clause does not require a phone-side request.

## Open at requirement level
- A run on the owner's physical iPhone and the Hebrew/RTL/VoiceOver audit of the terminal screen.
- The lead runs SwiftPM `swift test --package-path apps/ios` and the iOS `xcodebuild` outside the sandbox.
  - Here, the swiftc harness and the iOS Simulator type-check both pass.

VERDICT: PASS

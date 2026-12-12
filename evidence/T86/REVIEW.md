# Review T86 — Claude Code, Opus 5.5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch at 06a40b5
`swift build --package-path apps/ios` cannot run in this sandbox. Verbatim: `sandbox-exec: sandbox_apply: Operation not permitted` (manifest compile). I used the implementer's bare-`swiftc` route, with outputs in my scratchpad:

```sh
T=$SCRATCH/sw
swiftc -swift-version 5 -parse-as-library -emit-module -emit-library -static -module-name KnoblerKit -o $T/libKnoblerKit.a -emit-module-path $T/KnoblerKit.swiftmodule $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift')   # exit 0
swiftc -swift-version 5 -parse-as-library -emit-module -emit-library -static -module-name KnoblerPhone -I $T -L $T -lKnoblerKit -o $T/libKnoblerPhone.a -emit-module-path $T/KnoblerPhone.swiftmodule apps/ios/Features/Academy/*.swift   # exit 0
```
iOS typecheck: I built the KnoblerKit module with `-target arm64-apple-ios17.0 -sdk iPhoneOS27.2.sdk`, then ran `swiftc -typecheck` on `apps/ios/Features/Academy/*.swift` with the same target and SDK. It returned exit 0 with no diagnostics.

`CHECKS.txt`: `CHECKS: PASS` (ci --fast PASS; `apps/mac` was skipped for the sandbox).

## 2. Accept: "lesson progress matches the Mac"
Probe: `main.swift` = `import KnoblerPhone; let r = await AcademyAcceptance.run(); print(r.text)`, linked against the libraries above.
```
CLAUSE PASS: every command, error, decision and diff offers three depths citing the actual event
CLAUSE PASS: a progress file written by the Mac decodes on the phone and keeps its values
CLAUSE PASS: phone work done offline reaches the Mac and both show identical progress
after sync phone == mac; git score=2, completed=["git-readme"], explained=["evt-cmd", "evt-dec"], pending=0
CLAUSE PASS: an unreachable Mac loses nothing; a later sync converges; a repeat sync changes nothing
CLAUSE PASS: progress and unsent work survive a restart of the app
CLAUSE PASS: learning mode off hides every lesson and offer, keeps data, and the setting syncs
RESULT pass
```
`diff` against `evidence/T86/acceptance-output.txt`: identical. sha256 `62724381629fed6c9dac53e03f072277c4312f8a47a53b37d209601c30ccc1ab` matches the report.

`diff apps/mac/Features/Academy/AcademyEngine.swift apps/ios/Features/Academy/AcademyEngine.swift`: no output. The engine is byte-identical.

Weakness of the implementer's test: its "Mac" is a second *phone* `AcademyStore`. I therefore built an independent check against the **real Mac code** (section 4). **Result: pass.**

## 3. Scope
`python3 scripts/plan.py scope T86` → `11 files changed, 0 out of scope`

## 4. Adversarial probe (`evidence/T86/review-adversarial-probe.swift`, output in `review-adversarial-output.txt`)
I compiled `apps/mac/Features/Academy/{AcademyEngine,AcademyStore,AcademyCopy}.swift` as module `MacAcad` and linked it beside `KnoblerPhone`. I gave both stores the same clock and the same owner actions:
- three forced explains;
- one unaided event;
- one right and one wrong exercise;
- depth set to advanced.

Each store wrote to its own `FileAcademyPersistence` file.
```
A same-actions JSON equal: true
  files byte-equal: true
B mac reads phone file equal: true status: nil
  reviewDue mac==phone: true []
C after lost-response retry git score: 2 (single apply would be 1 )
```
- A and B: the phone's mastery scores, spaced-review boxes, review dates, exercises and file format are byte-identical to the real Mac store's. The real Mac app loads the phone's file without a corruption notice.
- C: replaying `[AcademyOp]` is not idempotent. If the Mac applies a push and the reply is lost, the phone sends the ops again and evidence is counted twice. No transport exists yet (`academy.*` is not served), so the Accept is not affected today. The implementer recorded this risk in CHECKPOINT.md.

## 5. Defects
- `apps/ios/Features/Academy/AcademySync.swift:11-33,83-99` (non-blocking): ops have no id or batch id, so a retried push double-counts mastery evidence. To reproduce, run probe C. When `academy.apply` is specified, it must carry op ids and the Mac must dedupe them.
- `AcademyAcceptance.swift:16-30` (test design, non-blocking): the in-package acceptance stands in a phone store for the Mac. The real-Mac parity is shown only by this review's probe. I suggest adding it as a test once `swift test` can run.

## Open at requirement level (does not change the verdict)
- No real phone↔Mac transport yet. This needs the daemon `academy.progress` / `academy.apply` contract, and Mac-side `apply(ops:)` in `apps/mac/Features/Academy`. Both are outside T86's paths and are filed under Requests in REPORT.md.
- The view is not wired into `PhoneRootView`. Surface Kit is not embedded on the phone (a native SwiftUI view is used instead). SwiftUI rendering, the device run and the Hebrew device checklist are not covered here; they belong to G6.
- For the lead to run outside the sandbox:
  - `swift test --package-path apps/ios`
  - `xcodegen generate --spec apps/ios/project.yml && xcodebuild -project apps/ios/KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'platform=iOS Simulator,name=iPhone 16' build`

VERDICT: PASS

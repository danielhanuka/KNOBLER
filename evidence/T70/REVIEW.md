# Review T70 — Claude Code / claude-opus-5-5 (implementer: claude:sonnet / claude-sonnet-5-5)

Review attempts 1–3 never ran: their logs show usage-limit errors (`review-{1,2,3}.jsonl`). This is the first real review.

## 1. Rebuilt from the task branch at ee1aba8
Command (SwiftPM cannot run in the agent sandbox; this is the implementer's swiftc script):
```
TMPDIR=/private/tmp/claude-501/s/665198779682/scratchpad/t/ bash evidence/T70/run-tests.sh
```
Output (deciding lines):
```
iPhone SDK type-check: ok
✔ Test fileAppearsInTaskWithMatchingHash() passed after 0.047 seconds.
✘ Test imageSentThroughModelAppearsWithHash() recorded an issue at MediaTests.swift:87:9: Expectation failed: model.sent.map(\.hash) == [hash]
↳   model.notice → "אי אפשר לקרוא את הקובץ. דבר לא נשלח. בחרו אותו שוב."
✘ Test sameFileSentTwiceIsListedOnce() recorded an issue at MediaTests.swift:256:9: ...
✘ Test run with 15 tests in 1 suite failed after 0.047 seconds with 4 issues.
```
So the committed `test-output.txt` (15/15) does **not** reproduce here as shipped: 13/15 pass.

Root cause, isolated:
- A minimal program doing `Data([1,2,3]).write(to:, options: .completeFileProtection)` fails with
  `NSCocoaErrorDomain Code=513 ... NSPOSIXErrorDomain Code=1 "Operation not permitted"` in the scratchpad, in `/tmp` and in the supervisor's `TMPDIR` (`.knobler-dev/tmp/T70/`), while a plain `write(to:)` to the same folders prints `plain ok`. The same happens with Claude Code's sandbox switched off, so the denial comes from the supervisor's Seatbelt (setting a data-protection class), not from the code. The implementer's session evidently ran under a profile that allowed it (impl-2.jsonl shows the same command passing).
- A scratch copy of the tree with only `, options: .completeFileProtection` removed from `apps/ios/Features/Media/MediaViews.swift:69` → `iPhone SDK type-check: ok`, `✔ Test run with 15 tests in 1 suite passed`.
On an iPhone `.completeFileProtection` is the correct choice for a camera image in temp storage, so I do not count this as a product defect. It is a test-portability defect (see 5).

## 2. Accept clause: "file and image sent from the phone appear in the task with matching hash"
- File: `fileAppearsInTaskWithMatchingHash` — 100 000 bytes uploaded in 8 KiB chunks through `AttachmentUploader` to the in-memory twin of `crates/knoblerd/src/media` `Uploads`; stored bytes equal the source and the receipt hash equals `/usr/bin/shasum -a 256`. **pass** (as shipped).
- Image: `imageSentThroughModelAppearsWithHash` (JPEG through `AttachmentModel.send(imageData:)`). **fail as shipped in this sandbox** (environment, see 1); **pass** with the data-protection option removed, plus my probe `probeImageStoredMatchesShasum` (123 461-byte JPEG named `שלום.jpg`: stored bytes' `shasum -a 256` equals the hash on the phone's list, and the Hebrew name is kept) → `✔ ... passed`.
- I compared the twin with `crates/knoblerd/src/media/mod.rs` (`begin`/`offset`/`append` with `Offset { expected }` and `Overrun`, `finish` with `Incomplete` and `HashMismatch`): the same rules.
- Result: **pass at the phone boundary**. "In the task" against the real daemon is **unverified** and cannot be verified by anyone yet: there is no `attachment.*` RPC in `crates/`, `docs/CONTRACTS.md` or `tools/kcp-mock` (`grep -rn 'attachment\.\(begin\|append\|finish\)'` → no hits), and `Uploads::finish` binds to a project, not a task. That work is outside `apps/ios/Features/Media/**` (see Open at requirement level).

## 3. Scope
```
$ python3 scripts/plan.py scope T70
11 files changed, 0 out of scope
```
Supervisor `CHECKS.txt`: `CHECKS: PASS` (the `apps/mac` step was skipped in the sandbox).

## 4. Adversarial probes (scratch copy, 17 tests: `✔ Test run with 17 tests in 1 suite passed`)
- `probeBeginBeyondSizeIsNotSuccess`: a daemon whose `begin` claims `size+999` bytes and whose `finish` answers another hash → `AttachmentError.hashMismatch`; nothing is reported as sent. pass.
- `probeImageStoredMatchesShasum`: described in 2. pass.
- Existing coverage I checked by reading the code: a daemon that never advances → `stalled` (bounded at 3 resyncs, no infinite loop); corrupted transfer refused by the hash check; a lost append answer resumes from the daemon's offset.

## 5. Defects
1. `evidence/T70/MediaTests.swift:81-89` and `:252-257` with `apps/ios/Features/Media/MediaViews.swift:69` — the image tests depend on the host allowing `.completeFileProtection`. Under the reviewer Seatbelt profile the write fails with EPERM and 2/15 tests fail. To reproduce: run the command in 1. Fix suggestion (non-blocking): make the write options injectable (`AttachmentModel(…, writeOptions:)`, default `.completeFileProtection` on iOS) and pass `[]` in the macOS-host tests. The iPhone behaviour itself is right.
2. Minor: `test-output.txt` and the REPORT present a 15/15 pass with no note that it depends on the host's data-protection support.

## Open at requirement level (IOS-03; does not change this verdict)
- Daemon/contract: `attachment.begin|append|finish` RPCs with `task_id` binding (the REPORT's Requests give the proposed shapes). No ledger task covers this yet; the lead should add one.
- Wiring `AttachmentSheet`, `DiffView`, `LiveEventsView` into `PhoneRootView`; `NSCameraUsageDescription` (Hebrew) in `Info.plist`; moving `MediaTests.swift` into `apps/ios/Tests/KnoblerIOSTests`.
- Camera, file picker and SwiftUI rendering on a simulator or device. For the lead, outside the sandbox: `cd apps/ios && swift test` (after the move), then `xcodegen generate --spec apps/ios/project.yml && xcodebuild -scheme KnoblerIOS -destination 'platform=iOS Simulator,name=iPhone 16' build`.

VERDICT: PASS

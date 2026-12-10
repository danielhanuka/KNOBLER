# Review T29 — OpenCode GPT-6 Luna (implementer: claude:sonnet; attempt 5)

## 1. Rebuild

Task branch `task-T29`, HEAD `2fbcf2db08edb1d2624e8e8d3f744847ff34d6db`.

- `cd apps/ios && swift test --scratch-path ../../evidence/T29/review-swiftpm` — exit 1. Deciding output:
  ```
  error: 'ios': Invalid manifest (compiled with: [...])
  sandbox-exec: sandbox_apply: Operation not permitted
  ```
- From `apps/ios`, `xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS Simulator' -derivedDataPath "$PWD/../../evidence/T29/review-derived" CODE_SIGNING_ALLOWED=NO build` — exit 74. Deciding output:
  ```
  Resolve Package Graph
  Package: knoblerkit
  Resolved source packages:
    KnoblerKit: (null)
  Failed saving result bundle for error: You don’t have permission to save the file “ResultBundle_2026-09-12_02-36-0034.xcresult” in the folder “T”.
  xcodebuild: error: Could not resolve package dependencies:
    error: permissionDenied
  ```
- Build outputs were directed under `evidence/T29/` and removed after the attempt. `git diff --stat 288003c HEAD -- apps/ios` produced no output (iOS sources unchanged since that revision). The preinstalled simulator app launched, but its binary provenance against HEAD could not be independently proven without a successful rebuild.
- Simulator: `xcrun simctl bootstatus 71B145B5-F1EA-417A-B13A-359E3BE2F8BE -b` -> `Finished`. `simctl listapps` identifies `app.knobler.ios`, display name `קנובלר`.

## 2. Accept clauses rerun

### “runs in the iOS simulator against the mock”

I ran a fresh `python3 -u -B tools/kcp-mock/server.py --directory evidence/T29/review-mock-<stage>` for each stage, then launched the installed app with:

`xcrun simctl launch 71B145B5-F1EA-417A-B13A-359E3BE2F8BE app.knobler.ios --kcp-ws <fresh mock websocket> --kcp-token-file <mock token file> --state-file <stage>/phone.json --tab <tab> --scenario <stage>`

Observed launch output:

| Stage/tab | `simctl launch` output | Persisted deciding state |
|---|---|---|
| proposed / plan | `app.knobler.ios: 12109` | `currentRev: 4`, proposal `plan-1` state `proposed`, `paths: ["tests/demo.txt"]`, workers `worker-a, worker-b`, evidence `diff, check`, budget `0` |
| approved / plan | `app.knobler.ios: 13424` | `currentRev: 5`, proposal state `approved` |
| running / diff | `app.knobler.ios: 15151` | `currentRev: 9`, unified diff `+expect demo`, check `demo-check`, exit `0` |
| stopped / status | `app.knobler.ios: 15563` | `currentRev: 10`, `lastSeq: 10`, run state `stopped`, `workPreserved: true` |

`xcrun simctl io <UDID> screenshot evidence/T29/review-{proposed,approved,running,stopped}.png` succeeded for all four screenshots. Result: **pass** for simulator runtime against the mock. The launch scenarios exercise the approve/start/STOP commands through the runtime; I did not tap the native confirmation dialog manually.

### “screens match the Mac at the same revision” / IOS-01

I inspected the four simulator screenshots and compared their values with the mock state and `apps/mac/Tests/KnoblerMacTests/MacOwnerScenarioTests.swift` assertions. The Mac scenario asserts proposal path `tests/demo.txt`, run revision 9, diff `+expect demo`, check `demo-check`/0, and stopped revision/sequence 10. The iPhone showed those same values at those revisions, plus the same worker/evidence/budget proposal values. Visual RTL inspection confirms Hebrew labels and direction-aware placement (Plan values at the right edge; Status labels right and numeric values left), code/diff kept LTR, and the red STOP control visible on each screen.

OCR command and deciding output:

- `swift /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T29/opencode/ocr.swift evidence/T29/review-proposed.png` ->
  ```
  tests/demo.txt
  worker-a, worker-b
  diff, check
  n0714
  ```
  `n0714` is OCR’s mangling of the Hebrew revision label plus revision 4; the screenshot visibly shows `גרסה 4`.
- Same command with `review-approved.png` -> `tests/demo.txt`, `worker-a, worker-b`, `diff, check`, `n071 5`; screenshot visibly shows revision 5 and approved label.
- Same command with `review-running.png` ->
  ```
  пху тір: 0 demo-check п77 л7179:
  texpect demo
  ```
  The diff line is OCR’d as `texpect demo`; visual inspection shows `+expect demo`, and the mock state records `+expect demo` and exit code 0.
- Same command with `review-stopped.png` -> `10`, `10`, `Demo`, `2`; screenshot shows revision/sequence 10, stopped run, two steps, and preserved-work notice.

IOS-01 task-level match: **pass**. Physical-device installation/LAN is not claimed here; it is deferred to T19.

### HEB-01 — “Every screen mirrors correctly; no hard-coded left/right; Hebrew strings complete”

- `grep -RInE '\\.padding\\([[:space:]]*\\.(left|right)|alignment:[[:space:]]*\\.(left|right)|Edge\\.Set\\.(left|right)' apps/ios/App apps/ios/Features || echo 'no physical left/right alignment hits'` ->
  ```
  no physical left/right alignment hits
  ```
- Inline source audit of the iOS Swift files -> `Swift files scanned: 5`; `physical left/right alignment hits: none`; `root direction pinned RTL: True`; `root locale pinned Hebrew: True`; `PhoneCopy.swift: 11 string literals; missing Hebrew: []`; shared `HebrewCatalog.UI`: `59 string literals; missing Hebrew: []`.
- Visual inspection of proposed/approved Plan, Diff and stopped Status screenshots confirms mirrored Hebrew labels, logical RTL presentation, code/diff values kept LTR, and no missing Hebrew chrome strings in the displayed screens.

HEB-01: **pass**.

## 3. Scope

`python3 scripts/plan.py scope T29` ->
```
33 files changed, 0 out of scope
```

Only review evidence was added by this reviewer.

## 4. Adversarial probe

Launched Status with an unreachable endpoint and a deliberately invalid token file:

`xcrun simctl launch 71B145B5-F1EA-417A-B13A-359E3BE2F8BE app.knobler.ios --kcp-ws ws://127.0.0.1:9/kcp --kcp-token-file evidence/T29/review-adversarial/bad-token --state-file evidence/T29/review-adversarial/phone.json --tab status`

Observed:
```
exit=0; output=app.knobler.ios: 27035
screenshot exit=0
state-file exists=False
```
`review-adversarial/offline.png` shows a Hebrew disconnected state, reconnect action, no project/run data, and disabled STOP. The app did not crash.

## 5. Defects and open-at-requirement-level items

- No blocking product defect found in the simulator evidence.
- Build freshness remains unverified: `swift test` and Xcode build are blocked by sandbox permissions. Requests: lead must run outside the sandbox `cd apps/ios && swift test`, then `xcodegen generate --quiet --spec project.yml && xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination "generic/platform=iOS Simulator" -derivedDataPath "$PWD/.build/xcode" CODE_SIGNING_ALLOWED=NO build`.
- Native approve confirmation-dialog tap was not automated; the mock scenario exercises the approval command and verifies revision 5.
- Open at requirement level: physical iPhone over LAN acceptance at T19; it does not change this task’s verdict.

VERDICT: PASS

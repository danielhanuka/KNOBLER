# Report T102

## 1. Task and revision

- Task: T102, Mac folder project picker, Hebrew proposal/approval, per-entity revisions and plan-digest approval.
- Branch: `task-T102`.
- Base revision: `9a05d9d05915bb0d8e648c33c06937a30ae860b0`.
- Implementer: OpenCode, Kimi K3.1 Pro (`opencode-go/kimi-k3.1-pro`).
- No commit, merge, push or ledger edit was made.

## 2. Environment actually used

- Hardware: arm64 Mac.
- OS: macOS 27.2.1 (26B131).
- Swift: `swift-driver version: 1.168.6 Apple Swift version 6.4.2 (swiftlang-6.4.2.1.9 clang-2100.4.1.1)`; target `arm64-apple-macosx27.2.0`.
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)`; `cargo 1.100.1 (3acc79c0c 2026-11-05)`.
- Xcode 27.2 (27B52), XcodeGen 2.46.0.
- The real acceptance daemon was built from this worktree with:

  ```sh
  CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/cargo-target cargo build -p knoblerd
  ```

  Deciding output: `Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.90s`.

## 3. Acceptance

### Clause A — project folder, Hebrew answer/revision, digest approval and non-Git error

> The owner opens the disposable test project from the Mac app, sends a Hebrew goal, sees the answer and the plan revision, and approves it with no `stale_revision` or `policy_denied`; a folder that is not a Git repository gets a Hebrew error.

**Real T99 daemon + Mac `ManagerController` flow: pass. Literal app launch and `NSOpenPanel` interaction: unverified (nested Seatbelt; lead steps below).**

The disposable repository contained a committed Hebrew `README.md` at Git HEAD `6b4626103fb265870d81ce03dcc44caede9c63e8`. The plain sibling directory was not a Git repository. The harness was compiled directly because SwiftPM is blocked in this sandbox:

```sh
swiftc -module-name T102Acceptance \
  -o /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/t102-acceptance \
  $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift' -print | sort) \
  evidence/T102/Acceptance/Sources/T102Acceptance/AcceptanceMain.swift
```

The final daemon was started with:

```sh
mkdir -p /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/data \
         /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/plain
chmod 700 /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/data
/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/cargo-target/debug/knoblerd \
  --root /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/data --port 0
```

Ready output named the socket:

```text
{"origin":"http://127.0.0.1:50448","pid":40484,"socket":"/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/data/daemon.sock"}
```

Acceptance command:

```sh
/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/t102-acceptance \
  real \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/data/daemon.sock \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real/repo \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/plain \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real6/mac-session.json
```

Verbatim final output (exit 0):

```text
PASS real project.create root=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real/repo
PASS Hebrew logical bytes and Surface Kit isolation ranges
PASS Hebrew answer and proposal revision: rev=1 digest=8e1f1cd14aed31dd36adfd5f4a89d5b24c61128d54bc9ea42e535b47e5999366
PASS approval: state=approved expected_rev=1 digest=8e1f1cd14aed31dd36adfd5f4a89d5b24c61128d54bc9ea42e535b47e5999366
PASS relaunch: messages=2 plan_rev=2
PASS real same-folder reopen after relaunch: no duplicate project, conversation preserved
PASS real non-Git folder: התיקייה שנבחרה אינה מאגר Git.
T102 REAL DAEMON ACCEPTANCE PASS
```

`git -C /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/real/repo status --short` after approval produced no output.

The independent adversarial harness advanced the project to revision 4 before creating a plan. It proves that `conversation.send` still used new-plan `expected_rev=0`, and approval then used plan revision 1 rather than project revision 4:

```sh
T102_SCRATCH=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/t102-acceptance
```

Verbatim output (exit 0):

```text
PASS project.create root and per-entity send: project_rev=4 conversation.send expected_rev=0
PASS Hebrew logical bytes and Surface Kit isolation ranges
PASS Hebrew answer and proposal revision: rev=1 digest=c2c6f8f402d039ae6b2e4d7ab6752a5593d0ab320c8047a7dd959a9b05f8edbf
PASS approval: state=approved expected_rev=1 digest=c2c6f8f402d039ae6b2e4d7ab6752a5593d0ab320c8047a7dd959a9b05f8edbf
PASS relaunch: messages=2 plan_rev=2
PASS non-Git folder: התיקייה שנבחרה אינה מאגר Git.
T102 SCRIPTED ACCEPTANCE PASS
```

Implementation points demonstrated above:

- The native `NSOpenPanel` chooses folders only; `project.create` receives the canonical root and folder display name.
- A stable ASCII-safe project ID is derived from the root. This is necessary because an initial probe using the raw path as `project_id` was rejected by the real registry; the exact root remains unchanged in payload.
- `project.created`, `project.updated` and `project.opened` update the project projection. Listed real projects reopen through the same idempotent root operation.
- `PlanProposal.digest` reads `digest`/`plan_digest`; the card renders `proposal.rev` with Western digits.
- `plan.approve` requires and sends `plan_id` plus `digest`, with `expected_rev` read from `revisionsByEntity[plan_id]`.
- `conversation.answered.payload.presentation` is shown when `text` is absent (the T99 wire shape). The controller waits for the matching answer as well as the plan revision, closing an event/response race found by the first harness run.
- Non-Git `invalid` is mapped to three-part Hebrew copy and leaves the picker open.

### Clause B — MAC-01 keyboard-only owner scenario and relaunch

> Keyboard-only run of the owner scenario; conversation persists across relaunch.

**Keyboard command/controller scenario and persistence: pass. Physical keyboard focus traversal in the launched app: unverified (needs lead run outside sandbox).**

The final legacy mock was started with:

```sh
mkdir -p /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/mock2
chmod 700 /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/mock2
/usr/bin/python3 -B tools/kcp-mock/server.py \
  --directory /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/mock2
```

Acceptance command:

```sh
/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/t102-acceptance \
  legacy \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/mock2/kcp.sock \
  /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/mock2/legacy-session.json
```

Verbatim output (exit 0):

```text
T102 LEGACY KEYBOARD OWNER PASS rev=10 seq=10 messages=2 diff=1 history=10 STOP=stopped
```

This path executes `KeyboardCommand` for picker/open, new conversation, composer focus, Hebrew send, proposal, approval, run, diff, history and STOP. It also checks Hebrew history search and restores two messages plus ten history events in a new controller loaded from disk.

### Build/type-check evidence

All KnoblerKit sources and all 60 Mac feature Swift files type-check. The direct compiler check used the already pinned SwiftTerm module only for its interface:

```sh
OUT=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/modules
mkdir -p "$OUT"
swiftc -emit-module -parse-as-library -module-name KnoblerKit \
  -emit-module-path "$OUT/KnoblerKit.swiftmodule" \
  $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift' -print | sort)
swiftc -typecheck -module-name KnoblerMac \
  -I "$OUT" \
  -I /Users/owner/Developer/KNOBLER/.knobler-dev/release/phase2-rc1/xcode/Build/Products/Release \
  $(find apps/mac/Features -name '*.swift' -print | sort)
```

Result: exit 0. Only pre-existing warnings were emitted: `@preconcurrency` has no effect in `TerminalScreenView.swift:80`, and `installTap` is deprecated in `DictationEngine.swift:147`.

`git diff --check` produced no output (pass).

### SwiftPM status — unverified, not claimed as a pass

Attempts included:

```sh
swift build --package-path apps/KnoblerKit --scratch-path evidence/T102/.build-kit --disable-sandbox
swift build --package-path apps/KnoblerKit \
  --scratch-path /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T102/opencode/swift-kit \
  --disable-sandbox
```

Both reached nested build-service denial; deciding verbatim text was:

```text
error: unexpected service error: build aborted due to an internal error: unable to write manifest to '.../XCBuildData/.../manifest.json': Error Domain=NSCocoaErrorDomain Code=513 ... NSUnderlyingError=... "Operation not permitted"
```

The deprecated native build system also failed to produce `output-file-map.json`. Consequently `swift test --package-path apps/KnoblerKit` and `swift test --package-path apps/mac` are **unverified**. This matches the existing nested-Seatbelt skip documented in `scripts/ci.sh:151-157`; no sandbox rule was bypassed.

### Exact lead command outside the sandbox

From the task worktree, the lead must run the normal SwiftPM suites and the actual app build:

```sh
cd /Users/owner/Developer/KNOBLER-wt/T102
swift test --package-path apps/KnoblerKit
swift test --package-path apps/mac --scratch-path "$PWD/apps/mac/.build/swiftpm"
xcodegen generate --quiet --spec apps/mac/project.yml
xcodebuild -quiet \
  -project apps/mac/Knobler.xcodeproj \
  -scheme Knobler \
  -destination 'platform=macOS' \
  -derivedDataPath "$PWD/apps/mac/.build/xcode" \
  CODE_SIGNING_ALLOWED=NO \
  -skipPackagePluginValidation \
  build
```

Then start `knoblerd` on a private test data root and launch with its printed socket:

```sh
open "$PWD/apps/mac/.build/xcode/Build/Products/Debug/Knobler.app" \
  --args --kcp-unix '/absolute/path/to/private-test-data/daemon.sock'
```

Lead UI steps: use only the keyboard to open the project picker, activate the default folder button, choose the disposable Git folder in the system panel, send `להוסיף בדיקות ולעדכן את התיעוד`, verify the Hebrew answer and `גרסה: 1`, approve with the native approval shortcut, and confirm there is no `stale_revision`/`policy_denied`. Relaunch and verify the same two messages. Repeat folder selection for the plain directory and verify `התיקייה שנבחרה אינה מאגר Git.` plus preserved/next-step text. No `simctl` command applies to this Mac-only task.

## 4. Fixture hashes and Hebrew audit

### SHA-256

```text
d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3  fixtures/hebrew/corpus.json
dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c  fixtures/hebrew/messages.json
a9b1cc15181b7e1520c1e0e48939eb2df86108f1da37769b5ae7f3835d48d388  disposable repo README.md
6245e8dd8367c26d17e053aa751ef50fe50d521d09aa8038bfe882d541a0af8a  evidence/T102/Acceptance/Package.swift
bda74fcbdd0be7e26e64c99ce5dd8b5e1d4a46113243227c3af1e8d345b842d2  evidence/T102/Acceptance/Sources/T102Acceptance/AcceptanceMain.swift
```

`python3 fixtures/hebrew/test_fixtures.py` output:

```text
...
----------------------------------------------------------------------
Ran 3 tests in 0.003s

OK
```

A static scan equivalent to `MacHebrewRTLAuditTests` reported:

```text
Mac Hebrew static audit PASS: 60 Swift files, zero bidi controls, zero physical left/right layout calls
```

| Surface | Fixture/checklist item | Device/OS | Result and evidence |
|---|---|---|---|
| Project picker | `path`: root display remains separate LTR monospaced text; chrome and panel copy are Hebrew | macOS 27.2.1 source audit | **pass (static)**; no screenshot |
| Project picker | `plain` + every error rule: non-Git happened/preserved/next text | Real daemon, macOS 27.2.1 | **pass**; real output above |
| Project picker | Clipboard/caret/selection/search | Needs launched app | **unverified (needs lead Mac run)** |
| Project picker | Keyboard-only system panel, default/cancel actions | Needs launched app | **unverified (needs lead Mac run)** |
| Project picker | VoiceOver order, largest Dynamic Type, dark-mode contrast | Needs launched app | **unverified (needs lead Mac run)**; no screenshot |
| Chat/Surface Kit | `plain`, `path`, `model`, `command`, `english-first`: exact logical bytes and valid isolation ranges | Scripted + real daemon, macOS 27.2.1 | **pass** for logical data/ranges; output above |
| Chat/Surface Kit | Full corpus rendering, clipboard byte round-trip, caret/selection | Needs Surface Kit in launched app | **unverified (needs lead Mac run)**; corpus data tests pass, no visual claim |
| Chat/Surface Kit | Hebrew keyboard input and shortcut layout | Controller path on macOS 27.2.1; physical layout not driven | **pass (command path)**, **unverified (physical Hebrew keyboard)** |
| Chat/Surface Kit | VoiceOver, Dynamic Type, dark mode, visual block direction | Needs launched app | **unverified (needs lead Mac run)**; no screenshot |
| Proposal card | `version`, `date-currency`: revision uses separate Western-digit text and Hebrew label | Source audit, macOS 27.2.1 | **pass (static/projection)**; revision 1 verified in real flow |
| Proposal card | VoiceOver order, keyboard approval, Dynamic Type/dark mode | Needs launched app | **unverified (needs lead Mac run)**; no screenshot |
| Session-model picker | `model`, `english-first`: model identifier is isolated in an LTR `Text` | Source audit, macOS 27.2.1 | **pass (static)**; `sim` shown |
| Session-model picker | Eligible adapter choices, keyboard selection and accessibility | T101 not merged; needs launched app | **unverified** |

No rendering aids were added to stored text. All new user-facing error text states what happened, what was preserved and what to do next.

## 5. Files added or changed

- `apps/KnoblerKit/Sources/KnoblerKit/Controller/ManagerController.swift` — root project creation/reopen, per-entity command revisions and waiters, answer-race fix, digest approval and model selection.
- `apps/KnoblerKit/Sources/KnoblerKit/Hebrew/HebrewCatalog.swift` — native folder-panel and non-Git Hebrew copy, session-model label.
- `apps/KnoblerKit/Sources/KnoblerKit/KCP/KCPClient.swift` — `project.create`, plan-aware send/propose/reject and mandatory digest on `plan.approve`.
- `apps/KnoblerKit/Sources/KnoblerKit/State/SessionState.swift` — persisted per-entity revisions and migration, plan digest, T99 project/answer projection and ordered owner messages.
- `apps/mac/Features/Chat/ChatFeatureModule.swift` — native plan revision and model picker.
- `apps/mac/Features/Shell/MainShellView.swift` — folder-panel wiring, Hebrew picker errors and root-based listed-project reopen.
- `apps/mac/Features/Shell/ProjectFolderPanel.swift` — **added** native keyboard-accessible `NSOpenPanel` wrapper.
- `evidence/T102/Acceptance/Package.swift` — **added** standalone harness package for runs outside the sandbox.
- `evidence/T102/Acceptance/Sources/T102Acceptance/AcceptanceMain.swift` — **added** scripted, real-daemon and legacy keyboard acceptance harness.
- `evidence/T102/CHECKPOINT.md` — resumable implementation/verification state.
- `evidence/T102/REPORT.md` — this report.

`python3 scripts/plan.py scope T102` printed `0 files changed, 0 out of scope` on the uncommitted working tree. The actual working-tree files are listed above; the supervisor should rerun scope on its committed diff as usual.

## 6. Requests

- **Lead/outside sandbox:** run the exact SwiftPM/Xcode commands and the keyboard/UI/Hebrew checklist above. Actual app launch, system panel, clipboard, VoiceOver, Dynamic Type and contrast remain unverified here.
- **Operation not permitted events:** SwiftPM/XCBuildData atomic manifest writes were denied under both `evidence/T102/.build-kit` and the approved task temp scratch path; the native build system also could not create `output-file-map.json`. No attempt was made to write outside task paths or to bypass the OS sandbox.
- **T101 follow-up:** T101 is not merged in this worktree. Populate `ManagerController.availableSessionModels` from its eligible-adapter KCP setting when that interface lands; the UI and `conversation.create(model:)` path are ready, but non-`sim` eligibility is unverified.
- No contract change or production edit outside T102 paths is requested.
- `MEMORY: T99's project registry rejected a raw filesystem path as project_id despite the schema's minLength-only rule; use a stable ASCII-safe ID and keep the canonical root in payload.`

## 7. Open risks and next action

- The literal owner-in-app acceptance is not claimed until the lead performs the outside-sandbox launch and keyboard run. The complete real-daemon/controller flow itself passes.
- The legacy T25 mock is project-wide-revision based. `usesLegacyProjectWideRevision` is deliberately confined to that old fixture; real `project.created` histories always use per-entity revisions. Remove the compatibility path only when the mock fixture is migrated by its owner.
- Only `sim` is shown until T101 supplies eligible adapters. No ineligible provider was offered and no paid/network provider was used.
- Next action: independent reviewer should rerun the supplied harnesses, then the lead should run the exact SwiftPM/Xcode/UI steps before merge.

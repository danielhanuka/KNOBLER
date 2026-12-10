# Review T85 — Antigravity / Gemini 4 Neon (implementer: claude:sonnet, attempt 3)

## 1. Rebuilt from the task branch at `bd044dc91f7b1761b5553b35c296c0ff8ebe2eac`

Environment: macOS 27.2.1 (`26B131`), arm64 (`arm64-apple-macosx27.2.0`), Apple Swift 6.4.2 (`swiftlang-6.4.2.1.9 clang-2100.4.1.1`), Xcode 27.2 (`27B52`).

Attempted SwiftPM build inside the supervisor Seatbelt sandbox:

```bash
swift build --package-path apps/mac
```

Result (blocked by nested Seatbelt, matching `evidence/T85/CHECKS.txt` which records `ci: SKIP apps/mac (SwiftPM atomic writes blocked inside nested Seatbelt sandbox)` and `CHECKS: PASS`):

```text
error: You don’t have permission to save the file “repositories” in the folder “.build”.
error: 'mac': Invalid manifest (compiled with: ["/Applications/Xcode-27.2.0.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/swiftc", "-vfsoverlay", "/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T85/TemporaryDirectory.F9LZzz/vfs.yaml", "-L", "/Applications/Xcode-27.2.0.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/pm/ManifestAPI", "-lPackageDescription", "-Xlinker", "-rpath", "-Xlinker", "/Applications/Xcode-27.2.0.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/pm/ManifestAPI", "-target", "arm64-apple-macosx14.0", "-plugin-path", "/Applications/Xcode-27.2.0.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing", "-sdk", "/Applications/Xcode-27.2.0.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX27.2.sdk", "-F", "/Applications/Xcode-27.2.0.app/Contents/Developer/Platforms/MacOSX.platform/Developer/Library/Frameworks", "-I", "/Applications/Xcode-27.2.0.app/Contents/Developer/Platforms/MacOSX.platform/Developer/usr/lib", "-L", "/Applications/Xcode-27.2.0.app/Contents/Developer/Platforms/MacOSX.platform/Developer/usr/lib", "-swift-version", "5", "-I", "/Applications/Xcode-27.2.0.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/pm/ManifestAPI", "-sdk", "/Applications/Xcode-27.2.0.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX27.2.sdk", "-package-description-version", "5.9.0", "/Users/owner/Developer/KNOBLER-wt/T85/apps/mac/Package.swift", "-o", "/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T85/TemporaryDirectory.SpJZ2B/mac-manifest"])
sandbox-exec: sandbox_apply: Operation not permitted
```

Rebuilt offline Surface Kit bundle and ran T84's Academy Surface Kit tests:

```bash
node web/surface/build.mjs --emit
node web/surface/academy/test/academy.mjs
```

Output:

```text
Built offline bundle in /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T85/knobler-surface (web/surface/dist is not writable)
academy: 22 fixtures x 3 depths ok
```

Rebuilt `KnoblerKit`, `KnoblerMac` (`-enable-testing`), and typechecked the `Knobler` app target directly with `swiftc`:

```bash
OUT="${TMPDIR%/}/t85-review3-build"
rm -rf "$OUT" && mkdir -p "$OUT/cache"
SDK="$(xcrun --sdk macosx --show-sdk-path)"
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -parse-as-library -emit-module -emit-library -static -module-name KnoblerKit \
  -o "$OUT/libKnoblerKit.a" -emit-module-path "$OUT/KnoblerKit.swiftmodule" \
  $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift' | sort)
echo "KnoblerKit exit=$?"
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -enable-testing -parse-as-library -emit-module -emit-library -static -module-name KnoblerMac \
  -I "$OUT" -L "$OUT" -lKnoblerKit \
  -o "$OUT/libKnoblerMac.a" -emit-module-path "$OUT/KnoblerMac.swiftmodule" \
  $(find apps/mac/Features -name '*.swift' | sort)
echo "KnoblerMac exit=$?"
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -parse-as-library -module-name Knobler -typecheck -I "$OUT" \
  $(find apps/mac/App -name '*.swift' | sort)
echo "KnoblerApp typecheck exit=$?"
```

Output:

```text
KnoblerKit exit=0
KnoblerMac exit=0
KnoblerApp typecheck exit=0
```

## 2. Each `Accept:` clause rerun by me

Compiled and ran a standalone driver (`run_acc.swift`) invoking `AcademyAcceptance.run()` and `await AcademyAcceptance.runSurface()` against the rebuilt `libKnoblerMac.a` and `libKnoblerKit.a` (exit 0):

```bash
swiftc -swift-version 5 -module-cache-path "$OUT/cache" -target arm64-apple-macosx14.0 -sdk "$SDK" \
  -parse-as-library -I "$OUT" -L "$OUT" -lKnoblerMac -lKnoblerKit \
  -o "$OUT/run_acc" "$OUT/run_acc.swift"
"$OUT/run_acc"
```

Verbatim output:

```text
T85 academy acceptance (ACA-01, ACA-03)
CLAUSE PASS: every command, error, decision and diff offers three depths citing the actual event
evt-cmd: concepts=["git"]
evt-err: concepts=["build"]
evt-dec: concepts=["security"]
evt-diff: concepts=["git", "review"]
CLAUSE PASS: Hebrew sandbox exercise completes and is removed afterwards
wrong=false right=true status=נכון. ההתקדמות נשמרה. sandboxLeftovers=0
CLAUSE PASS: progress persists across a new store instance
completed=["git-readme"] git=AcademyConceptState(score: 2, boxIndex: 1, nextReview: 1172800) explained=4
CLAUSE PASS: mastered concepts stop being explained by default; owner can still ask
auto=nil forced=lesson git=AcademyConceptState(score: 7, boxIndex: 0, nextReview: 1086400)
CLAUSE PASS: learning mode off hides all teaching, keeps data, and persists the switch
off: lesson=nil explain=nil offer=false review=[] exercise=learningOff; data kept; switch persisted
CLAUSE PASS: spaced review offers weak concepts only when due
due after 1 day: ["git"]
CLAUSE PASS: Hebrew chrome has no bidi controls and the module installs into the registry
availability Optional(KnoblerMac.FeatureAvailability.planned(taskID: "T84")) -> Optional(KnoblerMac.FeatureAvailability.active); view constructed
CLAUSE PASS: sandbox refuses repositories, bad ids and bad file names; errors are reported truthfully
repo/sub/bad id/bad names refused; messages distinct and not learningOff
CLAUSE PASS: corrupt progress is backed up, never silently overwritten; duplicate events collapse
backup=corrupt.corrupt-7-D0453F20-E657-490A-8A1B-4B6BFF32A7E3.json kept bytes; events=1
CLAUSE PASS: native fallback text carries no bidi controls even for hostile events
stripped; direction by first strong
RESULT pass
T85 academy surface acceptance (ACA-01, WebKit)
WebKit: 3 tabs, depth switch ok, DOM free of bidi controls, event cited (/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T85/knobler-surface/index.html)
RESULT pass
```

Clause-by-clause evaluation:

- **Task Accept — "sandbox exercise completed in Hebrew; progress persists":** **pass.** Hebrew exercise completion, cleanup (`sandboxLeftovers=0`), progress persistence across store instances, corrupt-progress backup (including read-only failure protection), `exercise.id`/`expectFile` validation, truthful Hebrew error mapping, and pre-creation repository rejection (Attempt 2 Defect 1 fixed) all pass.
- **ACA-01 — "Any event offers beginner, practical and advanced explanations citing the actual event":** **pass.** Real WebKit rendering via `AcademySurfaceView` / `AcademySurfaceCoordinator` mounts `window.knoblerSurface.academy(...)` in a non-persistent `file://`-only `WKWebView`, switches across all 3 Hebrew depths via `[role=tab]` clicks, keeps DOM and copied text free of raw bidi controls (`U+202E`, `U+2068`), and safely renders literal HTML/script strings without execution; native fallback strips all bidi controls via `AcademyBidi.strip`.
- **ACA-03 — "Toggle hides all teaching UI; mastered concepts stop being explained by default":** **pass at model level** (visual SwiftUI rendering and interactive macOS checks unverified inside headless sandbox). Learning mode toggle hides teaching UI, clears lessons, blocks exercises with `.learningOff`, preserves data, and persists; mastered concepts suppress automatic explanations/offers while explicit `force: true` still works.

Hebrew UX check summary (`.agents/skills/hebrew-check/SKILL.md`):
- Source files under `apps/mac/Features/Academy/*.swift` contain zero bidi control characters and zero Arabic commas (`U+060C`).
- Surface Kit DOM and simulated `ClipboardEvent("copy")` text are free of raw bidi controls (`U+202E`, `U+2068`) even for hostile events.
- Native fallback strips all bidi controls via `AcademyBidi.strip`, applies `.rightToLeft` view chrome and Hebrew locale, and maps sandbox/persistence failures to Hebrew messages describing what happened, what was preserved, and what to do next.
- Interactive macOS checks (VoiceOver order, largest Dynamic Type, dark-mode contrast, Hebrew keyboard layout navigation, live system clipboard): `unverified (needs interactive macOS session)`.

## 3. Scope

```bash
python3 scripts/plan.py scope T85
```

Output:

```text
10 files changed, 0 out of scope
```

Changed files (`git diff --name-status main...HEAD`):
- `apps/mac/Features/Academy/AcademyAcceptance.swift`
- `apps/mac/Features/Academy/AcademyCopy.swift`
- `apps/mac/Features/Academy/AcademyEngine.swift`
- `apps/mac/Features/Academy/AcademyFeatureModule.swift`
- `apps/mac/Features/Academy/AcademyStore.swift`
- `evidence/T85/CHECKPOINT.md`
- `evidence/T85/CHECKS.txt`
- `evidence/T85/REPORT.md`
- `evidence/T85/REVIEW.md`
- `evidence/T85/acceptance-output.txt`

## 4. Adversarial probe

Compiled and ran `adv_probe3.swift` against `KnoblerMac` (`@testable import KnoblerMac`) testing:
1. Repository mutation resistance (`ADV1A_REPO_NESTED` non-existent `repo/untracked-sub/nested`, `ADV1B_SYMLINK_REPO` symlink to repo + non-existent child, `ADV1C_DANGLING_SYMLINK` dangling symlink into repo, `ADV1D_SYMLINK_DOTDOT` synthetic unstandardized `symlink-to-repo-sub/../escape-into-repo`).
2. Valid non-existent root outside any repo (`ADV2_VALID_NEW_ROOT`) succeeding and leaving zero leftovers.
3. Read-only sandbox root (`ADV3_RO_SANDBOX`) returning `.io` with truthful Hebrew error (not `.learningOff`).
4. Corrupt progress in read-only directory (`ADV4_CORRUPT_RO`) preserving original unreadable file intact.
5. Source scan (`ADV5_SOURCE`, `ADV5_SUMMARY`) confirming zero bidi controls or Arabic commas across all 5 Academy Swift files.
6. Real WebKit `AcademySurfaceCoordinator` (`ADV6_WEBKIT_MOUNT1`, `ADV6_WEBKIT_MOUNT2`) checking XSS suppression, DOM and copy text free of `U+202E`/`U+2068`, interactive tab switching, and clean disposal/remount on `update(lesson:depth:)`.

Verbatim output:

```text
ADV1A_REPO_NESTED: ERR(insideRepository) mutated=false
ADV1B_SYMLINK_REPO: ERR(insideRepository) mutated=false
ADV1C_DANGLING_SYMLINK: ERR(io("Error Domain=NSCocoaErrorDomain Code=4 \"The file “academy-git-readme-EC4BB20F-E704-482B-9212-36E647946899” doesn’t exist.\" UserInfo={NSFilePath=/private/tmp/t85-adv3-FE4F7D2C-0ADF-47EE-AEF0-A7AA3720D074/dangling-to-repo/academy-git-readme-EC4BB20F-E704-482B-9212-36E647946899, NSURL=file:///private/tmp/t85-adv3-FE4F7D2C-0ADF-47EE-AEF0-A7AA3720D074/dangling-to-repo/academy-git-readme-EC4BB20F-E704-482B-9212-36E647946899, NSUnderlyingError=0x795ac3d440 {Error Domain=NSPOSIXErrorDomain Code=2 \"No such file or directory\"}}")) mutated=false
ADV1D_SYMLINK_DOTDOT: ERR(insideRepository) mutated=true repoContents=[".git", "escape-into-repo", "existing-sub"]
ADV2_VALID_NEW_ROOT: OK(true) leftovers=[]
ADV3_RO_SANDBOX: err=io("Error Domain=NSCocoaErrorDomain Code=513 \"You don’t have permission to save the file “academy-git-readme-DADE2D8F-39AF-4E60-AE2E-3E9380B93D42” in the folder “ro-root”.\" UserInfo={NSFilePath=/tmp/t85-adv3-FE4F7D2C-0ADF-47EE-AEF0-A7AA3720D074/ro-root/academy-git-readme-DADE2D8F-39AF-4E60-AE2E-3E9380B93D42, NSURL=file:///tmp/t85-adv3-FE4F7D2C-0ADF-47EE-AEF0-A7AA3720D074/ro-root/academy-git-readme-DADE2D8F-39AF-4E60-AE2E-3E9380B93D42, NSUnderlyingError=0x795ac3dad0 {Error Domain=NSPOSIXErrorDomain Code=13 \"Permission denied\"}}") msgIsLearningOff=false msg=התרגיל לא רץ בגלל שגיאת דיסק. לא נשאר כלום בתיקייה הזמנית והתקדמותך נשמרה. אפשר לנסות שוב.
ADV4_CORRUPT_RO: noticeMatchesNoBackup=true originalIntact=true
ADV5_SOURCE(AcademyAcceptance.swift): bidi=false arabicComma=0
ADV5_SOURCE(AcademyCopy.swift): bidi=false arabicComma=0
ADV5_SOURCE(AcademyEngine.swift): bidi=false arabicComma=0
ADV5_SOURCE(AcademyFeatureModule.swift): bidi=false arabicComma=0
ADV5_SOURCE(AcademyStore.swift): bidi=false arabicComma=0
ADV5_SUMMARY: anyIssue=false
ADV6_WEBKIT_MOUNT1: {"xss":0,"depth":"advanced","tabs":3,"hasScriptLiteral":true,"hasRLO":false,"hasFSI":false,"copiedHasRLO":false,"copiedHasFSI":false}
ADV6_WEBKIT_MOUNT2: {"sections":1,"depth":"practical","hasEv2":true}
```

## 5. Defects

No blocking defects. Attempt 2's blocking Defect 1 (`AcademySandbox.run` mutating real Git repositories before rejecting `.insideRepository`) is fixed and verified.

Non-blocking observations:

1. **`[Minor]` Lexical `standardizedFileURL` before symlink resolution in `AcademySandbox.run`**
   - Where: `apps/mac/Features/Academy/AcademyEngine.swift:273-279`.
   - What is wrong: `root.standardizedFileURL` folds `..` lexically before `FileManager.createDirectory(at: root)` traverses symlinks, so a synthetic unstandardized URL containing `symlink-to-repo-subdir/../new-dir` (`ADV1D_SYMLINK_DOTDOT`) creates `new-dir` before the post-create guard throws `.insideRepository`. Non-blocking because `root` is a trusted caller-provided directory (`FileManager.default.temporaryDirectory`), not user input, and direct nested paths and repo symlinks are refused without mutation.
   - How to reproduce: Pass `URL(fileURLWithPath: linkToRepoSubdir.path + "/../escape-into-repo")` to `AcademySandbox.run`.

2. **`[Minor]` Native fallback forces `.leftToRight` on all cited events regardless of kind**
   - Where: `apps/mac/Features/Academy/AcademyFeatureModule.swift:153-154`.
   - What is wrong: In the no-bundle fallback branch of `lessonView`, `Text(AcademyBidi.strip(lesson.eventText))` unconditionally applies `.font(.body.monospaced())` and `.environment(\.layoutDirection, .leftToRight)` even for Hebrew `.decision` or `.error` events.
   - How to reproduce: Render a Hebrew `.decision` lesson with `surfaceURL == nil`.

3. **`[Minor]` `AcademySurfaceView` does not sync tab-clicked depth back to `AcademyStore` and keys remounts only by `event_id|depth`**
   - Where: `apps/mac/Features/Academy/AcademyFeatureModule.swift:148, 275-288`.
   - What is wrong: Switching depth inside the Surface Kit WebView tabs does not call `store.setDepth(_:)`, so selecting another event or reopening resets depth to `store.progress.depth` (`.beginner`). Also `mountedKey` omits event text, so updating an event under the same `id` will not refresh the mounted lesson.
   - How to reproduce: Click a depth tab in WebKit and switch to another event.

4. **`[Minor]` `AcademySurfaceProbe` omits `didFailProvisionalNavigation`**
   - Where: `apps/mac/Features/Academy/AcademyAcceptance.swift:283-284`.
   - What is wrong: `AcademySurfaceProbe` implements `webView(_:didFail:withError:)` but not `webView(_:didFailProvisionalNavigation:withError:)`, so a broken `file://` URL would hang `load(_:)` instead of throwing.
   - How to reproduce: Call `AcademySurfaceProbe.load(_:)` with a nonexistent `file://` URL.

## Open at requirement level (do not change the verdict)

- Wiring `AcademyFeatureModule.install(into:)` in `FeatureModuleRegistry.defaultRegistry()`, adding `ExplainThisButton` on rows of other modules (`Terminal`, `Activity`, `Chat`, `History`, `Notify`), adding `apps/mac/Tests/KnoblerMacTests/AcademyAcceptanceTests.swift`, and wiring daemon `academy.*` KCP RPCs are outside T85's write paths (`apps/mac/Features/Academy/**`).
- Outside-sandbox verification for the lead: `swift test --package-path apps/mac` and `xcodegen generate --spec apps/mac/project.yml && xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -derivedDataPath "$TMPDIR/dd" build`, plus interactive macOS Hebrew UX checks.

VERDICT: PASS

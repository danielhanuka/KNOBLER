# Review T98 — Antigravity CLI / Gemini 4 Neon (High) (implementer: claude:sonnet)

1. Rebuilt from the task branch at 45057ee: commands and result
- Supervisor deterministic checks (`evidence/T98/CHECKS.txt`):
  ```text
  $ sh scripts/ci.sh --fast
  exit 0
  ...
  ci: ok   web test (4s)
  ci: SKIP apps/mac (SwiftPM atomic writes blocked inside nested Seatbelt sandbox)
  110 tasks (85 done), 103 requirements, 17 agents, 0 errors
  ci: ok   plan validate (0s)
  libintl scan: 9 binaries
  ci: ok   libintl scan (REL-06) (1s)
  ci: ok   libintl scan selftest (1s)
  ci: PASS in 149s (--fast)
  CHECKS: PASS
  ```
- Reviewer-rerun validation and release-route selftest:
  ```text
  $ python3 scripts/plan.py validate && python3 packaging/apple_release.py selftest
  110 tasks (85 done), 103 requirements, 17 agents, 0 errors
  Apple signing route selftest: PASS (D-02/D-14 defaults; unsafe notarization and missing team rejected)
  ```
- Reviewer-rerun XcodeGen and xcodebuild attempts on `task-T98` (`45057ee`):
  ```text
  $ xcodegen generate --spec apps/ios/project.yml
  ⚙️  Generating plists...
  ⚙️  Generating project...
  ⚙️  Writing project...
  Error Domain=NSCocoaErrorDomain Code=513 "You don’t have permission to save the file “314BBC73-CBBC-4014-A8EF-B74A606BD0E9-50053-00000083ED1F6585” in the folder “T”." UserInfo={NSFilePath=/var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/314BBC73-CBBC-4014-A8EF-B74A606BD0E9-50053-00000083ED1F6585, NSURL=file:///var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/314BBC73-CBBC-4014-A8EF-B74A606BD0E9-50053-00000083ED1F6585, NSUnderlyingError=0x76a10d35a0 {Error Domain=NSPOSIXErrorDomain Code=1 "Operation not permitted"}}
  exit=1

  $ xcodegen generate --spec apps/mac/project.yml
  ⚙️  Generating plists...
  ⚙️  Generating project...
  ⚙️  Writing project...
  Error Domain=NSCocoaErrorDomain Code=513 "You don’t have permission to save the file “FA06AF95-3E29-46FD-9229-CD5EE7D4E865-62544-0000008468913889” in the folder “T”." UserInfo={NSFilePath=/var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/FA06AF95-3E29-46FD-9229-CD5EE7D4E865-62544-0000008468913889, NSURL=file:///var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/FA06AF95-3E29-46FD-9229-CD5EE7D4E865-62544-0000008468913889, NSUnderlyingError=0x790d25c210 {Error Domain=NSPOSIXErrorDomain Code=1 "Operation not permitted"}}
  exit=1

  $ xcodebuild -project apps/ios/KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'id=<DEVICE_UDID>' -derivedDataPath /tmp/t98-probe-dd -allowProvisioningUpdates DEVELOPMENT_TEAM=<TEAM_ID> build
  Command line invocation:
      /Applications/Xcode-27.2.0.app/Contents/Developer/usr/bin/xcodebuild -project apps/ios/KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination id=<DEVICE_UDID> -derivedDataPath /tmp/t98-probe-dd -allowProvisioningUpdates DEVELOPMENT_TEAM=<TEAM_ID> build

  Build settings from command line:
      DEVELOPMENT_TEAM = <TEAM_ID>

  2026-12-09 20:05:50.982 xcodebuild[55009:3448844] Writing error result bundle to /var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/ResultBundle_2026-09-12_20-05-0050.xcresult
  Failed saving result bundle for error: You don’t have permission to save the file “ResultBundle_2026-09-12_20-05-0050.xcresult” in the folder “T”.
  xcodebuild: error: 'apps/ios/KnoblerIOS.xcodeproj' does not exist.
  exit=66
  ```
  Result: Both `xcodegen` and `xcodebuild` are blocked inside the supervisor Seatbelt sandbox (`Operation not permitted` on Darwin user temp dir `/var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/`).

2. Each `Accept:` clause rerun by me: command, verbatim output, pass | fail
- Clause: `device evidence with versions and expiry date, or BLOCKED with the exact step the owner must take.`
  - Toolchain versions:
    ```text
    $ sw_vers && xcodebuild -version && swift --version && xcodegen --version
    ProductName:		macOS
    ProductVersion:		27.2.1
    BuildVersion:		26B131
    Xcode 27.2
    Build version 27B52
    swift-driver version: 1.168.6 Apple Swift version 6.4.2 (swiftlang-6.4.2.1.9 clang-2100.4.1.1)
    Target: arm64-apple-macosx27.2.0
    Version: 2.46.0

    $ xcodebuild -checkFirstLaunchStatus
    rc=0
    ```
  - Physical iPhone connection and properties:
    ```text
    $ xcrun devicectl list devices
    Name            Hostname   Identifier                                    State       Model                        Reality  
    -------------   --------   -------------------------------------------   ---------   --------------------------   ---------
    iPhone                     <DEVICE_UDID> (UDID)              connected   iPhone 16 Pro (iPhone17,1)   physical 
    iPhone 17                  3B6540CA-0BFC-4506-B541-02B42443D310 (UDID)   shutdown    iPhone 17 (iPhone18,3)       simulated
    iPhone 18 Pro              71B145B5-F1EA-417A-B13A-359E3BE2F8BE (UDID)   shutdown    iPhone 18 Pro (iPhone19,2)   simulated
    ```
    Relevant non-sensitive fields from `xcrun devicectl list devices --json-output -`:
    - `identifier`: `339DCD8E-1DF8-5EB3-9A14-365B1E58A0AF`
    - `hardwareProperties`: `marketingName: "iPhone 16 Pro"`, `productType: "iPhone17,1"`, `platform: "iOS"`, `reality: "physical"`, `udid: "<DEVICE_UDID>"`
    - `deviceProperties`: `osVersionNumber: "27.2.1"`, `osBuildUpdate: "24B156"`, `developerModeStatus: "enabled"`, `bootState: "booted"`
    - `connectionProperties`: `pairingState: "paired"`, `transportType: "wired"`, `tunnelState: "connected"`
  - Signing identity and certificate expiry:
    ```text
    $ security find-identity -v -p codesigning
      1) <CERT_SHA1> "Apple Development: <redacted>"
         1 valid identities found

    $ security find-certificate -c "Apple Development" -p | openssl x509 -noout -subject -issuer -dates -fingerprint -sha1
    subject=UID=<redacted>, CN=Apple Development: <redacted>, OU=<TEAM_ID>, O=<redacted>, C=US
    issuer=CN=Apple Worldwide Developer Relations Certification Authority, OU=G3, O=Apple Inc., C=US
    notBefore=Dec  9 17:37:58 2026 GMT
    notAfter=Dec  9 17:37:57 2027 GMT
    sha1 Fingerprint=38:7B:B2:81:AA:21:99:2C:6F:80:27:B2:57:7C:FF:A2:BD:7E:D0:1C
    ```
    Note: `notAfter=Dec 9 17:37:57 2027 GMT` is the signing certificate expiry only, not the Personal Team provisioning profile expiry.
  - Provisioning profiles on host:
    ```text
    $ ls -la ~/Library/MobileDevice/Provisioning\ Profiles ~/Library/Developer/Xcode/UserData/Provisioning\ Profiles 2>&1 || true
    ls: /Users/owner/Library/Developer/Xcode/UserData/Provisioning Profiles: No such file or directory
    ls: /Users/owner/Library/MobileDevice/Provisioning Profiles: No such file or directory
    ```
  - Result: **BLOCKED** inside the sandbox — read-only device, toolchain, and certificate facts match `REPORT.md`, but signed Mac build+launch, signed physical iPhone build+install+launch, and provisioning profile `ExpirationDate` cannot be produced or verified inside the supervisor Seatbelt sandbox (`Operation not permitted` on `/var/folders/.../T/`).

3. Scope: `python3 scripts/plan.py scope T98` output
```text
$ python3 scripts/plan.py scope T98
3 files changed, 0 out of scope
```
(Re-verified after writing `REVIEW.md`: `python3 scripts/plan.py scope T98` reports `3 files changed, 0 out of scope` for committed files; `git status -s` shows only `M evidence/T98/CHECKPOINT.md` and `?? evidence/T98/REVIEW.md`.)

4. Adversarial probe: what I tried to break and what happened
- Probe 1 (redirecting `xcodegen` output to `/tmp` to test whether the block was merely T98's `paths: -` repo write restriction):
  ```text
  $ xcodegen generate --spec apps/ios/project.yml --project /tmp/t98-probe-ios
  ⚙️  Generating plists...
  ⚙️  Generating project...
  ⚙️  Writing project...
  Error Domain=NSCocoaErrorDomain Code=513 "You don’t have permission to save the file “8FDD8380-494B-4F05-BC3A-BB636DBD2E1E-50051-00000083ED140A47” in the folder “T”." UserInfo={NSFilePath=/var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/8FDD8380-494B-4F05-BC3A-BB636DBD2E1E-50051-00000083ED140A47, NSURL=file:///var/folders/1f/_tl9lkq51j18n23q41ym438c0000gn/T/8FDD8380-494B-4F05-BC3A-BB636DBD2E1E-50051-00000083ED140A47, NSUnderlyingError=0x78bd0d3540 {Error Domain=NSPOSIXErrorDomain Code=1 "Operation not permitted"}}
  exit=1
  ```
  Even when targeting `/tmp`, `xcodegen` still fails inside the Seatbelt sandbox during Foundation atomic temp-dir writes under `/var/folders/.../T/`, confirming the block is a hard sandbox boundary rather than a repo-path restriction.
- Probe 2 (checking whether `app.knobler.ios` was already installed on the physical iPhone from an earlier out-of-band run):
  ```text
  $ xcrun devicectl device info apps --device <DEVICE_UDID> --bundle-id app.knobler.ios
  Apps installed:
  exit=0
  ```
  Confirmed no `app.knobler.ios` build is installed on the phone yet.
- Probe 3 (checking physical phone lock/readiness state):
  ```text
  $ xcrun devicectl device info lockState --device <DEVICE_UDID>
  Current device lock state:
  • deviceIdentifier: 339DCD8E-1DF8-5EB3-9A14-365B1E58A0AF
  • passcodeRequired: false
  • unlockedSinceBoot: true
  exit=0
  ```
  Confirmed the phone is connected, unlocked, and reachable — the blocker is strictly the Seatbelt sandbox, not device pairing or lock state.

5. Defects: file, line, what is wrong, how to reproduce
- `evidence/T98/REPORT.md` line 25: The Mac command is not runnable as written and is incomplete for T98:
  - Uses placeholders (`<generated>.xcodeproj`, `<mac scheme>`, `<built .app>`) instead of the real spec values (`apps/mac/Knobler.xcodeproj`, `Knobler`, `/tmp/t98-mac-dd/Build/Products/Debug/Knobler.app` from `apps/mac/project.yml`).
  - Omits `-skipPackagePluginValidation`, which D-15 requires for `SwiftTermBuildInfoPlugin` (`apps/mac/project.yml` line 10, `scripts/ci.sh` line 182, `packaging/apple_release.py` line 253).
  - Omits signing flags (`CODE_SIGNING_ALLOWED=YES CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates`), `-destination 'platform=macOS'`, `codesign` verification, and a launch check, even though T98 requires a **signed** throwaway build on the Mac.
  - Reproduce: run the line verbatim in an unsandboxed shell — `xcodebuild` fails on `<generated>.xcodeproj` / `<mac scheme>` and plugin trust validation.
- `evidence/T98/REPORT.md` line 21: The iOS command omits `CODE_SIGN_STYLE=Automatic` and `-skipPackagePluginValidation`; `apps/ios/project.yml` does not set `CODE_SIGN_STYLE` (compare `packaging/apple_release.py` lines 283–284).
- `evidence/T98/REPORT.md` line 18: Says "from a clean checkout of the tagged revision", conflating T98's Phase-0 device preflight with requirement `REL-01`'s tagged clean install (covered later by T22/T91).
- `evidence/T98/REPORT.md` lines 5, 9–15: Summarizes/paraphrases command outputs instead of including verbatim command outputs for `sw_vers`, `xcodebuild -version`, `security find-identity`, certificate dates/subject, and `xcodegen`/`xcodebuild` errors (`.agents/skills/task-evidence/SKILL.md` section 3).

Why `VERDICT: BLOCKED` rather than `FAIL`: returning `FAIL` would re-dispatch T98 to another sandboxed agent that hits the identical Seatbelt `Operation not permitted` block on `/var/folders/.../T/`; returning `BLOCKED` routes T98 to `needs_owner` with the corrected unsandboxed commands in section 6.

6. Exact lead/owner commands outside the sandbox
Run from the repository root in an unsandboxed terminal on the Mac with the physical iPhone connected and unlocked:

1) Physical iPhone signed build, signature check, provisioning profile expiry extraction, install, and launch:
```bash
xcodegen generate --spec apps/ios/project.yml
xcodebuild -project apps/ios/KnoblerIOS.xcodeproj -scheme KnoblerIOS \
  -destination 'id=<DEVICE_UDID>' \
  -derivedDataPath /tmp/t98-ios-dd \
  CODE_SIGNING_ALLOWED=YES CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> \
  -allowProvisioningUpdates -skipPackagePluginValidation build
codesign --verify --deep --strict --verbose=2 /tmp/t98-ios-dd/Build/Products/Debug-iphoneos/KnoblerIOS.app
codesign -dvvv /tmp/t98-ios-dd/Build/Products/Debug-iphoneos/KnoblerIOS.app
security cms -D -i /tmp/t98-ios-dd/Build/Products/Debug-iphoneos/KnoblerIOS.app/embedded.mobileprovision | plutil -extract ExpirationDate raw -
xcrun devicectl device install app --device <DEVICE_UDID> /tmp/t98-ios-dd/Build/Products/Debug-iphoneos/KnoblerIOS.app
xcrun devicectl device process launch --device <DEVICE_UDID> app.knobler.ios
```
Notes:
- First launch under a Personal Team may require trusting the developer on the iPhone (`Settings > General > VPN & Device Management`).
- Do not paste the full decoded `.mobileprovision` plist into evidence — record only `ExpirationDate`.
- If `app.knobler.ios` conflicts globally on Personal Team, pass a unique throwaway `PRODUCT_BUNDLE_IDENTIFIER` and record it.

2) Mac signed build, signature check, and launch:
```bash
xcodegen generate --spec apps/mac/project.yml
xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler \
  -destination 'platform=macOS' \
  -derivedDataPath /tmp/t98-mac-dd \
  CODE_SIGNING_ALLOWED=YES CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> \
  -allowProvisioningUpdates -skipPackagePluginValidation build
codesign --verify --deep --strict --verbose=2 /tmp/t98-mac-dd/Build/Products/Debug/Knobler.app
codesign -dvvv /tmp/t98-mac-dd/Build/Products/Debug/Knobler.app
open /tmp/t98-mac-dd/Build/Products/Debug/Knobler.app
sleep 3 && lsappinfo info -only bundleid,pid Knobler
```
Notes: Quit the throwaway `Knobler` app afterward, append the observed `codesign`, `ExpirationDate`, and launch outputs to `evidence/T98/`, and sign off T98.

7. Open at requirement level
- `REL-01`: Clean install from a tagged revision on both Mac and iPhone, and long-term maintainable signing route beyond the 7-day Personal Team window (pending D-02 paid Apple Developer Program decision / T22 / T91).

VERDICT: BLOCKED

Owner sign-off 2026-12-10 00:03: lead device run: evidence/T98/LEAD_DEVICE.md (iOS 27.2.1, profile expiry 2027-12-09T18:23:03Z, installed and launched on the iPhone; Mac dev-signed launch)
VERDICT: PASS

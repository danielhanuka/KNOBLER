# T03 — toolchain preflight (run by the lead outside the agent sandbox, 2026-12-06)

An agent session cannot do this task: inside the supervisor's Seatbelt profile `xcodebuild` stops with
`Could not resolve package dependencies: error: permissionDenied` (it writes to the user temp and cache
directories regardless of `TMPDIR`). `swift build` and `swift test` do work in the sandbox. The lead ran every
command below in the main checkout at commit b3fbf47 or later.

## Versions

| Item | Value | Command |
|---|---|---|
| macOS | 27.2.1 (26B131) | `sw_vers` |
| Hardware | Apple M3 Pro, 11 cores, 18 GB RAM | `sysctl -n machdep.cpu.brand_string hw.ncpu hw.memsize` |
| Storage | 460 GB volume, 328 GB free | `df -g /` |
| Xcode | 27.2 (27B52), first launch done, license accepted | `xcodebuild -version`, `-checkFirstLaunchStatus` rc 0, `-license check` rc 0 |
| Swift | 6.4.2 | `swift --version` |
| SDKs | macosx 27.2, iphoneos 27.2, iphonesimulator 27.2 | `xcrun --sdk <name> --show-sdk-version` |
| iOS simulator runtime | iOS 27.2 (24B8117) | `xcrun simctl list runtimes` |
| XcodeGen | 2.46.0, release archive sha256 `4d9e34b6…0196806` equals docs/THIRD_PARTY_NOTICES.md | `shasum -a 256 xcodegen.zip`, `xcodegen --version` |

## Builds and launches

- `swift build` and `swift test --package-path apps/KnoblerKit`: pass, 9 tests in 3 suites.
- `swift build` and `swift test --package-path apps/mac`: pass, 6 tests in 3 suites.
- `xcodegen generate --spec apps/mac/project.yml` then
  `xcodebuild -project apps/mac/Knobler.xcodeproj -scheme Knobler -destination platform=macOS -derivedDataPath apps/mac/.build/xcode CODE_SIGNING_ALLOWED=NO build`: rc 0.
- The same for `apps/ios` with scheme `KnoblerIOS` and `-destination "generic/platform=iOS Simulator"`: rc 0.
- Mac launch: `Knobler.app/Contents/MacOS/Knobler` was still running after 6 s and registered as the front
  application "Knobler" (`lsappinfo`); signature ad hoc (`codesign -dv`). Stopped afterwards.
- Simulator launch: `xcrun simctl boot` (iPhone 17, iOS 27.2, 28 s), `simctl install`, `simctl launch app.knobler.ios`
  printed `app.knobler.ios: 40202` and `launchctl list` in the simulator showed `UIKitApplication:app.knobler.ios`.
  Terminated and shut down afterwards.

## Found and fixed on the way

- `scripts/ci.sh` built the apps with `xcodebuild -target … SYMROOT=…`, which does not build the local KnoblerKit
  package (`Unable to resolve module dependency: 'KnoblerKit'`). It now builds by scheme (commit "lead: CI builds the apps by scheme").
- XcodeGen needs its `share/xcodegen/SettingPresets` beside the binary's prefix; without it the generated project has
  no `SWIFT_VERSION` or `PRODUCT_NAME`.

## Not covered here (unverified)

- Signing identity, provisioning expiry and the physical iPhone: `security find-identity -v -p codesigning` lists 0
  identities and `xcrun devicectl list devices` lists no device. These are T97 (owner) and T98.
- The full `sh scripts/ci.sh` stops at its first step, the license allowlist: 9 crates use the legacy `MIT/Apache-2.0`
  spelling or `Unicode-3.0` (unicode-ident) and 164 crates have no notice entry. That is T91's scope; the other full-CI
  steps were run one by one and pass.

MEMORY: agent sandboxes can run `swift build`/`swift test` but not `xcodebuild` or app launches; the lead runs those.

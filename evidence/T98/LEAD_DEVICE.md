# T98 — lead device run outside the sandbox, 10 Dec 2026 00:02–00:04

Commands are those of `REVIEW.md` §6 with derived data under the session scratch folder instead of `/tmp`.

## iPhone (physical)

- Device: iPhone 16 Pro (iPhone17,1), UDID `<DEVICE_UDID>`, iOS **27.2.1** (`xcrun devicectl device info details`), paired, Developer Mode enabled.
- Build: `xcodebuild … -scheme KnoblerIOS -destination 'id=<DEVICE_UDID>' CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates -skipPackagePluginValidation build` → app produced.
- `codesign --verify --deep --strict KnoblerIOS.app` → exit 0.
- `codesign -dvv`: `Identifier=app.knobler.ios`, `Authority=Apple Development: <redacted>`, `TeamIdentifier=<TEAM_ID>`, `Signed Time=10 Dec 2026 at 0:02:20`.
- Provisioning `ExpirationDate` (only field recorded): **2027-12-09T18:23:03Z**.
- `xcrun devicectl device install app --device … KnoblerIOS.app` → installed (database sequence 3772).
- `xcrun devicectl device process launch --device … app.knobler.ios` → `Launched application with app.knobler.ios bundle identifier.`; `device info processes` shows `KnoblerIOS.app/KnoblerIOS` as pid 2012.

## Mac (development-signed throwaway)

- Build: `xcodebuild … -scheme Knobler -destination 'platform=macOS,arch=arm64' CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates -skipPackagePluginValidation build`.
- `codesign --verify --deep --strict Knobler.app` → exit 0; `Identifier=app.knobler.mac`, `TeamIdentifier=<TEAM_ID>`, `Signed Time=10 Dec 2026 at 0:03:08`.
- `open -n Knobler.app` → running as pid 16166; quit afterwards.

## Signing route

Apple Development identity from the owner's Apple ID in Xcode (D-02 not yet approved). The phone profile's recorded expiry is 2027-12-09; the installed phase2-rc1 Mac app in `/Applications` remains ad-hoc signed (D-14).

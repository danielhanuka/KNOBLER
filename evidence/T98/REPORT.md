BLOCKED: signed build and launch on Mac and iPhone cannot run inside the agent sandbox (`xcodegen`/`xcodebuild` get `Operation not permitted` writing to the temp dir and result bundle). Owner/lead step: run the commands in section 3 from an unsandboxed terminal on the Mac with the iPhone unlocked and connected, then record the provisioning expiry.

# Report T98
1. Task T98, branch `task-T98`, base revision 34c8d74, Claude Code / claude-sonnet-5-5.
2. Environment: macOS 27.2.1 (26B131), Xcode 27.2 (27B52), XcodeGen 2.46.0.

3. Acceptance: "device evidence with versions and expiry date, or BLOCKED with the exact step"
   Verified (read-only):
   - `xcrun devicectl list devices` -> `iPhone  <DEVICE_UDID>  connected  iPhone 16 Pro (iPhone17,1)  physical`
   - devicectl JSON: osVersionNumber 27.2.1, build 24B156, developerModeStatus enabled, tunnelState connected.
   - `security find-identity -v -p codesigning` -> 1 valid: `Apple Development: <redacted>` (SHA-1 <CERT_SHA1>)
   - Certificate: Team OU=<TEAM_ID>, notBefore 2026-12-09 17:37:58 GMT, notAfter 2027-12-09 17:37:57 GMT (certificate expiry only).
   - No provisioning profiles in ~/Library/MobileDevice/Provisioning Profiles or Xcode UserData: none issued yet, so the profile expiry is unverified. Personal Team (D-02) profiles last 7 days, so expect about 2026-12-16 after first install, to be confirmed.
   Unverified: iPhone launch, Mac launch, profile expiry.
   Attempted: `xcodegen generate` and `xcodebuild ... -destination id=<DEVICE_UDID> -allowProvisioningUpdates` -> `Operation not permitted`, `'KnoblerIOS.xcodeproj' does not exist`.
   Result: BLOCKED (not pass).

   Commands for the lead (outside the sandbox, from a clean checkout of the tagged revision):
   ```
   cd apps/ios && xcodegen generate
   xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'id=<DEVICE_UDID>' -derivedDataPath /tmp/t98dd -allowProvisioningUpdates DEVELOPMENT_TEAM=<TEAM_ID> build
   xcrun devicectl device install app --device <DEVICE_UDID> /tmp/t98dd/Build/Products/Debug-iphoneos/KnoblerIOS.app
   xcrun devicectl device process launch --device <DEVICE_UDID> app.knobler.ios
   security cms -D -i /tmp/t98dd/Build/Products/Debug-iphoneos/KnoblerIOS.app/embedded.mobileprovision | plutil -extract ExpirationDate raw -   # profile expiry
   cd ../mac && xcodegen generate && xcodebuild -project <generated>.xcodeproj -scheme <mac scheme> -derivedDataPath /tmp/t98mac build && open <built .app>
   ```
   The phone may first need: Settings > General > VPN & Device Management > trust the developer.
4. Fixture hashes: none.
5. Files: evidence/T98/CHECKPOINT.md, evidence/T98/REPORT.md.
6. Requests: none outside paths. `Operation not permitted` on xcodegen/xcodebuild, left as is.
7. Open risks: Personal Team profile expires after 7 days (re-sign weekly until D-02 is paid); no APNs (D-04). Next: lead runs section 3 and appends outputs.

# T19 — lead device run outside the sandbox, 10 Dec 2026 14:52–15:03

Steps are those of `REVIEW.md` §6, run in the `task-T19` worktree. Derived data under the session scratch folder.

## Host tests

- `cargo build -p knoblerd -p kn` → ok.
- `cd apps/ios && KNOBLERD_BIN=$PWD/../../target/debug/knoblerd swift test` → `✔ Test run with 14 tests in 3 suites passed after 19.687 seconds.`

## Install on the iPhone

- Device: iPhone 16 Pro (iPhone17,1), UDID `<DEVICE_UDID>`, iOS 27.2.1, paired.
- `xcodegen generate`; `xcodebuild -project KnoblerIOS.xcodeproj -scheme KnoblerIOS -destination 'generic/platform=iOS' CODE_SIGN_STYLE=Automatic DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates -skipPackagePluginValidation build` → `** BUILD SUCCEEDED **`. The `id=<DEVICE_UDID>` destination was refused because `devicectl` showed the phone `unavailable` for a moment.
- `codesign --verify --deep --strict KnoblerIOS.app` → exit 0.
- `xcrun devicectl device install app …` → installed (database sequence 3788); `device process launch … app.knobler.ios` → `Launched application with app.knobler.ios bundle identifier.`

## On the device, against the installed phase2-rc4 daemon

Daemon: LaunchAgent `knoblerd` from `~/.local/opt/knobler-phase2-rc4/bin`, `kn service install --lan <LAN_ADDRESS>:4733` (the Mac's address had moved from .38, so the listener was inactive before the reinstall). Project `knobler-test-project-3fc3c9441fde397`, adapter `ollama` / `qwen2.5-coder:7b`. The phone was driven by the owner for pairing and approve, and by the lead through iPhone Mirroring for STOP and the screenshots.

| Step | Result | Record |
|---|---|---|
| Pair from the Status tab (Secure Enclave key, real LAN, TLS) | pass | event seq 24 `device.pair` entity `iphone-159a4412`; `kn device list` → `state: active` |
| Plan `plan-2` proposed on the Mac (`kn conversation message`), shown on the phone | pass | seq 30 `plan.proposed`; `device/01-plan-approved-on-phone.jpg` (paths, experts, evidence and budget match the Mac's presentation) |
| Approve on the phone | pass | seq 45 `plan.approved` `approved_rev: 1`, digest `2e776fa1…9357b`, directly after the phone's message seq 44; seq 46 `step.started` |
| STOP on the phone | pass | seq 90 `run.stopped`, `scope: project`, `work_preserved: true`, at 13:02:06Z, the second of the tap; `device/02-after-stop-plan-tab.jpg`, `device/04-status-run-stopped.jpg` (`מצב הרצה: נעצר`) |
| `kn device revoke --project P --device iphone-159a4412` | pass | `{"devices_revoked":1,"revoked":0}`; `kn device list` → `state: revoked`; event `device.revoke` |
| Phone after revoke | pass | within about 7 s, with no tap: `מנותק`, "המחשב ביטל את המכשיר. המפתחות במכשיר נמחקו והעבודה במחשב לא השתנתה. כדי להמשיך יש להתאים מחדש." and the pairing section back to "הפקת מפתח למכשיר": `device/05-revoked-notice.jpg` |

## Not covered

- A non-empty diff on the phone (REPORT request 1; T119 adds the diff to `step.completed`).
- IOS-02 with two physical devices; SEC-06 stolen-phone and approval-signature drills (T78).

## Findings for follow-up tasks

1. After the phone locks, the app shows `מנותק` and stays so when it returns to the foreground; the owner must tap "חיבור מחדש". It should reconnect by itself.
2. The pairing button stays disabled with no hint while the project field is empty, and the shown command then reads `--project PROJECT`. The owner was stuck there.
3. `plan.approved` and `run.stopped` sent by the phone carry an op id that starts with `mac-` and the event does not name the device; the journal cannot tell a phone command from a Mac one except by the neighbouring `device.cursor`.
4. A DHCP address change disables the phone listener silently (`kn doctor` shows it only as a warning).
5. The Status tab's large title overlaps the status bar clock while scrolling (`device/04-status-run-stopped.jpg`).

## Earlier lead run (same day, 10:32)

`swift test` 14/14 (19.168 s), device build and install (database sequence 3780); launch was refused because the phone was locked. Superseded by the run above; identifiers redacted.

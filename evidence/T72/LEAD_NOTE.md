# T72 — lead run outside the sandbox, 10 Dec 2026 17:10–17:20

`REVIEW.md` "Needed from the lead", steps 1–3. Plain shell, this worktree.

1. Entry point: `apps/ios/App/KnoblerApp.swift` now opens `OfflinePhoneRootView(runtime: runtime)` (the ledger row's paths were widened to include this file).
2. Store probe (REPORT.md command, `find` in place of `rg`), exit 0:
   ```
   Accepted with original plan revision 4; persisted confirmed revision 9 kept its original timestamp.
   Changed plan revision rejected the stale draft without sending; original text preserved.
   Paired-policy refusal preserved the draft and recorded the authorization reason.
   Interrupted and ambiguous sends resolved to unknown and were never replayed.
   ```
3. `swift build --package-path apps/ios` → `Build complete!`; `swift test --package-path apps/ios` → `✔ Test run with 14 tests in 3 suites passed` (no `KNOBLERD_BIN`, so the real-daemon suite did not exercise the daemon). `xcodegen generate`; `xcodebuild … -destination 'generic/platform=iOS'` with automatic signing → `** BUILD SUCCEEDED **`.
4. On-device steps: **not done.** `devicectl device install app` timed out and the phone then showed `unavailable` (CoreDeviceError 4016). Pending the phone being reachable again.

## Second device session, 18:03–18:06 (through iPhone Mirroring)

- `devicectl device install app` of the signed T72 build → `App installed`, `Launched application with app.knobler.ios bundle identifier`.
- The app opens with the new entry point: a "טיוטה ועדכון אחרון" control above every tab; its sheet shows "אין חיבור למחשב…" and "טרם התקבל מצב מאומת מהמחשב", a draft text field and a disabled "שמירת הטיוטה במכשיר". The status tab keeps the last cached revision 80 and sequence 110 while disconnected.
- **Not done:** re-pairing (the earlier device key was revoked in T19), so the Mac-asleep check and the draft save/relaunch against a paired daemon are still open. Pairing needs the project id and the JSON line typed or pasted on the phone; keystrokes sent through mirroring in the background were dropped or garbled, so this needs the owner to paste, or full-screen control with the clipboard.
- Seen: the launch argument `--project` does not prefill the pairing project field, and each tap on "הפקת מפתח למכשיר" after a relaunch shows a new device key.

## Third device session, 18:10–18:16 — on-device steps done

Full-screen control with the clipboard, approved by the owner, was needed only to paste the pairing line (typed quotes become curly on the phone, and background keystrokes are dropped). Screenshots in `evidence/T72/device/`.

| Step | Result | Record |
|---|---|---|
| Pair the phone with the installed daemon (`kn device pair`, JSON pasted) | pass: `מחובר`, revision 81; journal `device.pair` seq 139 | `01-paired-connected.jpg` |
| Sheet while connected | revision 81, run state `נעצר`, last update `עכשיו` | `02-confirmed-state-now.jpg` |
| Mac unreachable (`kill -STOP` of `knoblerd` at 18:13:12, in place of real sleep) | after 75 s: Hebrew explanation that the Mac may be asleep, off or out of the network; revision 81 and run state unchanged; age `לפני דקה (1)` | `03-mac-unreachable-age-1min.jpg` |
| Save a draft offline | "הטיוטה שמורה במכשיר. היא תיבדק מול גרסת המצב במחשב עם חידוש החיבור." | `04-draft-saved.jpg` |
| Relaunch the app, Mac still unreachable | draft text, revision and run state restored; age grew to `לפני 2 דקות` | `05-after-relaunch-age-2min.jpg` |
| Mac back (`kill -CONT` at 18:16:02) | reconnected by itself within 15 s, age `לפני שנייה`; the draft is **rejected with a reason and kept**: "המחשב אינו מאפשר לשלוח הודעות מהמכשיר הזה…"; nothing with the draft text is in the journal | `06-reconnected-draft-kept.jpg` |

Not done: a real lid-close sleep of the Mac, VoiceOver and Dynamic Type. Open decision for the owner: whether a paired phone may send conversation messages (today the daemon refuses, so every draft ends as "rejected, kept"). The draft store has no unit tests under `apps/ios/Tests`, only the evidence probe.

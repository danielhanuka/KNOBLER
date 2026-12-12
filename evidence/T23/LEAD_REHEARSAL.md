# T23 — lead rehearsal of the owner card on phase2-rc5, 10 Dec 2026 18:33–18:47

Not the owner's run and not a sign-off. The lead drove the installed build (`phase2-rc5` → `a9e2025`, clean-clone `ci: PASS in 465s`) through the Mac app with computer use and the owner's iPhone through iPhone Mirroring, to find what would stop the card. Project `~/Developer/Experiments/knobler-test-project`, adapter `ollama` / `qwen2.5-coder:7b` (the only selectable adapter; `codex` is `unverified` in `kn doctor`).

| Card step | Result |
|---|---|
| 1. Open the app, choose the model, select the project | pass |
| 2. Ask in Hebrew to change the greeting and add a test; plan shown; worktree unchanged before approval | pass: `plan.proposed` seq 214; `main` at `be79a62`, clean |
| 3. Approve from the paired iPhone | pass: confirmation dialog on the phone, then `plan.approved` seq 284 with `device_id` of the phone, plan card on both clients `לאחר אישור` |
| 3. Step runs, diff and test output | **fail, three times**: `step.failed` `unusable_answer` (seq 299, 380, 390), exec log `worker.unusable_answer nothing executed`; nothing landed on `knobler/integration` |
| 4. Second run, STOP from the phone | pass (19:12): goal sent and approved in the Mac app, step waiting on its Ask; red STOP on the phone → `run.stopped` seq 469 with the phone's `device_id`; nothing landed |
| 4. Reopen the Mac app, resume | **fail**: after quit and reopen the window shows only the conversation transcript, shifted up past the title bar; the sidebar, the plan card, the message field and every button (Resume, STOP) are out of view and out of the accessibility tree. `פקודות → התחלת הרצה` and `שיחה חדשה` from the menu bar change nothing (no journal event). Before the quit the same window, with the same history, was laid out correctly. Screenshot `lead-rehearsal/05-…jpg` |
| 5. Network off, local model | the owner's step; not run |

Goals tried, each proposed, approved and answered through the UI:
1. `שנה את הברכה ב-greeting.py מ-Hello ל-Shalom והוסף ב-test_greeting.py בדיקה לטקסט החדש` → failed after 23 s.
2. `בקובץ greeting.py החלף את המילה Hello במילה Shalom, ובקובץ test_greeting.py עדכן את הבדיקה כך שתצפה ל-Shalom, Dana!` → failed after 23 s.
3. `שנה את הברכה של הפרויקט מ-"Hello" ל-"Shalom" והוסף בדיקה לטקסט החדש` (the card's wording) → failed after 150 s.

Seen on the way:
- The Mac plan card shows `נכשל 0/1` with no reason; the chat does not say why or what to do next.
- The phone plan tab shows paths, experts, budget and state, but not the goal text and not the pending Ask; the Ask can only be answered on the Mac.
- The daemon keeps nothing of the model's answer, so the cause of `unusable_answer` cannot be read afterwards.
- The installed gate passes with an English goal on a JavaScript fixture; it does not cover the card's case (Python project, Hebrew goal, change plus a new test).
- A new proposal after a failed run now shows `הרצה טרם התחילה` (T124 works). The honest reason `unusable_answer` is recorded (T125 works).

Conclusion: the card cannot pass on the installed build: the local 7b model fails its central step (T127), and after a relaunch with a long conversation the Mac window is unusable, so the run cannot be resumed there (T128). Screenshots in `lead-rehearsal/`.

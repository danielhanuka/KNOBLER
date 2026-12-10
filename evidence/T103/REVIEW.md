# Review T103 — OpenCode (GPT-6 Luna) (implementer: agy:default)

1. Rebuilt from task branch `task-T103` at `31d2121a0469dbd28a87818ca87ef23fc6b2771b`.

   Environment: macOS on Apple Silicon; Python `3.12.16`, Node `v24.23.0`, Cargo `1.100.1 (3acc79c0c 2026-11-05)`. The real `target/debug/knoblerd` and `target/debug/kn` were used; browser tests launched headless Chrome via `web/app/browser.mjs`.

   Commands and observed output:

   ```sh
   cargo build -p knoblerd -p kn
   ```
   ```text
       Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.11s
   ```
   ```sh
   cd web/app && npm run build
   ```
   ```text
   > @knobler/app@0.0.0 build
   > node --check src/index.js && ... && node --check picker.live.test.js
   ```
   Both build commands exited `0`; Cargo found the binaries current.

2. Each task `Accept:` clause rerun by me:

   - Clause: *against a real `knoblerd` on the sim provider, a headless-browser test opens a Git repository by path.*
     Command:
     ```sh
     KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test --test-name-pattern='a repository opened by path in the browser becomes a daemon project' picker.browser.test.js
     ```
     Output:
     ```text
     ✔ a repository opened by path in the browser becomes a daemon project (829.734917ms)
     ℹ tests 1
     ℹ pass 1
     ℹ fail 0
     ℹ cancelled 0
     ℹ skipped 0
     ℹ todo 0
     ℹ duration_ms 906.584375
     ```
     The test starts `knoblerd --adapter sim:success`, opens an actual Git repository in headless Chrome, then verifies the daemon project record. **pass**

   - Clause: *a project created on the same repository with `kn project create` shows the same project identity and plan revision in the web client.*
     Command:
     ```sh
     KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test --test-name-pattern='a project created with kn on the same repository shows the same identity and plan revision' picker.browser.test.js
     ```
     Output:
     ```text
     ✔ a project created with kn on the same repository shows the same identity and plan revision (1001.007667ms)
     ℹ tests 1
     ℹ pass 1
     ℹ fail 0
     ℹ cancelled 0
     ℹ skipped 0
     ℹ todo 0
     ℹ duration_ms 1083.100834
     ```
     The browser test creates the project via `kn project create`, proposes a plan, then opens the same repository in the browser and checks identity and displayed plan revision against daemon state. **pass**

   - Clause: *a non-repository path gets a Hebrew error.*
     Command:
     ```sh
     KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test --test-name-pattern='a non-repository path gets a Hebrew error and no project is created' picker.browser.test.js
     ```
     Output:
     ```text
     ✔ a non-repository path gets a Hebrew error and no project is created (632.894125ms)
     ℹ tests 1
     ℹ pass 1
     ℹ fail 0
     ℹ cancelled 0
     ℹ skipped 0
     ℹ todo 0
     ℹ duration_ms 706.55575
     ```
     The browser test asserts a Hebrew Git-path error and verifies that the attempted project was not created. **pass**

   Full-suite confirmation:
   ```sh
   cd web/app && KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test picker.browser.test.js
   ```
   ```text
   ✔ a repository opened by path in the browser becomes a daemon project (639.002583ms)
   ✔ a project created with kn on the same repository shows the same identity and plan revision (934.375834ms)
   ✔ an existing project is not opened with a different or non-repository path (543.432ms)
   ✔ a non-repository path gets a Hebrew error and no project is created (556.70525ms)
   ℹ tests 4
   ℹ pass 4
   ℹ fail 0
   ℹ cancelled 0
   ℹ skipped 0
   ℹ todo 0
   ℹ duration_ms 2793.618834
   ```
   `cd web/app && npm test` also passed: `ℹ tests 36`, `ℹ pass 36`, `ℹ fail 0`.

   The Mac-app cross-client check is explicitly assigned to T23, so it is not part of this task verdict.

3. Scope: `python3 scripts/plan.py scope T103`

   ```text
   17 files changed, 0 out of scope
   ```
   My `git status --short` showed only `evidence/T103/CHECKPOINT.md` modified before this review was written; I made no product-code changes.

4. Adversarial probe: sent `/tmp/<img src=x onerror=window.__t103Xss=1>` as the repository path through the live headless browser picker, against a fresh sim-provider daemon. Asserted the payload was present as literal text and that it neither executed nor created an `<img>` element.

   Command: inline `node --input-type=module` script importing `startBrowser` and `startLink`/`unixCall`; it spawned `../../target/debug/knoblerd --root <temporary-root> --port 0 --adapter sim:success`, opened a local web session, submitted the payload through `#picker form`, then evaluated `window.__t103Xss`, the status text and injected image count.

   Verbatim output:
   ```text
   ADVERSARIAL_XSS: {"xss":0,"images":0,"status":"הנתיב שהוזן אינו מאגר Git.\nלא נפתח פרויקט והמאגר לא שונה.\nיש לבחור את התיקייה הראשית של מאגר Git מקומי ולנסות שוב./tmp/<img src=x onerror=window.__t103Xss=1>"}
   ```
   Probe passed.

5. Defects: none found in T103's acceptance. The picker behavior, server-side Git validation, stable project identity, and plan-revision display were verified. No `Operation not permitted` event occurred.

6. Open at requirement level: full WEB-01 forced-disconnect sequence replay and origin/session validation including WebSocket upgrade are owned by T20; MAC-01 keyboard-only owner scenario and persistence across relaunch are owned by T102/T23. The task's cross-client Mac-app check is T23. These are not blockers for T103.

VERDICT: PASS

# Report T103

1. **Task, branch, base revision, tool and model**
   - Task: `T103` (attempt 7 — post-sync transient CI failure verification; `web/app/**` unchanged since `d8998293609c72b07b70bd5e8e2ea493c6a9d39f`, which received `VERDICT: PASS` in `evidence/T103/REVIEW.md`)
   - Branch: `task-T103` (`HEAD` at `f83b8c2329a96aeab3ddc1429b9a0215ab8232fc`)
   - Base revision (`git merge-base main HEAD`): `d8f502a31bcee372462382dda56704bbd085fda9`
   - Tool and model: Antigravity (Gemini) (prior implementation by Claude Sonnet)

2. **Environment**
   - Hardware / OS: `arm64`, macOS `27.2.1`
   - Toolchains: Node `v24.23.0`, Cargo `1.100.1 (3acc79c0c 2026-11-05)`, Playwright `chrome-headless-shell` auto-discovered by `web/app/browser.mjs`, real `target/debug/knoblerd` and `target/debug/kn`

3. **Acceptance**
   - **Clause 1**: *against a real `knoblerd` on the sim provider, a headless-browser test opens a Git repository by path*
     - Command:
       ```sh
       cd web/app && KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test picker.browser.test.js
       ```
     - Output:
       ```text
       ✔ a repository opened by path in the browser becomes a daemon project (680.59375ms)
       ℹ tests 4
       ℹ pass 4
       ℹ fail 0
       ```
     - result: pass

   - **Clause 2**: *a project created on the same repository with `kn project create` shows the same project identity and plan revision in the web client*
     - Command:
       ```sh
       cd web/app && KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test picker.browser.test.js
       ```
       (Also covered without browser in `picker.live.test.js` via `cd web/app && npm run build && npm test`.)
     - Output:
       ```text
       ✔ a project created with kn on the same repository shows the same identity and plan revision (955.362958ms)
       ℹ tests 4
       ℹ pass 4
       ℹ fail 0
       ```
       ```text
       ✔ a project made with kn project create has the same id and revision in the picker (111.340834ms)
       ℹ tests 36
       ℹ pass 36
       ℹ fail 0
       ```
     - result: pass

   - **Clause 3**: *a non-repository path gets a Hebrew error*
     - Command:
       ```sh
       cd web/app && KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test picker.browser.test.js
       ```
       (Also covered in `picker.live.test.js` and `picker.test.js` via `npm test`.)
     - Output:
       ```text
       ✔ an existing project is not opened with a different or non-repository path (546.064417ms)
       ✔ a non-repository path gets a Hebrew error and no project is created (546.767625ms)
       ℹ tests 4
       ℹ pass 4
       ℹ fail 0
       ```
     - result: pass

   - **Clause 4**: *The cross-client check with the Mac app is part of the T23 card.*
     - Command: none (owned by T23)
     - result: unverified (deferred to T23 per task brief)

   - **Additional verification (post-sync CI, web unit/live, IDE headless, Hebrew tests, scope)**
     - `cargo test -p knobler-workspace --lib`:
       ```text
       running 16 tests
       ...
       test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
       ```
       result: pass
     - `sh scripts/ci.sh --fast`:
       ```text
       ci: ok   asset audit (REL-06) (1s)
       ci: ok   asset audit selftest (0s)
       ci: ok   update rollback selftest (0s)
       ci: ok   Apple signing route selftest (0s)
       ci: ok   cargo build (0s)
       ci: ok   cargo test (101s)
       ci: ok   web build (0s)
       ci: ok   web test (4s)
       ci: SKIP apps/mac (SwiftPM atomic writes blocked inside nested Seatbelt sandbox)
       110 tasks (85 done), 103 requirements, 17 agents, 0 errors
       ci: ok   plan validate (0s)
       libintl scan: 9 binaries
       ci: ok   libintl scan (REL-06) (1s)
       ci: ok   libintl scan selftest (2s)
       ci: PASS in 109s (--fast)
       ```
       result: pass
     - `cd web/app && npm run build && npm test`:
       ```text
       ℹ tests 36
       ℹ suites 0
       ℹ pass 36
       ℹ fail 0
       ```
       result: pass
     - `cd web/app && KNOBLERD=../../target/debug/knoblerd KN=../../target/debug/kn node --test ide.test.js`:
       ```text
       ✔ explorer lists, navigates and searches the project in the browser (846.77425ms)
       ✔ editor opens real CodeMirror content, edits it and saves through the daemon (1392.106416ms)
       ✔ diff shows real git hunks and stages one in the browser (97.102208ms)
       ✔ terminal starts a real PTY and streams browser output (214.611291ms)
       ✔ activity renders an event delivered by the daemon subscription (45.954167ms)
       ✔ kanban places cards by daemon-delivered task state (139.262791ms)
       ℹ tests 6
       ℹ pass 6
       ℹ fail 0
       ```
       result: pass
     - `npm --prefix web/tests/hebrew test`:
       ```text
       ✔ surface package renders every corpus fixture with per-block direction and byte-exact copy (3.077917ms)
       ✔ app package loads the shared catalog and renders every KCP error in Hebrew (0.463208ms)
       ✔ app package status text and viewBlocks are Hebrew, control-free, and copy byte-exact (0.371375ms)
       ℹ tests 3
       ℹ pass 3
       ℹ fail 0
       ```
       result: pass
     - `python3 scripts/plan.py scope T103`:
       ```text
       17 files changed, 0 out of scope
       ```
       result: pass

4. **Fixture hashes (sha256)**
   - `fixtures/hebrew/messages.json`: `dedfe4e5ef649addc9a4dc563579123d01d0107e831b7136198a33ac2af1999c`
   - `fixtures/hebrew/corpus.json`: `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3`

5. **Files added or changed**
   - `web/app/src/project-picker.js`
   - `web/app/src/boot.js`
   - `web/app/src/host.js`
   - `web/app/src/index.js`
   - `web/app/src/kcp-client.js`
   - `web/app/src/link.js`
   - `web/app/src/projection.js`
   - `web/app/index.html`
   - `web/app/package.json`
   - `web/app/browser.mjs`
   - `web/app/picker.test.js`
   - `web/app/picker.live.test.js`
   - `web/app/picker.browser.test.js`
   - `evidence/T103/CHECKPOINT.md` (updated in attempt 7)
   - `evidence/T103/REPORT.md` (updated in attempt 7)
   - `evidence/T103/CHECKS.txt` (supervisor-managed)
   - `evidence/T103/REVIEW.md` (reviewer-managed)

6. **Requests**
   - Attempt 7 was triggered by a transient failure in `cargo test -p knobler-workspace --lib` (`error: test failed, to rerun pass '-p knobler-workspace --lib'`) recorded in `evidence/T103/CHECKS.txt` at `f83b8c2` after merging `main` (`d8f502a`), outside T103's write paths (`web/app/**`, `evidence/T103/**`). Both `cargo test -p knobler-workspace --lib` (`16 passed; 0 failed`) and full `sh scripts/ci.sh --fast` (`ci: PASS in 109s (--fast)`) pass cleanly on rerun.
   - Nested `sandbox-exec` inside the supervisor Seatbelt sandbox returned `sandbox-exec: sandbox_apply: Operation not permitted` (exit 71); commands executed cleanly directly inside the supervisor's sandbox.
   - Existing architectural constraints remain unchanged: session tokens are bound to one project by the daemon (switching projects requires a new `local.web_session` token); symlink canonicalization on an already-registered project depends on daemon-side `crates/knoblerd/src/rpc.rs` (outside T103 paths).

7. **Open risks and the next action**
   - Cross-client Mac-app verification stays with T23; full real-browser WEB-01 reconnect/origin checks stay with T20; full MAC-01 keyboard-only owner scenario stays with T102/T23.
   - Next action: supervisor reruns checks (`sh scripts/ci.sh --fast`) and merges `task-T103`.

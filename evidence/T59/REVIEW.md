# Review T59 — deepseek/deepseek-v4-pro (implementer: opencode-go/kimi-k3.1-pro)

## 1. Rebuilt from the task branch

- Branch `task-T59`, HEAD `c9690f9eca51a89a80cf5e46cfbb4cd8b48bf939` (`T59: supervisor checks`). Implementer attempt-7 commit `d8bc1d9` is an ancestor; I verified `git diff d905d76..d8bc1d9 -- web/app/ide.test.js` changes **only** the six async-assertion lines plus evidence files.
- `npm --prefix web run --silent build` → exit 0:
  ```
  Built offline bundle in /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T59/knobler-surface (web/surface/dist is not writable)
  ```
- Daemon present at `target/debug/knoblerd` (arm64, macOS 27.2.1, Node v24.23.0). Real Blink headless browser used: Playwright-bundled `chrome-headless-shell` 159.0.8154.6 (Google Chrome itself still cannot create its profile under the OS seatbelt — Crashpad/ProcessSingleton `Operation not permitted` — so `KNOBLER_CHROME` points at the installed headless shell).

## 2. Acceptance clause rerun by me

Clause: *"a headless-browser suite drives explorer, editor, diff, terminal, activity and Kanban against the daemon; the interactive pass is accepted at G4."*

Command (verbatim):
```
KNOBLER_CHROME=/Users/owner/Library/Caches/ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-mac-arm64/chrome-headless-shell KNOBLER_REQUIRE_PTY=1 KNOBLERD=target/debug/knoblerd node --test web/app/ide.test.js
```
Output (verbatim):
```
✔ explorer lists, navigates and searches the project in the browser (1042.4445ms)
✔ editor opens real CodeMirror content, edits it and saves through the daemon (1880.483542ms)
✔ diff shows real git hunks and stages one in the browser (96.949041ms)
✔ terminal starts a real PTY and streams browser output (210.113667ms)
✔ activity renders an event delivered by the daemon subscription (50.305958ms)
✔ kanban places cards by daemon-delivered task state (134.136ms)
ℹ tests 6
ℹ pass 6
ℹ fail 0
ℹ skipped 0
ℹ duration_ms 3571.503584
```
result: **pass**. `KNOBLER_REQUIRE_PTY=1` is set and the terminal case reports `pass` (not `skip`), so a real PTY was allocated. The suite loads the real `index.html`/`boot.js`/Surface Kit/CodeMirror bundle over the authenticated loopback link and drives the DOM and CDP input against a live `knoblerd`; there is no DOM shim, fake editor engine or local event injection.

Requirement WEB-03 (Explorer, editor, diff, terminal, activity and Kanban usable in the browser against the same daemon): **pass for this task's headless acceptance**. The six browser cases exercise the production boot → shared KCP client → `mountIde` path against the same live daemon.

Supporting reruns (not the clause, for completeness):
- `KNOBLER_REQUIRE_PTY=1 KNOBLERD=target/debug/knoblerd node --test web/app/ide-logic.test.js` → 6 pass, 0 fail.
- `KNOBLER_REQUIRE_PTY=1 KNOBLERD=target/debug/knoblerd npm --prefix web run --silent test` → 26 app tests + 3 Hebrew tests, all pass, 0 fail, 0 skipped.

## 3. Scope

```
python3 scripts/plan.py scope T59
23 files changed, 0 out of scope
```
result: **pass**. My reviewer artifact `evidence/T59/adversarial-paths.test.js` is inside the allowed `evidence/T59/**` path.

## 4. Adversarial probes

- **Negative control (non-vacuousness).** Copied `ide.test.js` to `evidence/T59/adv-negative.test.js`, pointed the imports at `web/app/`, and mutated only the explorer search term `"compute"` → `"ZZZ-NO-MATCH"`. Running the explorer case produced `✖ … Error: timeout waiting for browser search hits` (10.8s). This proves the browser suite genuinely drives the real search path and detects breakage; it is not a stub. (Copy removed after the run.)
- **Path-traversal battery.** `evidence/T59/adversarial-paths.test.js` (kept, reproducible) → 4 pass, 0 fail:
  1. `assertProjectPath` rejects 18 forms: `""`, `.`, `..`, `/abs`, `//x`, `./x`, `../x`, `a/../b`, `a/./b`, `a//b`, `a\b`, `a\0b`, `a\nb`, `a\rb`, `/`, `a/`, `/a`, `notes/../../etc/passwd`.
  2. `assertProjectPath` accepts `a..b.md` (dots inside a component), Hebrew components, and normal relative paths.
  3. `WRITE_SCRIPT` (shell boundary) rejects traversal via `/bin/sh` (non-zero exit) and accepts a legitimate dotted filename.
  4. A CRLF + multi-byte file (`שלום\r\ncafé ☕\n…`) round-trips byte-exact through the real daemon PTY fallback (workspace.open → writeFileBase64 → readFileBytes), and `readFileBytes(request,"../outside")` / `writeFileBase64(request,"a/../../x",…)` are rejected by the guard before any daemon interaction.

## 5. Defects

None found. The attempt-6 defect (async `count()` compared with `===` so 4 of 6 browser panes always timed out) is fixed at `web/app/ide.test.js` lines 238, 291, 298, 326, 340, 349 (now `await until(async () => (await count(...)) === N, …)`), and I confirmed those six lines are the only product-code changes in the fix commit. All six panes pass on a real Chromium.

Open at requirement level (does not change this verdict): the G4 interactive visual/bidi/caret pass is a separate later gate; daemon `run.*`/`plan.*`/`step.*` task-state production and native `workspace.file.read`/`workspace.file.write` remain unwired (both outside T59's write paths, covered by the PTY base64 fallback and wired `project.update` events).

VERDICT: PASS

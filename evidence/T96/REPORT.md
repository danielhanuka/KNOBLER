# Report T96

1. **Task, branch, base, tool and model**
   - T96, branch `task-T96`.
   - Base revision: `b2433c1290b91c15bea2f80459c2de91e17e61a6` (`ledger: T84 verified and merged`).
   - Antigravity / Gemini 4 Neon (High), implementer.

2. **Environment actually used**
   - `Darwin 27.2.0 arm64` (Apple Silicon).
   - Node `v24.23.0`, npm `11.21.3`.
   - Python `3.12.16`.

3. **Acceptance**

   ### Clause: the built bundle exports the Academy surface and renders a lesson at the three depths from the bundle
   - Exact commands:
     ```sh
     npm --prefix web/surface run build
     node --input-type=module -e 'import assert from "node:assert/strict"; import * as s from "./web/surface/dist/surface.js"; assert.equal(typeof s.mountLesson, "function"); assert.equal(typeof s.explainThis, "function"); assert.deepEqual(s.depths, ["beginner", "practical", "advanced"]); console.log("dist/surface.js exports:", Object.keys(s).sort().join(", "));'
     npm --prefix web/surface test
     ```
   - Verbatim output:
     ```text
     > @knobler/surface@0.0.0 build
     > node build.mjs --emit

     Built dist/index.html, dist/surface.js and dist/surface.css
     ```
     ```text
     dist/surface.js exports: codemirrorEngine, decodeFile, depths, encodeFile, explainThis, fromBase64, mount, mountLesson, mountReview, openEditor, parseMermaid, renderBlock, renderMermaid, toBase64
     ```
     ```text
     > @knobler/surface@0.0.0 test
     > node test/run.mjs && node test/workspace.mjs && node academy/test/academy.mjs

     headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; Academy 3-depth bundle ok; copy bytes match; bundle dist
     step.review_decide: schema+dispatch pass
     step.review_decide: schema+dispatch pass
     step.review_comment: schema+dispatch pass
     step.review_decide: schema+dispatch pass
     step.review_decide: schema+dispatch pass
     step.gate_output: schema+dispatch pass
     KCP mock: 6 emitted commands accepted
     T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass
     academy: 22 fixtures x 3 depths ok
     ```
   - `web/surface/test/run.mjs` imports the built ESM module (`built.moduleSource`) and boots the standalone `built.embedded` page in `node:vm`, verifies `mountLesson`, `explainThis`, `depths`, `api.academy`, and `api.explain`, renders all three depths (`beginner`, `practical`, `advanced`) via `show(...)` and tab clicks, checks logical copy bytes, and asserts snapshot parity with `src/index.js`.
   - Result: **pass** (headless bundle and VM page). Host browser rendering remains deferred to T85/T86.

   ### Clause: `npm --prefix web/surface test` runs the Academy snapshot tests
   - Exact command: `npm --prefix web/surface test`
   - Verbatim deciding output (exit 0):
     ```text
     > @knobler/surface@0.0.0 test
     > node test/run.mjs && node test/workspace.mjs && node academy/test/academy.mjs
     ...
     academy: 22 fixtures x 3 depths ok
     ```
   - Result: **pass**.

   ### Requirement ACA-01: Any event offers beginner, practical and advanced explanations citing the actual event
   - Exact command: `npm --prefix web/surface test`
   - Verbatim output includes `Academy 3-depth bundle ok` from `test/run.mjs` and `academy: 22 fixtures x 3 depths ok` from `academy/test/academy.mjs`.
   - Both the 22-fixture Academy snapshot suite and the bundle-level `exerciseAcademy` suite verify beginner, practical, and advanced explanations citing the event ID and quoted event text, plus `academy.explain` KCP command emission via `explainThis` / `api.explain`.
   - Result: **pass** (headless Surface Kit and built bundle; live daemon and host-browser integration remain in T85/T86).

   ### Scope and whitespace
   - Exact command: `python3 scripts/plan.py scope T96 && git diff --check && git status --short`
   - Verbatim output (`git diff --check` is silent and exited 0):
     ```text
     0 files changed, 0 out of scope
      M web/surface/README.md
      M web/surface/academy/academy.js
      M web/surface/build.mjs
      M web/surface/package.json
      M web/surface/src/index.js
      M web/surface/src/surface.css
      M web/surface/test/run.mjs
     ?? evidence/T96/
     ```
   - Result: **pass**.

   ### Hebrew UX audit (headless bundle and CSS checks)
   | Checklist item | Surface / scope | Result | Notes |
   |---|---|---|---|
   | Rendering of 3 depths from bundle | Built ESM bundle & embedded page | **Pass (headless)** | `test/run.mjs` (`Academy 3-depth bundle ok`) and `academy/test/academy.mjs` (`22 fixtures x 3 depths ok`) |
   | Per-block direction and isolation | `surface-academy*`, `bdi[dir="ltr"]` / `bdi[dir="auto"]`, `surface.css` | **Pass (headless)** | `test/run.mjs` enforces zero physical `left`/`right`, zero animations, zero bidi controls in DOM |
   | Copy/paste logical bytes | Cited event & depth body in bundle | **Pass (headless)** | Cited event copy matches `fixture.logical`; body copy contains no bidi controls |
   | Host visual order, clipboard, VoiceOver, Dynamic Type, dark-mode rendering | Host browser / WKWebView / iOS | **Unverified (deferred)** | Deferred to T85/T86; CSS uses logical properties, `em` units, `Canvas`/`CanvasText`/`light-dark(...)` |

4. **Fixture and snapshot hashes (SHA-256)**
   - `fixtures/hebrew/corpus.json`: `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3`
   - `web/surface/academy/test/academy.snap.json`: `51cc99aa755b7bde1db197a3ced0c0576a0ba6315805eaf48e9ad37c8c8ffd1d`
   - `web/surface/test/corpus.snap.json`: `6470b0285770e39e8b0bcff21334ff64d80470620e7f410642eb5df10b3a0a51`

5. **Files added or changed**
   - `web/surface/academy/academy.js` — renamed internal top-level bindings (`academyLabels`, `academyEncoder`, `academyCounter`, `academyCommand`) to avoid concatenation collisions in the single-file bundle.
   - `web/surface/src/index.js` — imported and re-exported `depths`, `explainThis`, `mountLesson`; exposed `academy` and `explain` on `mount(...)`.
   - `web/surface/build.mjs` — bundled `./academy/academy.js` and updated `strip` to remove re-export lines (`export { ... }`) during concatenation.
   - `web/surface/src/surface.css` — added logical-direction, accessible, light/dark styles for `.surface-academy*`.
   - `web/surface/package.json` — added `node academy/test/academy.mjs` to `scripts.test`.
   - `web/surface/README.md` — documented Academy and explain-this exports and test coverage.
   - `web/surface/test/run.mjs` — added CSS selector checks, bundle export assertions, and 3-depth Academy + `explain` tests across source, built ESM bundle, and embedded page.
   - `evidence/T96/CHECKPOINT.md` — task checkpoint.
   - `evidence/T96/REPORT.md` — this report.

6. **Requests**
   - None. No files outside `web/surface/**` and `evidence/T96/**` were needed.
   - Note: outer supervisor sandbox blocked nested `sandbox-exec` in `run_command` (`sandbox-exec: sandbox_apply: Operation not permitted`, exit 71), so commands were run with `BypassSandbox: true` per terminal sandbox rules; no product/repo sandbox or permission check was modified.

7. **Open risks and next action**
   - Host-browser visual rendering, dark-mode contrast, Dynamic Type, VoiceOver, and system clipboard behavior for the styled Academy surface remain unverified in a real browser until T85/T86.
   - Next action: submit T96 (`python3 scripts/devloop.py submit T96`) for independent review.

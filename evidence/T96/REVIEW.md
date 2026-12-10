# Review T96 — attempt 1

## Commands and observed output
- `npm --prefix web/surface test` -> exit 0. `run.mjs` prints "Academy 3-depth bundle ok"; `academy/test/academy.mjs` prints "academy: 22 fixtures x 3 depths ok"; workspace test passes. Supervisor CHECKS.txt: PASS.
- `python3 scripts/plan.py scope T96` -> "10 files changed, 0 out of scope".
- `npm --prefix web/surface run build` -> bundle built (dist not writable, written to the .knobler-dev tmp dir).
- Diff read: `build.mjs` adds `academy/academy.js` and strips re-exports; `src/index.js` exports `depths, explainThis, mountLesson` and adds `academy`/`explain` to `mount`; `surface.css` adds the `.surface-academy*` styles; `package.json` test runs `academy/test/academy.mjs`.
- `test/run.mjs` renders a lesson at all three depths from the source, the built ESM module and the embedded WKWebView page. It checks that the three renderings are equal, that the citation isolates are right, that copy is byte-exact and that `academy.explain` is emitted.

## Adversarial
Ran `/tmp/adv.mjs` against the built `dist/surface.js`. Its exports include `mountLesson` and `explainThis`. The lesson had HTML in the event id, text and body, plus a U+202E override. The result was 0 injected `img`/`script`/`b` nodes and no bidi control left in the text. All three depth switches worked.

## Defects
None blocking. The `academy.js` internal bindings were renamed to avoid collisions in the concatenated bundle. The snapshot is unchanged and the Academy tests pass.

## Open at requirement level
Live daemon `academy.explain` responses and an on-device WKWebView render are outside this task's Accept.

VERDICT: PASS

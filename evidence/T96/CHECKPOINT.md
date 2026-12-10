# Checkpoint T96 — 2026-12-09 14:15 +02:00 — Antigravity / Gemini 4 Neon (High)
## Done
- Renamed colliding top-level bindings in `web/surface/academy/academy.js` (`academyLabels`, `academyEncoder`, `academyCounter`, `academyCommand`).
- Exported `depths`, `explainThis`, `mountLesson` from `web/surface/src/index.js` and added `academy` and `explain` methods to `mount(...)`.
- Bundled `./academy/academy.js` in `web/surface/build.mjs` and updated `strip` to drop re-export lines (`export { ... }`).
- Added logical-direction, light/dark, accessible Academy styles to `web/surface/src/surface.css`.
- Wired `node academy/test/academy.mjs` into `web/surface/package.json` `test` script and documented Academy exports in `web/surface/README.md`.
- Added bundle-level Academy 3-depth rendering, copy, and `academy.explain` tests across source, built ESM module, and embedded WKWebView page in `web/surface/test/run.mjs`.
- Verified `npm --prefix web/surface run build`, `npm --prefix web/surface test`, `dist/surface.js` exports, and `python3 scripts/plan.py scope T96`.
- Wrote `evidence/T96/REPORT.md`.
## Next
- Ready for supervisor submission and independent review.
## Decisions
- Normalized VM-realm command object via `JSON.parse(JSON.stringify(cmdDefault))` in `web/surface/test/run.mjs` for cross-realm `assert.deepEqual` prototype compatibility.
- Renamed only internal non-exported bindings in `academy.js` so `academy.snap.json` remains unchanged.
## Open questions / blockers
- none
## How to verify what is done
- `npm --prefix web/surface run build` -> exits 0, builds `dist/index.html`, `dist/surface.js`, `dist/surface.css`, `dist/codemirror.js`.
- `npm --prefix web/surface test` -> exits 0, runs `test/run.mjs`, `test/workspace.mjs`, and `academy/test/academy.mjs`.
- `python3 scripts/plan.py scope T96` -> exits 0 with 0 out of scope.

## Review
Review done: PASS

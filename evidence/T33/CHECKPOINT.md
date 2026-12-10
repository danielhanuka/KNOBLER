# Checkpoint T33 — 2026-12-06 — Grok 4.7
## Done
- Offline Surface Kit bundle in `web/surface/` renders chat, Markdown, lists, tables, code, and diffs with BiDi isolates and source-offset copy.
- `npm --prefix web run test` passes: 21 corpus snapshots, Markdown CRLF, partial copy, and 9 Hebrew errors. Copy bytes match `copy_utf8_hex`.
- With `dist` not writable and `TMPDIR=/private/tmp`, build and test write the bundle to `/private/tmp/knobler-surface` and pass.
- `sh scripts/ci.sh --fast` passes outside the review profile: `ci: PASS in 2s (--fast)`.
## Next
- Supervisor reruns `sh scripts/ci.sh --fast` in the review sandbox. Nothing left to edit unless that check fails.
## Decisions
- Safari versus desktop glyph order stays in `web/surface/test/browsers.mjs` for T20. The sandbox test does not launch a browser.
- `dir="auto"` plus LTR isolates express first-strong direction. Code and diff use `dir="ltr"` and `text-align: start`.
- The Hebrew error catalog is baked into the offline bundle. Callers of `src/index.js` pass `catalog`.
- When `web/surface/dist` returns EPERM or EACCES, the bundle is written to `$TMPDIR/knobler-surface`.
## Open questions / blockers
- Nested `sandbox-exec` was denied (`sandbox_apply: Operation not permitted`). The write-denial path was simulated, not applied as the review profile.
- Visual glyph order, OS paste, VoiceOver, Hebrew keyboard, and a physical iPhone are unverified.
## How to verify what is done
- `npm --prefix web run --silent test` -> `headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; copy bytes match`
- `sh scripts/ci.sh --fast` -> `ci: PASS in 2s (--fast)`
review done

# Checkpoint T34 — 2026-12-06 — Codex
## Done
- Rebuilt both bundles and verified the loopback responses for both editor URLs, assets and corpus. Recorded bundle sizes, licenses, notices and fixture hashes.
- Type-checked the Swift host. Attempted the SwiftPM build and headless browser load. Recorded the permission failures and separated HTTP asset delivery from browser rendering.
- Updated ADR.md to the lead's provisional Surface Kit go with CodeMirror 6 in WKWebView and retained the native fallback.
- Added the T92 owner baseline procedure and target table to the spike README. Interactive results are marked unverified.
## Next
- Independent review of the revised phase 0 acceptance. Run the owner procedure at T92 and attach the measurements to the baseline.
## Decisions
- Use CodeMirror 6 in WKWebView provisionally, per D-09. Revisit the ADR if T92 measurements refute the choice.
## Open questions / blockers
- SwiftPM's manifest sandbox and browser launch are restricted in this session. Device checks are deferred to T92 by the task acceptance.
## How to verify what is done
- `cd web/spikes/t34 && npm ci --workspaces=false --cache .npm-cache --no-audit --no-fund && npm run bundle --workspaces=false && node --check run.mjs`
- Run `python3 serve.py --port 0` from the spike directory and request both editor URLs and assets over loopback.
- `python3 scripts/plan.py scope T34` from the root.

## Review attempt 2 (Claude Sonnet)
- Reran scope, sizes, fixtures hash, Swift type-check. Wrote REVIEW.md, VERDICT: PASS.

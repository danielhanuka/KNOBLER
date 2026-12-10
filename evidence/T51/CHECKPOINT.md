# Checkpoint T51 — 2026-12-06 — Grok 4.7
## Done
- Mixed-language logical bytes: `npm --prefix web/surface test` passed, including BOM, mixed endings and end-of-file edits in `test/workspace.mjs`.
- Hunk decisions emit KCP commands: the same run accepted six `step.review_decide` / `step.review_comment` / `step.gate_output` envelopes on the reference mock.
- Recorded agent-diff fixture: the same run opened every hunk's linked gate output.
- Offline page: CodeMirror is inlined and loads on the first `editor()` call. The page check allows only `http://www.w3.org/2000/svg`. Forcing `lineSeparator` to `"\n"` was removed so a pasted CR is not saved twice.
- WKWebView (`node web/surface/test/editor-webkit.mjs`): visual ArrowRight, logical selection `abc שלום`, copy payload `c שלום d`, and a CRLF paste all passed.
- `sh scripts/ci.sh --fast` ended `ci: PASS in 64s (--fast)`. `python3 scripts/plan.py scope T51` -> `23 files changed, 0 out of scope`.
## Next
- Independent review. Evidence is `evidence/T51/REPORT.md`.
## Decisions
- The file explorer over a real project is T54 (`apps/mac/Features/Workspace/**`). This task supplies the editor and the review pane.
- A rejection reaches the worker as the KCP command the reference mock accepts. No daemon is in this task's paths.
- The editor copy check uses CodeMirror's clipboardData handler inside WKWebView. The system pasteboard, IME and VoiceOver stay device checks.
## Open questions / blockers
- none in this task's paths. IME, system pasteboard, VoiceOver, Dynamic Type and dark contrast remain unverified (needs device).
## How to verify what is done
- `npm --prefix web/surface test` -> `T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass`.
- `node web/surface/test/editor-webkit.mjs` -> `T51 WKWebView: styles, visual caret, logical selection, copy bytes and CRLF paste pass`.

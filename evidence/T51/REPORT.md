# Report T51

1. **Task, branch, base, tool and model**
   - Task T51, attempt 7, role `web`, phase 4, branch `task-T51`.
   - Task base: `31beb3d5908d647049baae8935a65df34b6d755e`. Resumed at `f51a9d382dffeed091c6197f8725f82928d0e533` (supervisor checks after attempt 5). Kept the editor, Mermaid renderer and review pane.
   - Tool/model: Grok Build / Grok 4.7. No commit, merge or push was made.

2. **Environment actually used**
   - Apple Silicon Mac (`arm64`), macOS 27.2.1, build 26B131.
   - Node v24.23.0, npm 11.21.3, Python 3.12.16, Swift 6.4.2 (swiftlang-6.4.2.1.9).
   - Headless DOM tests, plus one WKWebView load of the offline page via `web/surface/test/webkit.swift`. No IME, VoiceOver, Dynamic Type or system pasteboard was used.

3. **Acceptance**

   ### Clause: `mixed-language file edits keep logical bytes`

   - Exact command:
     ```bash
     npm --prefix web/surface test
     ```
   - Deciding output:
     ```text
     headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; copy bytes match; bundle dist
     T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass
     ```
   - `test/workspace.mjs` round-trips BOM, LF/CRLF/mixed/lone-CR, empty input and the end-of-file edits (append a Hebrew line, drop a trailing newline, split `שלום world`). Invalid UTF-8 is refused. `editor.save()` puts those bytes in `content_base64`.
   - WKWebView command and deciding output:
     ```bash
     node web/surface/test/editor-webkit.mjs
     ```
     ```text
     caret walk (logical offset@x): 0@27 1@35 2@43 3@51 4@58 7@67 6@74 5@82 8@89 9@98 10@106 11@113 12@121
     selection: [0,8) "abc שלום"
     copy hex: 6320d7a9d79cd795d79d2064
     saved after paste: "﻿abc שלום def ⁧עוד⁩\r\nnew שורה\r\nשורה שנייה with `git diff`\r\n"
     T51 WKWebView: styles, visual caret, logical selection, copy bytes and CRLF paste pass
     ```
   - The unedited file keeps its BOM and CRLF. ArrowRight's x positions only increase, and the logical head moves backward through `שלום` (7, then 6, then 5). Shift-Right selects the one logical range `[0,8)` = `abc שלום`. Copy of `[2,10)` is the bytes of `c שלום d` (`6320d7a9d79cd795d79d2064`). Pasting ` ⁧עוד⁩\r\nnew שורה` into the CRLF file saves one CRLF, not CR+CRLF.
   - That paste used to save `\r\r\n` because `EditorState.lineSeparator.of("\n")` makes CodeMirror split only on LF and keep the CR. The adapter no longer sets that facet; the default normalizer turns CRLF and CR into LF, and `encodeFile` writes the file's own terminators.
   - **Result: pass** for logical bytes, visual caret, logical selection and the editor's copy payload. The system pasteboard and IME were not used: the probe dispatches synthetic key and clipboard events. Those two remain **unverified (needs device)**.

   ### Clause: `hunk decisions emit KCP commands`

   - Exact command: `npm --prefix web/surface test`
   - Output, verbatim:
     ```text
     step.review_decide: schema+dispatch pass
     step.review_decide: schema+dispatch pass
     step.review_comment: schema+dispatch pass
     step.review_decide: schema+dispatch pass
     step.review_decide: schema+dispatch pass
     step.gate_output: schema+dispatch pass
     KCP mock: 6 emitted commands accepted
     T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass
     ```
   - The envelopes come from the review pane, are checked against `contracts/kcp-v0.schema.json` by `tools/kcp-mock`, and `Scenario.receive()` accepts them. Reject carries the comment. Orphan hunks omit `step`.
   - **Result: pass** at the client/mock boundary. The mock does not schedule a worker. No daemon is in this task's paths.

   ### Clause: `every hunk of a recorded agent-diff fixture opens its linked gate output`

   - Exact command: `npm --prefix web/surface test`
   - Deciding output: `T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass`
   - The test mounts `test/fixtures/agent-diff.json`, checks groups `s1 = [notes.md#0]` and `s2 = [notes.md#1, src.rs#0]`, and opens each hunk's gate text (`gate/s1/lint`, `gate/s2/test`, `gate/s2/test`).
   - **Result: pass** for that fixture. Its unified diff is a recorded `git diff -U1`. Step and gate metadata are authored; the fixture says so. No daemon recording exists.

   ### CI and scope

   - ```text
     $ sh scripts/ci.sh --fast
     ci: ok   cargo test (62s)
     Built dist/index.html, dist/surface.js and dist/surface.css
     ci: ok   web build (1s)
     T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass
     ci: ok   web test (1s)
     96 tasks (24 done), 103 requirements, 17 agents, 0 errors
     ci: ok   plan validate (0s)
     ci: PASS in 64s (--fast)
     ```
     Result: **pass**. The previous supervisor check failed because the inlined editor made `/https?:|wss?:/` match `windows:` and `http://www.w3.org/2000/svg`. The page check now allows only that SVG namespace URL, which is the cursor image's namespace and is not fetched (`default-src 'none'`). Headless boot parses the engine and runs it on the first `editor()` call, so the fake DOM no longer executes CodeMirror.
   - ```text
     $ python3 scripts/plan.py scope T51
     23 files changed, 0 out of scope
     ```

   ### Hebrew UX audit

   | Surface | Fixture/check | Result and evidence |
   |---|---|---|
   | Editor | Mixed Hebrew/English bytes, BOM, endings | **pass** in `workspace.mjs` |
   | Editor | Visual caret and logical selection across the boundary | **pass** in WKWebView, macOS 27.2.1, command above. Walk `0@27 … 7@67 6@74 5@82 … 12@121`; selection `[0,8)` `abc שלום` |
   | Editor | Copy payload | **pass** in WKWebView for the editor's `clipboardData` (`c שלום d`). System pasteboard **unverified (needs device)** |
   | Editor | IME, Hebrew-layout shortcuts, VoiceOver | **unverified (needs device)** |
   | Markdown | 21 non-terminal corpus fixtures, copy bytes, 9 Hebrew errors | **pass** in `test/run.mjs` |
   | Markdown/Mermaid | Flowchart, unsupported diagram, empty diagram, no script element | **pass** in `workspace.mjs` |
   | Diff review | Three fixture hunks, LTR diff, isolated step id/title/gate name | **pass** headless DOM |
   | Diff review / gate output | Copy of logical bytes | **pass** headless. System pasteboard **unverified (needs device)** |
   | Gate output | Each hunk opens its fixture output | **pass** headless |
   | Editor, review, Mermaid | Dynamic Type, dark contrast, VoiceOver | **unverified (needs device)**. The headless host sets `data-theme` and `font-size`; no visual contrast audit was run |
   | Search | Not implemented on these panes | not applicable |

4. **Fixture hashes (SHA-256)**

   ```text
   665323c5f202f126939395e278c8b6d38da0cf2b0f70ebf6d4994bb2b0131453  web/surface/test/fixtures/agent-diff.json
   7e74e0efa8cd2ef914039cb2f71708a774845203fac67635c9a447b114c9472d  web/surface/vendor/codemirror.js
   ```

   Neither file was modified in this attempt.

5. **Files added or changed by the task**

   - `web/surface/README.md` — host notes, including the WKWebView editor probe.
   - `web/surface/build.mjs` — inline the editor and load it on the first `editor()` call.
   - `web/surface/package.json` — test script and `./codemirror.js` export.
   - `web/surface/src/editor.js` — CodeMirror adapter and logical-byte save. This attempt stopped forcing `lineSeparator` to `"\n"`.
   - `web/surface/src/index.js` — mounts editor and review and registers their copy blocks.
   - `web/surface/src/mermaid.js` — offline flowchart subset.
   - `web/surface/src/render.js` — Markdown fence hook for Mermaid.
   - `web/surface/src/review.js` — hunks grouped by plan step, gate links, KCP decisions.
   - `web/surface/src/surface.css` — logical-direction presentation.
   - `web/surface/test/dom.mjs` — headless DOM events.
   - `web/surface/test/editor-webkit.mjs` — WKWebView caret, selection, copy and paste probe. Offsets match the LF view, which does not contain the BOM.
   - `web/surface/test/fixtures/agent-diff.json` — three-hunk mixed-language diff with step and gate metadata.
   - `web/surface/test/run.mjs` — offline-page URL check allows only the SVG namespace.
   - `web/surface/test/workspace.mjs` — editor, Mermaid, review and mock acceptance.
   - `web/surface/vendor/**` — pinned CodeMirror 6 bundle, notices and lockfile.
   - `evidence/T51/CHECKPOINT.md` and `evidence/T51/REPORT.md` — this attempt.
   - `evidence/T51/REVIEW.md` and `evidence/T51/CHECKS.txt` — previous reviewer and supervisor; not rewritten here.

6. **Requests**

   - **Contract:** `workspace.file.write` is still outside frozen `CommandMethod` (`project|conversation|step|export`, `plan.*`, `run.*`, `approval.answer`, `device.*`, `events.subscribe`). The editor emits it with the saved bytes. `docs/CONTRACTS.md` already names `workspace.*` as the T52 family. No schema change is proposed from this task.
   - **Catalog owner:** gate, comment and diagram labels are still literals in `review.js` and `mermaid.js`. Moving them into `fixtures/hebrew/messages.json` needs that file's owner.
   - Explorer integration over a real project is T54 (`apps/mac/Features/Workspace/**`). This task's work line is the editor, Markdown/Mermaid and the reviewable diff.
   - MEMORY: CodeMirror's `EditorState.lineSeparator` set to the string `"\n"` disables CRLF normalization, so a pasted CR is saved again as CR+CRLF.
   - No `Operation not permitted` event occurred. No credential, paid service or network fetch was used.

7. **Open risks and the next action**

   - IME, the system pasteboard, VoiceOver, largest Dynamic Type and light/dark contrast are **unverified (needs device)**.
   - P13–P16 editor and diff latency were not measured.
   - A daemon-produced agent diff and the worker's post-rejection scheduling are outside this Surface Kit task. The reference mock accepts the rejection command and its comment.
   - Next action: an independent reviewer reruns `npm --prefix web/surface test`, `node web/surface/test/editor-webkit.mjs`, `sh scripts/ci.sh --fast` and `python3 scripts/plan.py scope T51`.

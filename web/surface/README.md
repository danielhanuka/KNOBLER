# Surface Kit v0

Run `npm --prefix web/surface run build` from the repository root. The build uses Node and the canonical Hebrew message catalog. It has no install step or third-party dependencies.

- **WKWebView** Load `dist/index.html` with `loadFileURL(_:allowingReadAccessTo:)`. After navigation finishes, call `window.knoblerSurface` methods via `callAsyncJavaScript` with structured arguments. Register the `surface` script message handler for outbound KCP commands. If listening from JavaScript, the page emits `knobler-surface-ready`.
- **Web client** Import `mount` from `dist/surface.js`, include `dist/surface.css` and mount on an empty container. Supply `send` to route KCP commands through the host's existing authenticated channel and `onEvent` to receive KCP messages. Call `dispose()` when unmounting. The package exports `./codemirror.js` for hosts that use the editor adapter.

`receive(message)` accepts a KCP event or typed JSON-RPC error. Typed error fields are resolved against the Hebrew catalog. The host projects its own current view from events and calls `render(blocks)` to replace it. `send(command)` forwards a host-supplied KCP command unchanged. The renderers have no mutating controls; the editor and the review pane below are the only interactive parts. The standalone page enforces a CSP that permits only the bundled script and stylesheet.

`configure({locale, theme, textScale, reducedMotion})` sets the language, light/dark/system appearance, relative text size and reduced-motion preference. The Hebrew interface stays RTL and contains no animation.

Each block has `surface`, `logical` and optional `isolates`. Use `chat`, `markdown`, `diff`, `code`, `list` or `table`. Isolation ranges use sorted, disjoint, half-open UTF-8 offsets into `logical` and cannot span lines or tabs. Pass these ranges for interpolated values such as paths, model names, URLs and amounts. The ranges have an LTR base direction. Code and diff blocks use LTR layout. Use LF, CRLF or CR for source line separators; structured tables use tabs between cells.

The Markdown subset supports headings, one-line paragraphs, ordered and unordered lists, emphasis, strong emphasis, inline code and closed fenced code blocks. Use the structured table input for tabular data. HTML and unsupported syntax display as text. URLs remain text. Selecting a block copies its original source, including separators and Markdown source markers. Partial selections copy their logical source span. A selection across multiple blocks joins their source with LF. Directional wrappers exist only in the DOM.

`npm --prefix web/surface test` builds the bundle in memory, mounts it on a headless DOM, snapshots every non-terminal corpus fixture and checks that the copy handler returns the fixture bytes. The terminal fixture belongs to the terminal surface. When `web/surface/dist` is not writable, the build writes the same files under `$TMPDIR/knobler-surface`.

Safari versus the desktop browser, including glyph order, is accepted in T20. `node web/surface/test/browsers.mjs` runs that comparison after a build, outside the review sandbox. Set `SURFACE_CHROME` to override the Chrome executable.

For a system clipboard check, run `node web/surface/test/clipboard.mjs`. Open the printed `clipboard.html` in Safari or Chrome, or load it locally in the WKWebView host. For each fixture choose its ID, activate **בחירת הטקסט**, press Command-C, focus **הדבקה לבדיקה** and press Command-V. **הועתק בהצלחה** means the received paste event matches the fixture bytes exactly. Use the same page to inspect punctuation placement, table order and diff alignment in each host.

## Editor, Mermaid and diff review (T51)

- `api.editor({path, bytes, engine, project_id, expected_rev})` opens a file on an engine. `codemirrorEngine(cm)` adapts the vendored CodeMirror 6 bundle (`dist/codemirror.js`, source in `vendor/`). The engine sees LF text; `save()` rebuilds the bytes with the original BOM and per-line terminators (new lines take the dominant one), refuses invalid UTF-8, and sends `workspace.file.write` with `content_base64`. Call `accepted(rev, bytes)` when the daemon confirms.
- Markdown fences tagged `mermaid` render a flowchart subset (`graph`/`flowchart`, `A[x] -->|y| B`, chains) as an offline, accessible edge list; other diagram types stay as source. Copy still returns the Markdown bytes.
- `api.review({review, project_id, expected_rev})` shows hunks grouped by plan step. Each group and hunk has a gate-output button; output comes from `review.gate_outputs[ref]` or is requested with the schema-valid `step.gate_output` and delivered through `showGateOutput(ref, text)`. Accept, reject (with comment) and comment-only send `step.review_decide` and `step.review_comment`. Orphan hunks omit `step`. Diff and gate-output selections copy their exact logical bytes. Shape: see `test/fixtures/agent-diff.json`.

`npm --prefix web/surface test` also runs `test/workspace.mjs`. `node web/surface/test/editor-webkit.mjs` loads the offline page in WKWebView and checks visual caret movement, a logical selection across a Hebrew/Latin boundary, the editor copy payload and a CRLF paste. It needs macOS and `swift`. IME, the system pasteboard and VoiceOver remain device checks (T92).

## Academy and explain-this (T84/T96)

- `dist/surface.js` (and `src/index.js`) export `mountLesson`, `explainThis` and `depths` (`["beginner", "practical", "advanced"]`).
- Mounted instances expose `api.academy({lesson, depth, surface, isolates, labels})` and `api.explain(event, {project_id, expected_rev, force})` (also available on `window.knoblerSurface` in `dist/index.html`).
- `npm --prefix web/surface test` runs `academy/test/academy.mjs` alongside the bundle and workspace suites.

# T34 editor comparison

From this directory, in an interactive Mac owner session, run:

```sh
npm ci --workspaces=false --cache .npm-cache --no-audit --no-fund
npm run bundle --workspaces=false
python3 serve.py
```

Open `http://127.0.0.1:8340/?editor=cm` and `?editor=monaco` in a clean Safari window. In another terminal, run `swift build && .build/debug/SurfaceHost` and use the two editor links there. The server exposes only the compiled files. Selecting a project file reads it into browser memory. Edits stay in memory.

## T92 owner baseline

All interactive results below are **unverified**. Run the same corpus and real project files with CodeMirror 6 and Monaco in WKWebView and Safari. Record the host and editor versions, device and OS, fixture hash, project file hash and evidence filenames for each run. Use synthetic fixtures for AX dumps and recordings that will be retained.

| Measurement | Target or comparison |
|---|---|
| Warm keystroke to visible glyph, P13 | Median ≤ 16 ms |
| Cold keystroke to visible glyph, P14 | p95 ≤ 50 ms |
| RTL caret movement across a direction boundary, P15 | Median ≤ 8 ms |
| 1 KB mixed-Hebrew chat and unified diff render, P11 and P16 | Median ≤ 8 ms for chat and ≤ 12 ms for diff. Run on the corresponding T92 surfaces |
| RTL selection, IME and clipboard | Visual movement, logical selection, exact committed text and UTF-8 clipboard bytes |
| AX tree and VoiceOver | Logical reading order and correct language, confirmed by the owner |
| Cold navigation to first editable frame and memory RSS | Record and compare each host/editor. The performance specification gives no numeric target for these editor metrics |

Apply p95 ≤ 2× median where the performance specification governs. Record warm and cold results and report misses as defects or owner-approved ADRs. Keep the spike's physical measurements with the T92 baseline so they can inform the editor decision.

### Procedure for each host and editor

- Select all 16 fixtures. Compare their display against the descriptions in `fixtures.json`. Capture the editor and reading sample separately. Record each fixture ID, render result and clipboard result. For the editor copy test, select all, copy and paste into the labeled paste field. Record the `clipboard` result. The byte comparison represents the UTF-8 encoding of WebKit's plain-text paste payload. Use `pbpaste | shasum -a 256` independently when clipboard encoding affects the result. The reading sample renders structural markup such as lists and ANSI color. Select and copy that sample separately and compare to the logical visible text.
- Open two real project files, including `docs/HEBREW_UX.md`. Record only repo-relative paths and hashes. Replace text at a Hebrew/Latin boundary, copy and compare to an independently edited reference with exactly the same changes. Move with Left/Right and extend with Shift-Left/Right across that boundary. Record caret x-coordinates from the capture and UTF-16 anchor/head offsets from `spike.state()` or the caret log. Compare the selection to the intended logical substring and check grapheme boundaries around niqqud and emoji.
- Switch to the Hebrew layout and verify navigation and keyboard shortcuts. Exercise a system input method that generates real marked text, includes an update and commits at the mixed-text boundary. Save the trusted composition events and compare the final document with the expected insertion and caret. Check cancellation too. Direct Hebrew key input and marked-text composition are separate tests.
- Using a dedicated window containing only synthetic fixtures, dump that window with `swift ax-dump.swift PID`. Run from a terminal with Accessibility permission. Inspect roles, labels, reading order and editor text. Have the owner use VoiceOver with the same fixtures and record spoken order and language. Repeat keyboard navigation with light and dark appearances and the largest available text setting per host. Run the iPhone comparison before claiming client parity.
- With an unchanged refresh rate and normal foreground priority, save `JSON.stringify(spike.log)` and `JSON.stringify(spike.summary())` from Web Inspector after each run. Enter one key at a time, slowly enough for its two animation frames to finish. Reposition between caret measurements to exercise the same boundary. The update timestamp is a JS diagnostic and the frame timestamp is a presentation proxy. For P13–P15 use synchronized key-actuation and display capture at sufficient temporal resolution. Record resolution, event and first visible glyph/caret timestamps, and display refresh rate. Report ambiguous samples as unverified.
- Use three warm and three true cold repetitions per host/editor. Cold means first launch after reboot. Record physical first visible glyph and initial editable frame separately. Report each run, nearest-rank p95 and median, and test p95 ≤ 2× median alongside the relevant absolute target. From a clean idle host and again after loading the fixture and project file, record RSS of the host, its WebContent process and any worker processes using Activity Monitor or `ps -o pid,rss,comm -p PID[,PID...]`. Use a clean Safari session to attribute WebContent memory. Record per-process RSS in KiB and idle-to-loaded delta.

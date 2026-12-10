# T34 ADR — Surface Kit feasibility

**Status: Provisional go for Surface Kit with CodeMirror 6 in WKWebView, per the lead decision of 6 Dec 2026 (D-09). Revisit if T92 baseline evidence refutes the choice.**

## Measurements

Hardware was the target Apple M3 Pro with 18 GiB, macOS 27.2.1 (26B131) and Safari 27.2 (22625.2.8.11.9). The Node build ran on this machine. The Swift host source type-checked. SwiftPM manifest sandbox initialization and Safari launch were denied. Headless Chrome exited before navigation with a profile initialization error under the sandbox. Both editor URLs and their local assets returned HTTP 200. See REPORT.md for the build and headless checks.

| Metric | CodeMirror 6 | Monaco | Interpretation |
|---|---:|---:|---|
| Editor assets, raw | 271,535 B | 4,359,040 B | Monaco includes JS, CSS, codicon font and the separately built editor worker |
| Editor assets, gzip | 88,420 B | 1,152,117 B | Sum of individually gzipped assets |
| Warm keystroke to glyph, median and p95 (P13, ≤16 ms median) | unverified | unverified | Physical input and visible glyph capture pending |
| Cold keystroke to glyph, median and p95 (P14, ≤50 ms p95) | unverified | unverified | First launch after reboot pending |
| RTL boundary caret movement (P15, ≤8 ms median) | unverified | unverified | Physical caret capture pending |
| Cold navigation to first editable frame and idle/loaded memory | unverified | unverified | T92 owner run. No Surface Kit cold-load or memory budget is specified |
| Visual RTL caret and logical selection, IME, actual clipboard bytes | unverified | unverified | Real input across boundaries in both hosts pending |
| AX tree, VoiceOver order and owner spot check | unverified | unverified | AX permission and owner session pending |

Asset totals exclude shared harness files and notices. Monaco uses its standard ESM entry point with all contributed languages in the bundle while the test document is plaintext. CodeMirror uses view, commands, history and selection without a language extension. These numbers describe the spike builds. They leave open how far a narrower Monaco configuration could reduce its bundle. T92 also covers the 1 KB chat and diff render targets (P11 and P16). P17–P19 belong to the PTY and live-preview work. The harness's animation-frame data and model update data are diagnostic. Use the [T92 owner procedure](../../web/spikes/t34/README.md) to record visual presentation timestamps and apply the documented p95 cap.

## Candidate and dependency evidence

CodeMirror is the provisional choice because it has documented visual bidi movement and a smaller tested asset set. Its mixed-script behavior, selection, clipboard, composition and accessibility still need to pass the device tests. [CodeMirror bidi and cursor reference](https://codemirror.net/docs/ref/)

| Package version | Release source commit | Declared package license |
|---|---|---|
| @codemirror/commands 6.10.0 | `97194a642a26923fb8059efcb958d16f7da62905` (registry gitHead) | MIT |
| @codemirror/view 6.38.6 | `05e9b6633b03f857178b1dd7f97739cea7cffd2e` (registry gitHead) | MIT |
| monaco-editor v0.52.2 | `404545bded1df6ffa41ea0af4e8ddb219018c6c1` | MIT, with bundled third-party notices |
| esbuild v0.25.12 (build only) | `208f539945b145e7c9d6d844290f81c3fe5af320` | MIT |

The spike lockfile gives the exact npm tarball integrity for each pinned package. The build generates `THIRD-PARTY-NOTICES.txt` from installed license texts and retains Monaco's esbuild legal comments. Monaco's bundled DOMPurify 3.1.7 advertises Apache-2.0 or MPL-2.0. Use the Apache-2.0 option for any product adoption and complete the bundled-component review before shipping. [Monaco release](https://github.com/microsoft/monaco-editor/releases/tag/v0.52.2), [esbuild release](https://github.com/evanw/esbuild/releases/tag/v0.25.12)

## Native fallback if the device gate fails

On macOS, use an AppKit `NSTextView` configured with TextKit 2 inside a scroll view. Delegate visual navigation, caret affinity, selection, marked text and VoiceOver to the platform text system. Set an LTR base direction for code and diff paragraphs, align them left and let TextKit resolve embedded RTL runs. Apply direction and styling as presentation attributes. Put edits through the existing daemon command boundary and reconcile against its authoritative file state. Keep source offsets and UTF-8 serialization separate from the display model, preserving BOM and original line terminators. Use the same logical text for copying and for sending the daemon a user edit.

Use native attributed text for chat and review panes, with per-paragraph first-strong direction and presentation-only isolation for inserted values. Use a PTY-backed independent terminal surface with its own bidi audit. Use native text APIs on iPhone and evaluate the Safari editor independently for the browser. Run the same fixture, latency, memory and VoiceOver checks on the fallback before choosing it for production.

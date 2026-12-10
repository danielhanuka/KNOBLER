# Report T34

T34, branch `task-T34`, attempt 2 starting revision `971ff27a9e430ce95f6d1cd09a4749859198aa64`, Codex. Apple M3 Pro, 19,327,352,832 bytes RAM, macOS 27.2.1 build 26B131. Safari 27.2 (22625.2.8.11.9), Chrome 158.0.8127.108, Swift 6.4.2, Node v24.23.0, npm 11.21.3, Python 3.12.16.

## Acceptance

**ADR with sandbox-available measurements, a provisional Surface Kit decision, an editor choice and a native fallback design.** Pass for the phase 0 evidence deliverable. [ADR.md](ADR.md) records the lead's provisional go with CodeMirror 6 in WKWebView and the TextKit 2 fallback. The bundle, local asset delivery, license metadata and Swift host type check passed. The full SwiftPM build and browser rendering remain unverified under the recorded restrictions.

```text
$ cd web/spikes/t34
$ npm ci --workspaces=false --cache .npm-cache --no-audit --no-fund
added 15 packages in 845ms
$ npm run bundle --workspaces=false
dist/cm.js 271535 bytes, gzip 88420 bytes
dist/monaco.js.LEGAL.txt 11695 bytes, gzip 1370 bytes
dist/monaco.js 3883413 bytes, gzip 1002531 bytes
dist/codicon-37A3DWZT.ttf 80340 bytes, gzip 44424 bytes
dist/monaco.css 130514 bytes, gzip 20996 bytes
dist/editor.worker.js 264773 bytes, gzip 84166 bytes
$ node --check run.mjs
$ swiftc -typecheck -swift-version 6 -target arm64-apple-macosx14.0 Sources/SurfaceHost/main.swift
$ swift build
sandbox-exec: sandbox_apply: Operation not permitted
$ open -Ra Safari
zsh:2: operation not permitted: open
$ mkdir -p .build
$ chrome='/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
$ "$chrome" --headless --user-data-dir="$PWD/.build/chrome" --no-first-run --dump-dom --timeout=10000 'http://127.0.0.1:53509/?editor=cm' > .build/headless-cm.html
[70324:438293:1206/031530.168779:ERROR:chrome/browser/process_singleton_posix.cc:1046] Failed to create socket directory.
[70324:438293:1206/031530.169436:ERROR:chrome/app/chrome_main_delegate.cc:635] Failed to create a ProcessSingleton for your profile directory. This means that running multiple instances would start multiple browser processes rather than opening a new window in the existing process. Aborting now to avoid profile corruption.
$ python3 serve.py --port 0
http://127.0.0.1:53509/
$ for asset in '?editor=cm' '?editor=monaco' run.mjs cm.js monaco.js monaco.css editor.worker.js codicon-37A3DWZT.ttf fixtures.json THIRD-PARTY-NOTICES.txt; do
>   curl -fsS -o /dev/null -w "%{http_code} %{size_download} %{content_type} $asset\n" "http://127.0.0.1:53509/$asset" || exit 1
> done
200 1270 text/html ?editor=cm
200 1270 text/html ?editor=monaco
200 6485 text/javascript run.mjs
200 271535 text/javascript cm.js
200 3883413 text/javascript monaco.js
200 130514 text/css monaco.css
200 264773 text/javascript editor.worker.js
200 80340 font/ttf codicon-37A3DWZT.ttf
200 1879 application/json fixtures.json
200 78188 text/plain THIRD-PARTY-NOTICES.txt
$ node -e 'for (const [path, pkg] of Object.entries(require("./package-lock.json").packages)) if (path && !pkg.dev) console.log(path, require("./"+path+"/package.json").license)'
node_modules/@codemirror/commands MIT
node_modules/@codemirror/language MIT
node_modules/@codemirror/state MIT
node_modules/@codemirror/streamparser MIT
node_modules/@codemirror/view MIT
node_modules/@lezer/common MIT
node_modules/@lezer/highlight MIT
node_modules/@lezer/lr MIT
node_modules/@marijn/find-cluster-break MIT
node_modules/crelt MIT
node_modules/monaco-editor MIT
node_modules/style-mod MIT
node_modules/w3c-keyname MIT
```

Type check and syntax check exited 0 without output. SwiftPM exited 1 and Chrome exited 21 before navigation. Chrome also logged `Operation not permitted (1)` when opening the Crashpad settings. Monaco headless is unverified with the same browser startup restriction. The generated notices include Monaco's bundled third-party notices.

**Interactive measurement procedure with targets and T92 baseline handoff.** Pass for procedure and target documentation. Run the [T92 owner baseline procedure](../../web/spikes/t34/README.md) in each host/editor. All interactive measurements are unverified. See the ADR for the measurement matrix.

**MAC-02. Edit a mixed Hebrew/English file with correct RTL cursor, selection and clipboard bytes.** Unverified. Follow the real-project-file steps in `web/spikes/t34/README.md` for both editors in both hosts. No device output.

**HEB-02. Shared fixture corpus renders identically on Mac, web and iPhone and copied bytes round-trip.** Unverified. The phase 0 fixture set has all 16 entries from the documented minimum, with visual descriptions and UTF-8 hashes. Device steps and expected comparisons are in the README. No device output.

**HEB-03. Audit checklist passes on each client with device evidence.** Unverified. No AX tree, VoiceOver spot check, composition, keyboard-only test, text scaling, light/dark contrast, or fixture screenshots were collected. The spike has no normalized search or KCP errors. Those audit items need the corresponding client surfaces. Run `swift ax-dump.swift PID` against the focused synthetic fixture window in a trusted owner terminal and follow the VoiceOver and appearance steps in the README.

**PERF-01. Targets measured warm and cold, median and p95, with misses recorded and CI smoke guards.** Unverified. The target Mac produced the asset sizes above. Cold load, memory and physical presentation metrics are pending. The README gives the three-run protocol, P11 and P13–P16 thresholds and the p95 cap. Cold navigation and editor memory have no numeric targets in the specification. No iPhone or CI performance result was collected for this spike.

## Fixture hashes

See `fixtures.sha256` for the manifest and each fixture's logical UTF-8 content.

## Files

- `web/spikes/t34/Package.swift` and `Sources/SurfaceHost/main.swift` define the AppKit/WKWebView host.
- `web/spikes/t34/index.html` is the shared browser page.
- `web/spikes/t34/run.mjs` provides fixture rendering, local read-only file input, clipboard and timing probes.
- `web/spikes/t34/cm.mjs` and `monaco.mjs` adapt the two editors.
- `web/spikes/t34/fixtures.json` contains the phase 0 minimum Hebrew corpus.
- `web/spikes/t34/ax-dump.swift` dumps a focused synthetic test window's accessibility tree.
- `web/spikes/t34/package.json` and `package-lock.json` pin the JS dependencies.
- `web/spikes/t34/bundle.mjs` bundles and measures the assets and generates notices.
- `web/spikes/t34/serve.py` exposes the built assets on loopback.
- `web/spikes/t34/.gitignore` excludes generated build files and caches.
- `web/spikes/t34/README.md` records repeatable device steps.
- `evidence/T34/ADR.md`, `CHECKPOINT.md`, `REPORT.md` and `fixtures.sha256` record the state and evidence.

## Requests and next action

At T92, run the README procedure in the owner session and attach the fixture, AX, VoiceOver, input, display and RSS results to the baseline. Revisit the provisional decision if those results refute it. No change outside T34 paths requested. The sandbox permission failures are recorded above for independent review.

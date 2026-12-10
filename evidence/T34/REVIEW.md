# Review T34 (reviewer, attempt 2)

Acceptance as revised by D-09 (6 Dec 2026): ADR with every sandbox-allowed measurement, provisional go/no-go, chosen editor, native fallback; interactive measurements written as an owner procedure, marked `unverified`, taken at T92.

## Reruns
- `python3 scripts/plan.py scope T34` -> `20 files changed, 0 out of scope`.
- CHECKS.txt: `sh scripts/ci.sh --fast` exit 0.
- `node --check run.mjs` -> ok.
- Bundle sizes (`ls -l dist`): cm.js 271,535 B; monaco.js 3,883,413 + monaco.css 130,514 + codicon ttf 80,340 + editor.worker.js 264,773 = 4,359,040 B. Matches the ADR table. Gzip: my Python gzip gives 88,138 B for cm.js (ADR 88,420, a different compressor level). Monaco is about 1.15 MB in the ADR; mine sums to about 1.14 MB. Consistent.
- `shasum -a 256 fixtures.json` -> 0a1eb270...d184d0f, matches fixtures.sha256.
- `swiftc -typecheck -swift-version 6 -target arm64-apple-macosx14.0 Sources/SurfaceHost/main.swift` -> exit 0, no diagnostics (host type-checks).
- `swift build` -> `sandbox-exec: sandbox_apply: Operation not permitted` (manifest sandbox). Same denial as the implementer's, so the host build is limited by the sandbox, and the ADR says so.
- `python3 serve.py --port 0` starts and prints a loopback URL.
- Hardware claim: `sysctl` shows Apple M3 Pro, macOS 27.2.1. Matches the ADR.
- README T92 procedure lists P13 (<=16 ms median), P14 (<=50 ms p95), P15 (<=8 ms median) and P11/P16, as in the ADR.

## Adversarial checks
- Grepped the ADR for latency, caret, IME, clipboard, VoiceOver, cold-load and memory numbers: all `unverified`, none invented. Only reproducible size figures are reported.
- Compared the licence table against the task rules: MIT only for the packages. Monaco's bundled DOMPurify is dual Apache-2.0 or MPL-2.0, and the ADR says to take the Apache-2.0 option and review the bundle before shipping. Acceptable for a spike.
- Tried to refute the provisional go (D-09: "unless a measurement refutes it"). No measurement exists that does, and the bundle sizes favour CodeMirror.

## Defects
- None blocking. Minor: the gzip figures differ by under 1% from my recomputation (compressor level). Safari and headless browser rendering could not be run here, which the ADR and REPORT disclose.

## Residual (owner, T92)
MAC-02, HEB-02, HEB-03 and PERF-01 are only provisionally covered. Keystroke latency, RTL caret, IME, clipboard bytes, VoiceOver, cold load and memory still need the README procedure at the T92 baseline.

VERDICT: PASS

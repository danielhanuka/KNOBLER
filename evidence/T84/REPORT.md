# Report T84

1. **Task, branch, base, tool and model**
   - T84, branch `task-T84`.
   - Attempt 7 base revision: `81a0dc60b13045bb2879f77948733706ade774a4` (`T84: review FAIL`). The two blocking defects in `evidence/T84/REVIEW.md` are addressed without discarding the prior implementation.
   - OpenCode / Kimi K3.1 Pro (`opencode-go/kimi-k3.1-pro`), implementer.

2. **Environment actually used**
   - Darwin `27.2.0`, arm64 (Apple Silicon).
   - Node `v24.23.0`, npm `11.21.3`.
   - Python `3.12.16`.
   - cargo/rustc `1.100.1` (used only by the repository-wide CI command and its targeted performance-test rerun).

3. **Acceptance**

   ### Clause: headless snapshot tests render the three depths on the Hebrew corpus; the host-browser check is accepted in T85 and T86
   - Exact command:
     ```sh
     node --check web/surface/academy/academy.js && node web/surface/academy/test/academy.mjs
     ```
   - Verbatim output (syntax check is silent and exited 0):
     ```text
     academy: 22 fixtures x 3 depths ok
     ```
   - The test renders and compares 66 committed snapshots (22 fixtures × beginner/practical/advanced). For every fixture and depth it checks the cited event and surface, actual event ID/text citation, Hebrew depth wording, copy registry contents, absence of bidi controls and remote nodes, tab state, and cleanup. It now also checks FSI `dir="auto"` in lesson bodies while cited-event technical isolates and concept IDs remain `dir="ltr"`.
   - Regressions from the failed review are in the same test: explicit LRI/RLI/FSI direction; newline, carriage-return and tab inside isolate spans; logical copy preservation; and bidi-control removal from `data-event-id`.
   - Snapshot direction audit command parsed the committed JSON and reported:
     ```text
     {"fixtures":22,"depths":66,"isolateDirections":{"auto":132,"ltr":114}}
     ```
     The 132 auto isolates are the event ID and quoted event at each of 66 depths. Explicit RLI/LRI behavior is covered by the dedicated regression rather than corpus snapshots.
   - Result: **pass** for the headless acceptance. Host-browser rendering and interaction are **unverified here by design**, deferred to T85/T86.

   ### Requirement ACA-01: Any event offers beginner, practical and advanced explanations citing the actual event
   - Exact command: `node web/surface/academy/test/academy.mjs`
   - Verbatim output:
     ```text
     academy: 22 fixtures x 3 depths ok
     ```
   - `lessonFor` creates command, error, diff and decision-shaped lessons from each real corpus event. Assertions require all three depths to cite that event's ID and text. The explain-this block asserts one `academy.explain` KCP message with the original event ID, including `op_id`, project/revision and `force` fields. Tab click and all depth transitions are exercised.
   - Result: **pass** for the headless Surface Kit module. Fixtures mimic T83 `Lesson::generate`; execution against a live Rust engine and host browser remains unverified.

   ### Review-defect adversarial rerun
   - An inline Node ESM probe mounted the exact direction and CR/LF/tab cases from `REVIEW.md` and inspected the resulting DOM/copy registrations.
   - Verbatim output:
     ```text
     FSI Hebrew: dir=auto, text=42 בדיקות הושלמו.
     RLI Hebrew: dir=rtl, text=שלום עולם
     LRI English: dir=ltr, text=Status 42
     newline: rendered; copy="הסבר: שורה 1\nשורה 2"
     tab: rendered; copy="הסבר: שורה 1\tשורה 2"
     carriage return: rendered; copy="הסבר: שורה 1\rשורה 2"
     event id attribute: evt-safe
     ```
   - Result: **pass**; neither former `RangeError` reproduction throws.

   ### Existing Surface Kit regression suite
   - Exact command: `npm --prefix web/surface test`
   - Verbatim deciding output (exit 0):
     ```text
     headless snapshots: 21 corpus fixtures, markdown CRLF, partial copy, 9 Hebrew errors; copy bytes match; bundle /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T84/knobler-surface
     KCP mock: 6 emitted commands accepted
     T51: editor bytes, Mermaid, review grouping, gate links and KCP decisions pass
     ```
   - Result: **pass**. The package script does not yet invoke the Academy test; the direct Academy command above is therefore authoritative for T84.

   ### Scope and whitespace
   - Exact command: `python3 scripts/plan.py scope T84 && git diff --check`
   - Verbatim output (`git diff --check` is silent and exited 0):
     ```text
     7 files changed, 0 out of scope
     ```
   - Result: **pass**.

   ### Repository-wide fast CI (additional, not the T84 acceptance command)
   - Exact command: `sh scripts/ci.sh --fast`
   - Verbatim deciding output:
     ```text
     P37 1 MiB secret egress scan (debug): samples_ms=[51.74, 126.10, 178.01] median_ms=126.10 max_ms=178.01 target_ms=20.00 findings=5
     debug 1 MiB scan regressed: median 126.10 ms > 100 ms
     ci: ok   web test (6s)
     100 tasks (62 done), 103 requirements, 17 agents, 0 errors
     ci: ok   plan validate (0s)
     ci: ok   libintl scan (REL-06) (3s)
     ci: ok   libintl scan selftest (3s)
     ci: FAIL in 237s (--fast)
     ```
   - Exact targeted rerun:
     ```sh
     cargo test -p knobler-policy --test redact_acceptance one_megabyte_scan_meets_p37_performance_target -- --exact
     ```
   - Verbatim deciding output:
     ```text
     P37 1 MiB secret egress scan (debug): samples_ms=[73.04, 133.85, 140.00] median_ms=133.85 max_ms=140.00 target_ms=20.00 findings=5
     debug 1 MiB scan regressed: median 133.85 ms > 100 ms
     test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out
     ```
   - Result: **fail in unchanged, out-of-scope `knobler-policy` code**. No Rust files were changed. All web, plan-validation and libintl stages shown above passed; the prior supervisor-provided `CHECKS.txt` separately records `CHECKS: PASS` from its earlier run.

   ### Hebrew UX audit — Academy cited event, lesson depths and explain-this
   Headless environment for passes below: Darwin 27.2.0 arm64, Node 24.23.0, Surface Kit test DOM. The corpus IDs are `plain`, `niqqud`, `cantillation`, `final-letters`, `prefixes`, `path`, `url`, `version`, `model`, `command`, `english-first`, `digit-first`, `nested`, `bullet-list`, `numbered-list`, `table`, `code`, `diff`, `terminal`, `identifier`, `emoji`, `date-currency`.

   | Checklist item | Fixture ID / surface | Result | Evidence / device status |
   |---|---|---|---|
   | Rendering of every fixture | All 22; cited event plus all three depths | **Pass (headless)** | `academy.snap.json`, 66 snapshots; no device screenshot required by this headless clause |
   | Per-block direction and inserted-value isolation | All 22; explicit FSI/RLI/LRI regression | **Pass (headless attributes); visual order unverified** | FSI auto, RLI rtl, LRI ltr; actual host glyph order deferred to T85/T86 |
   | Copy/paste byte check and no rendering aids in content | All 22 cited events; CR/LF/tab depth cases | **Pass (headless logical copy); system clipboard unverified** | Registry logical strings match fixture/source text; host clipboard T85/T86 |
   | Caret and selection across direction boundaries | `path`, `command`, `english-first`, `digit-first` | **Unverified (needs host browser)** | T85/T86; no recording |
   | Search hits for niqqud and prefix variants | `niqqud`, `cantillation`, `prefixes` | **N/A to this module** | Academy has no search control; no search behavior claimed |
   | Keyboard-only path with Hebrew layout | Depth tabs | **Unverified (needs host browser)** | Headless tab click/selection passes; Hebrew hardware-layout path T85/T86 |
   | VoiceOver order | All representative mixed-direction fixtures | **Unverified (needs host/browser accessibility)** | T85/T86; no recording |
   | Largest Dynamic Type | Academy lesson surface | **Unverified (needs host browser)** | T85/T86; no screenshot |
   | Dark-mode contrast | Academy lesson surface | **Unverified (needs host browser and T96 styles)** | T85/T86/T96; no screenshot |
   | Hebrew text for KCP errors | Shared Surface Kit error rendering; explain-this | **Pass for existing headless catalog; Academy host integration unverified** | Existing suite reports 9 Hebrew errors; no new Academy error string introduced |

4. **Fixture and snapshot hashes (SHA-256)**
   - `fixtures/hebrew/corpus.json`: `d27e0f14cf0dab9239d1970f6d13823ab8bdfa0af009ef764eef33dec5deade3`
   - `web/surface/academy/test/academy.snap.json`: `51cc99aa755b7bde1db197a3ced0c0576a0ba6315805eaf48e9ad37c8c8ffd1d`

5. **Files added or changed in attempt 7**
   - `web/surface/academy/academy.js` — preserve per-control isolate direction, avoid cross-block isolate crashes, and sanitize the event-ID attribute.
   - `web/surface/academy/test/academy.mjs` — direction, CR/LF/tab, copy and event-ID regressions; corrected corpus direction assertions.
   - `web/surface/academy/test/academy.snap.json` — regenerated 66 snapshots with FSI `dir="auto"` in lesson bodies.
   - `evidence/T84/CHECKPOINT.md` — resumable attempt-7 status and verification.
   - `evidence/T84/REPORT.md` — this final report.

6. **Requests**
   - No new contract or write-scope request was needed for these fixes, and no `Operation not permitted` event occurred.
   - Previously identified integration work remains outside T84 and tracked by T96 per the review: bundle Academy, export `mountLesson`/`explainThis`, add Academy styles, and invoke `academy/test/academy.mjs` from the Surface package test script.
   - The previous review also identifies adding the `academy.*` command family to the frozen KCP schema as a contract-level follow-up; no contract file was changed here.
   - The owning task for `crates/knobler-policy` should investigate the reproducible P37 debug-scan threshold failure quoted above; T84 cannot edit that crate.
   - `MEMORY: Surface Kit renderBlock creates technical isolates as LTR and rejects ranges spanning CR/LF/tab; consumers carrying LRI/RLI/FSI semantics must restore direction after rendering and omit or split cross-block ranges while retaining logical copy bytes.`

7. **Open risks and next action**
   - Host-browser visual order, clipboard, Hebrew keyboard, VoiceOver, Dynamic Type and contrast remain unverified until T85/T86, as the acceptance specifies.
   - Live daemon-generated lesson integration and T96 bundling/wiring remain outside this headless module check.
   - The out-of-scope P37 performance failure can make a full fast-CI rerun red despite green T84 acceptance.
   - Next action: independent reviewer should rerun `node web/surface/academy/test/academy.mjs`, the explicit direction/CR/LF/tab regressions it contains, `npm --prefix web/surface test`, and `python3 scripts/plan.py scope T84`, then record a verdict in `REVIEW.md`.

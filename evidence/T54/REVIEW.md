# Review T54 — claude-api-sonnet (implementer: Grok 4.7)

## 1. Rebuild at cd14180
- `swift build --package-path apps/mac` -> `Build complete!`
- `swift test --package-path apps/mac` -> 6 tests in 3 suites passed. None of them touch `Features/Workspace`; the workspace code is covered only by the harness below.
- Harness compiled fresh with the implementer's `swiftc` lines into `/tmp/t54r-swiftc`.
- `evidence/T54/CHECKS.txt`: `CHECKS: PASS` (`ci.sh --fast`).

## 2. Accept clauses, rerun by me
Command: `DYLD_LIBRARY_PATH=/tmp/t54r-swiftc /tmp/t54r-swiftc/T54Harness`, exit 0. Output matches `acceptance.log` (new scratch dir). Key lines:
- `CLAUSE PASS: explore a real repo` — `root edit,f.txt,lib.txt,marker.txt,notes edit מעורב.txt`: pass
- `CLAUSE PASS: palette find-in-project` `marker.txt:1:0 סימן ייחודי T54`; `go-to-definition` `lib.txt:0:5 lexical`; `stage hunk` `before 2 staged 1 unstaged 1`: pass
- `CLAUSE PASS: edit a mixed Hebrew and English file` `caret 13 selection abc שלום copy true gap invalid`: pass (WKWebView probe plus on-disk byte comparison)
- `CLAUSE PASS: review an agent diff and return the rejection` `groups s1,s2 worker החזירו את הברכה לפונקציה, not a literal daemon policy_denied`: pass
- `CLAUSE PASS: language diagnostics` (clangd), `Hebrew chrome has no bidi controls` (34 strings): pass
- `RESULT pass`

I read the review clause code. The diff comes from a real `git diff` in a temp repo, the hunk-to-step mapping and gate output are supplied by the harness (the daemon has no such data), the gate text is read back from the model and from the Surface Kit panel, and the rejection command is built by clicking in the web panel. The worker is an external python process reading the inbox file. The product code computes these results. I found no constant verdicts or hardcoded fixture names in product code.

Caveat: the rejection reaches the worker through a local inbox file. The real daemon answers `policy_denied` to `step.review_decide`, which is not in `docs/CONTRACTS.md`. This is disclosed in REPORT Requests.

## 3. Scope
`python3 scripts/plan.py scope T54` -> `15 files changed, 0 out of scope`

## 4. Adversarial probe (mine)
Built a probe against `WorkspacePaths` with a symlink `root/link -> /tmp/t54p/outside`:
- `read(relative: "link/s.txt")` -> returned `SECRET` from outside the root.
- `write(relative: "link/w.txt")` -> created the file outside the root (`WRITE ESCAPED true`).
The `..` and absolute-path cases are refused as claimed. Probe files removed.

## 5. Defects
- `apps/mac/Features/Workspace/WorkspaceFiles.swift:30-66` (`WorkspacePaths.resolve`): confinement is lexical only, so a symlink inside the project root lets read and save reach outside it. This contradicts the harness clause "paths stay inside the opened root". It does not affect any `Accept:` clause. Fix: compare `resolvingSymlinksInPath()` of the target (or of its parent for new files) against the resolved root. Not a FAIL reason for this task, but it should be fixed before G4.

## Open at requirement level
- `WorkspaceFeatureModule.install(into:)` is not yet called from the shipping app registry (outside T54 paths), so the running app still shows the planned slot.
- The daemon has no file-body method and does not accept `step.review_decide`. Saves are local and the rejection is delivered by inbox file. A contract addition is needed for real worker delivery.
- System NSPasteboard, VoiceOver, Dynamic Type and dark mode: unverified.
- `WorkspaceAcceptance.swift` ships inside the product target.

VERDICT: PASS

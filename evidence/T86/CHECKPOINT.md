# Checkpoint T86 — 2026-12-10 — Claude Code, Sonnet 5.5
## Done
- Engine, copy and store ported from the Mac Academy (`AcademyEngine.swift` byte-identical, see parity-diff.txt) into `apps/ios/Features/Academy/`.
- Progress sync: `AcademySync.swift` (operation journal, `AcademyProgressSource`, `AcademyStore.sync`).
- Native Hebrew RTL view `AcademyPhoneView.swift`; acceptance `AcademyAcceptance.swift` (6 clauses pass, `acceptance-output.txt`).
## Next
- Lead: run the commands under Requests in REPORT.md outside the sandbox.
## Decisions
- Mac wins nothing silently: phone work is replayed on the Mac snapshot, so both converge.
- No Surface Kit WKWebView on the phone (no bundle in the iOS target); native view, requested as follow-up.
## Open questions / blockers
- none
## How to verify what is done
- see REPORT.md section 3

## Attempt 2 (usage limit reached mid-session)
- CHECKS.txt FAIL is not caused by T86: `cargo test -p knobler-learn --test intel` (test `pinned_upstream_change_is_detected_evaluated_and_reported_in_hebrew`, crates/knobler-learn/tests/intel.rs:204) fails inside `sh scripts/ci.sh --fast` with `PinFault status` from the local HTTP test server. Run alone it passed 3 of 3. Failed again in the full ci run. Likely load or port contention. T86 touches only apps/ios/Features/Academy and evidence/T86 (scope: 11 files, 0 out of scope).
- `swift test --package-path apps/ios` still blocked here: `sandbox-exec: sandbox_apply: Operation not permitted` (manifest compile).
- No Academy code changed in attempt 2. Branch is up to date with main.
## Next
- Lead: rerun `sh scripts/ci.sh --fast` outside the sandbox, or fix/quarantine the flaky intel test (owner task T90 area). Then rerun review of T86.
- Open risk: push of phone ops must be idempotent on the Mac side (a lost response would re-send ops and double-count evidence); put an op/batch id in the `academy.apply` contract.

## Review attempt 4 (Claude Code, Opus 5.5)
- Rebuilt KnoblerKit + Academy with swiftc; acceptance probe output identical to acceptance-output.txt (sha256 6272438…c1ab).
- Adversarial probe vs the real Mac Academy module: same actions -> byte-identical progress; Mac reads phone file. Lost-response retry double-counts (non-blocking; no transport yet).
- iOS typecheck OK; scope 11 files, 0 out of scope; `swift build` blocked (sandbox_apply). REVIEW.md written.

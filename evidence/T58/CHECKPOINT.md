# Checkpoint T58 — 2026-12-09 — reviewer DeepSeek V4 Pro (deepseek-v4-pro)

## Done
- Orient + read brief, `evidence/T58/CHECKS.txt` (supervisor `CHECKS: PASS`), prior `REVIEW.md` (attempt 1, FAIL, 10 defects), implementer attempt-5 `REPORT.md` / `CHECKPOINT.md` / `acceptance.log`.
- Rebuilt from `task-T58` @ `de5fc74145fce2f96f1a691fa52a02d2eddce650`:
  - `swiftc` KnoblerKit → exit 0 (clean)
  - `swiftc` KnoblerMac (all `apps/mac/Features/*.swift` incl. Specs + Voice) → exit 0 (clean; previously 17+2 errors)
  - `swiftc` Knobler app typecheck (`apps/mac/App`) → exit 0
  - `swiftc` T58Harness + run → exit 0, `T58 harness RESULT pass`
- `swift build --package-path apps/mac` still fails inside the seatbelt with `sandbox-exec: sandbox_apply: Operation not permitted` (manifest compile), consistent with the report; worked around via direct `swiftc`.
- Reran every `Accept:` clause via `T58Harness` (Specs MAC-09 + Voice MAC-10): all pass.
- Wrote independent adversarial probe `evidence/T58/review-probe.swift` (public API only, no reuse of implementer acceptance code) — compiled + ran, `REVIEW PROBE RESULT: pass` (P1–P10).
- Static RTL/bidi scan of `apps/mac/Features/{Specs,Voice}`: 0 literal bidi controls, 0 hard-coded `.left`/`.right` layout calls.
- Scope: `python3 scripts/plan.py scope T58` → `22 files changed, 0 out of scope`.

## Next
- Write `evidence/T58/REVIEW.md` with `VERDICT: PASS` (or FAIL/BLOCKED if a defect shows up).

## Decisions
- `VoiceCopy` / `SpecsCopy` / `VoiceFailure` / `SpecsFailure` are `internal`, so an out-of-module reviewer probe cannot reference them; my probe uses only the public API (`lastErrorHebrew`, `statusHebrew` containing the stale Hebrew text, `heldRevisionCount`, `editor.changes`, etc.).
- Kept my probe compiled as a separate `@main` binary linked against the built `KnoblerMac`/`KnoblerKit` dylibs (independent of `SpecsAcceptance`/`VoiceAcceptance`).

## Open questions / blockers
- None inside T58 review scope. `swift build`/`swift test` under SwiftPM and live `he-IL` microphone capture require running outside the seatbelt (lead).

## How to verify what is done
- `DYLD_LIBRARY_PATH=/tmp/t58-review-swiftc /tmp/t58-review-swiftc/T58Harness` -> `T58 harness RESULT pass`
- `DYLD_LIBRARY_PATH=/tmp/t58-review-swiftc /tmp/t58-review-swiftc/ReviewProbe` -> `REVIEW PROBE RESULT: pass`

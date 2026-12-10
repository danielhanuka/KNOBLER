# Checkpoint T30 — 2026-12-09 02:59 IST — DeepSeek V4 Pro (reviewer)

## Done
- Independent rebuild from `task-T30` @ `d852534` into `evidence/T30/review/`: direct `swiftc` (SwiftPM denied by sandbox at manifest compile, reproduced). KIT/MAC/HARNESS build exit 0; App, tests, and integration-probe typecheck exit 0.
- Harness rerun: all local clauses PASS; live SMAppService clause UNVERIFIED; `RESULT pass`.
- Accept clauses assessed: logout/login one-instance + reconnect = BLOCKED/unverified; System Settings honesty = model pass / live unverified; CORE-11 power = model pass / live unverified; REL-01 = unverified.
- Adversarial probe: no production call to `ServiceFeatureModule.install`/`ServiceIntegration.startIfNeeded`/`ServiceEndpoint.resolve`; "service" absent from `defaultRegistry()`; no plist/daemon embedding in `project.yml`/`Package.swift`; `connectIfConfigured` has no daemon-socket fallback. Feature is dead code in the shipped app.
- Scope: `plan.py scope T30` -> 63 files changed, 0 out of scope. `git diff --check` clean.
- Live probes: `launchctl` denied (exit 127), no `knoblerd` process, no `/Applications/Knobler.app`.

## Next
- Supervisor reads `evidence/T30/REVIEW.md` (`VERDICT: BLOCKED`). Lead/owner must apply the out-of-scope production wiring (implementer REPORT §6) and run §7 outside the sandbox, then re-review.

## Decisions
- Verdict BLOCKED, not FAIL: the missing integration lives in files outside T30's paths (`apps/mac/App`, `Features/Shell`, `Features/Registry`, `project.yml`) and the live acceptance needs the owner's logout/login + System Settings session. The within-scope Service code itself is correct and compiles.
- Recorded three defects: D1 blocking out-of-scope wiring; D2 note (`shouldAutostart` hard-codes process name "Knobler"); D3 note (`connectIfConfigured` no socket fallback).

## Open questions / blockers
- Requires lead to widen scope or apply REPORT §6 and run §7 outside the sandbox.

## How to verify what is done
- `python3 scripts/plan.py scope T30` -> 0 out of scope.
- `rg -n 'ServiceFeatureModule\.install|ServiceIntegration\.startIfNeeded|ServiceEndpoint\.resolve' apps/mac -g '*.swift'` -> only the self-test hit, proving the production wiring is still absent.

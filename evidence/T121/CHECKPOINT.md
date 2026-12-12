# Checkpoint T121 — 2026-12-10 — Claude Code, claude-sonnet-5-5
## Done
- (1) auto reconnect: `PhoneRuntime.sceneBecameActive/networkPathReturned/reconnectIfNeeded`, `ReconnectPolicy`, `PhoneNetworkMonitor`, scene hook in `PhoneRootView`; manual button kept.
- (2) pairing form: `PhonePairingForm`, project field first, Hebrew missing notice, command only with typed id.
- (3) title: inline title + opaque bar on all tabs (`phoneNavigationBar()`), device check pending.
- Tests: `apps/ios/Tests/KnoblerIOSTests/Phone/PhoneReconnectTests.swift`; 23/23 pass via `evidence/T121/run-tests.sh`.
## Next
- Lead runs the commands in REPORT.md outside the sandbox and checks the title on the phone.
## Decisions
- Reconnect only for a paired phone or a configured endpoint; permanent failures (revoked, trust expired, no keys) stop retries until the manual control or a new pairing.
## Open questions / blockers
- none
## How to verify what is done
- `bash evidence/T121/run-tests.sh` -> `Test run with 23 tests in 6 suites passed`

# Checkpoint T121 (review) — 2026-12-10 — Claude Code, claude-opus-5-5 (reviewer)
## Done
- Reran `evidence/T121/run-tests.sh`: 23/23 pass, iPhone SDK type-check ok. Mutation probes done (scene hook, revoke guard). Scope checked by hand.
## Next
- none; REVIEW.md written.
## How to verify what is done
- `bash evidence/T121/run-tests.sh` -> `Test run with 23 tests in 6 suites passed`

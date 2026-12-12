# Checkpoint T78 — 2026-12-10 — Claude Code, claude-sonnet-5-5
## Done
- Phone-side signing: `apps/ios/Features/Approve/ApprovalSigning.swift` (byte layout of `approval_bytes`, signer, key-loss handling), `BiometricGate.swift` (Face ID/Touch ID only, no passcode fallback; `BiometricDeviceKeyStore` with `.biometryCurrentSet`), `PhoneApproval.swift` (Hebrew copy, `plan.approve` payload with signature), `ApproveButton.swift`.
- Tests against the real Rust verifier: `evidence/T78/tests/ApprovalTests.swift` + `interop/` harness; `run-tests.sh` -> 6 tests pass (`test-output.txt`).
## Next
- Lead applies the outside-path changes listed in REPORT.md section 6 (daemon verification in `crates/knoblerd/src/rpc/phone.rs`; wiring in `apps/ios/Features/Phone`, `App/`, `Support/Info.plist`), then the device run.
## Decisions
- Signature travels as extra `plan.approve` payload fields (`se_device_id`, `se_expires_at`, `se_signature`); no schema change, the current daemon ignores them.
- Lost key destroys the pairing (`forget()`); a transient key error does not.
## Open questions / blockers
- Daemon does not verify approvals yet and the Phone UI does not call `PhoneApprover` (both outside T78 paths).
## How to verify what is done
- `TMPDIR=<writable dir> evidence/T78/run-tests.sh` -> `Test run with 6 tests in 1 suite passed`

# Checkpoint T78 (review) — 2026-12-10 — Claude Code, claude-opus-5-5 (reviewer)
## Done
- Reran `evidence/T78/run-tests.sh` at c432762: 6/6 pass (all three Accept clauses on host).
- Mutations in a scratch copy: removing the gate call and removing `pairing.forget()` each fail the matching test.
- Probes: fresh re-signature of the same message -> ERR Replayed; unknown device -> ERR UnknownDevice; 1-year expiry -> OK (verifier has no cap, T28 side).
## Next
- Write REVIEW.md (done when this file is followed by REVIEW.md).
## Open questions / blockers
- Daemon does not call verify_approval for phone `plan.approve`; UI not wired (outside T78 paths).

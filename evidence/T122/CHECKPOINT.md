# Checkpoint T122 — 2026-12-10 — Claude Code, Opus 5.5 (attempt 4)
## Done
- (1) device id provenance: rpc.rs `WorkflowState::record` + rpc/phone.rs; test `events_caused_by_a_phone_carry_its_device_id_and_local_ones_none` (crates/kn/tests/phone.rs) passes.
- (2) `--lan IFACE:PORT`: lib.rs `LanSpec`/`rebind`, lan.rs `maintain`; tests `an_interface_form_listener_on_lo0_accepts_a_pairing` and lib unit `the_listener_follows_the_interface_when_the_mac_moves` pass. Doctor: service_lan.rs `an_approved_address_that_is_not_up_yet_keeps_the_service_running_but_doctor_fails` expects ✗ and exit 1.
- (3) PATH filter: lib.rs `clean_path`; unit test `the_captured_path_drops_session_only_directories_and_duplicates`.
## Next
- Done; REPORT.md written. Await review.
## Decisions
- Phone cannot call `approval.answer` today (`phone_method`); the generic `record` mechanism covers it if added; not widened.
- Test does the Mac approve before any STOP: STOP halts the project and refuses later approves.
## Open questions / blockers
- The phone app keeps the address it paired with; follow-up needed for it to learn a new one.
## How to verify what is done
- `CARGO_TARGET_DIR=<outside> cargo test -p knoblerd -p kn` -> all pass

## Review (sonnet) — all five Accept clauses rerun, pass; REVIEW.md written.

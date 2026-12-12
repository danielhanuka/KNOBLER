# Review T122 — Claude Sonnet 5.5 (implementer: claude:opus)
1. Rebuilt from task-T122 at 9b71fdb: `cargo build -p knoblerd -p kn` ok (CARGO_TARGET_DIR outside worktree). CHECKS.txt: PASS.
   Note: my first run of `kn` tests failed only because the daemon binary was not built ("build the daemon first"); after the build all pass.
2. Accept clauses, rerun by me:
   - Provenance (TLS device id on plan.approved/run.stopped, none via Unix socket): `cargo test -p kn --test phone` -> 7 passed, incl. `events_caused_by_a_phone_carry_its_device_id_and_local_ones_none`, `two_devices_approving_one_revision_yield_one_dispatch`, `phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke`. pass
   - lo0 interface-form listener: `an_interface_form_listener_on_lo0_accepts_a_pairing` ok. pass
   - Re-resolution with injected interface list: `cargo test -p knoblerd --lib` -> 19 passed, incl. `the_listener_follows_the_interface_when_the_mac_moves`. pass
   - PATH filter: `the_captured_path_drops_session_only_directories_and_duplicates`, `login_shell_path_keeps_only_existing_absolute_directories` ok. pass
   - `kn doctor` exit 1 for a configured listener on no interface: `cargo test -p kn --test service_lan` -> 7 passed incl. `an_approved_address_that_is_not_up_yet_keeps_the_service_running_but_doctor_fails` (asserts code 1; Hebrew fault text with next step printed). pass
   - Whole `cargo test -p knoblerd` all ok; clippy shows warnings only, no errors.
3. Scope: `python3 scripts/plan.py scope T122` -> `12 files changed, 0 out of scope`.
4. Adversarial: read the code path. `WorkflowState::record` (rpc.rs:2008) is the only `store.append` caller; it strips any client-sent `device_id` and adds one only while `phone_message` has set `self.device` (rpc/phone.rs:474), reset after `handle`. So a local client forging `device_id` gets none, and a stale device cannot leak into a later local command. The forged-id case is exercised by the test (per report). Additive payload field is accepted by the schema (payload is a free object), so no contract change was needed.
5. Defects: none blocking. Minor: `self.device` is reset without a drop guard (a panic in `handle` would leave it set, but the single-threaded handler would be dead anyway). Open at requirement level: the iPhone app must learn the new address when an interface listener moves (follow-up for apps/ios); rebind lag up to 5 s.
VERDICT: PASS

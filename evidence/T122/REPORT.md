# Report T122

1. Task T122, branch `task-T122`, base revision `0faa4d1` (attempt 4; attempts 1-3 left the implementation, this one finished tests, fixed the failing check and wrote evidence). Tool: Claude Code, model Claude Opus 5.5.
2. Environment: Apple Silicon (arm64), macOS 27.2.1, rustc 1.100.1, cargo 1.100.1. `CARGO_TARGET_DIR` outside the worktree.
3. Acceptance (verbatim output in `evidence/T122/test-output.txt`)

   - **An integration test pairs a test peer over the TLS listener, approves and stops through it and finds that device id on `plan.approved` and `run.stopped`, while the same commands over the Unix socket carry none.**
     `cargo test -p kn --test phone events_caused_by_a_phone -- --nocapture`
     ```
     {"at":"…","causation_op_id":"approve-phone","entity":"plan-phone","kind":"plan.approved","payload":{"approved_at":…,"approved_rev":1,"device_id":"iphone-prov",…
     {"at":"…","causation_op_id":"43d846e5…","entity":"plan-mac","kind":"plan.approved","payload":{"approved_at":…,"approved_rev":1,"dispatch_id":…   (no device_id)
     {"at":"…","causation_op_id":"stop-phone","entity":"run-phone","kind":"run.stopped","payload":{"device_id":"iphone-prov","may_still_be_running":[],…
     {"at":"…","causation_op_id":"1ce3afc0…","entity":"run-mac","kind":"run.stopped","payload":{"may_still_be_running":[],…   (no device_id)
     test events_caused_by_a_phone_carry_its_device_id_and_local_ones_none ... ok
     ```
     The local calls also send a forged `device_id` in their payload; `WorkflowState::record` (crates/knoblerd/src/rpc.rs), the only journal writer, strips any client-sent `device_id` and adds the authenticated one only while `rpc/phone.rs::phone_message` serves a verified device message. The frozen schema `contracts/kcp-v0.schema.json` gives `Event.payload` as `{"type":"object"}`, so the field is additive and needs no contract change. Result: **pass**.

   - **A test starts the daemon with an interface-form listener on `lo0` and connects.**
     `cargo test -p kn --test phone an_interface_form_listener_on_lo0 -- --nocapture`
     ```
     ✓ האזנה לטלפון: מאזין ב־⁨127.0.0.1:59827⁩ בממשק ⁨lo0⁩ (רשת מקומית מאושרת).
     test an_interface_form_listener_on_lo0_accepts_a_pairing ... ok
     ```
     The daemon starts with `--lan lo0:0`, the ready line reports a loopback address, a test peer pairs over mutual TLS and a signed `events.subscribe` succeeds. Result: **pass**.

   - **A unit test covers re-resolution with an injected interface list.**
     `cargo test -p knoblerd --lib the_listener_follows_the_interface`
     ```
     test tests::the_listener_follows_the_interface_when_the_mac_moves ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 18 filtered out
     ```
     It covers .38 → .63 (`Rebind::Bind`), unchanged (`Keep`), interface gone (`Close`), back again, and a fixed address that moved off (`Close`). Separate unit tests cover parsing and resolve ranking. `lan.rs::maintain` re-reads `ifconfig` every 5 s and binds only through `bind_approved_lan`. Result: **pass**.

   - **A test covers the PATH filter.**
     `cargo test -p knoblerd --lib the_captured_path_drops` and `… login_shell_path_keeps`
     ```
     test tests::the_captured_path_drops_session_only_directories_and_duplicates ... ok
     test tests::login_shell_path_keeps_only_existing_absolute_directories ... ok
     ```
     Duplicates removed in order, relative and missing dirs dropped, directories under `/tmp`, `/var/tmp`, `/var/folders` and `$TMPDIR` (for example `…/T/otty-shell-1/bin`) dropped. Result: **pass**.

   - **`kn doctor` exits 1 for a configured listener whose address is on no interface.**
     `cargo test -p kn --test service_lan an_approved_address_that_is_not_up_yet -- --nocapture` (asserts `code == 1`)
     ```
     ✗ האזנה לטלפון: ההאזנה ⁨10.254.253.252:4000⁩ מוגדרת אך אינה פעילה (הכתובת אינה קיימת כעת באף ממשק), ולכן הטלפון לא יתחבר. הצעד הבא: חברו את ה־Mac לרשת, או התקינו מחדש עם שם ממשק שעוקב אחרי הכתובת: ⁨kn service install --lan en0:PORT⁩.
     test an_approved_address_that_is_not_up_yet_keeps_the_service_running_but_doctor_fails ... ok
     ```
     The daemon still starts (local service runs); only doctor reports the fault. This test used to expect `!` and exit 0 (T113 behaviour); it was updated to the behaviour this task asks for. Result: **pass**.

   - Whole suites: `cargo test -p knoblerd -p kn`: all results `ok`, none failed. `sh scripts/ci.sh --fast` → `ci: PASS in 193s (--fast)` (apps/mac skipped by the script inside the sandbox). `cargo fmt -p kn -p knoblerd --check` clean. `python3 scripts/plan.py scope T122` → `8 files changed, 0 out of scope`.

4. Fixture hashes: none used.
5. Files changed
   - `crates/knoblerd/src/lib.rs` — `LanSpec` (ADDR:PORT | IFACE:PORT), `interfaces()`, `resolve`, `Rebind`/`rebind`, `clean_path`, `temporary_roots`; unit tests.
   - `crates/knoblerd/src/lan.rs` — `maintain`: per-listener loop that re-resolves and rebinds or closes.
   - `crates/knoblerd/src/main.rs` — `--lan` accepts both forms; listeners start through `lan::maintain`.
   - `crates/knoblerd/src/rpc.rs` — `record` adds/strips `device_id`; `local.doctor` reports each configured spec; two clippy fixes.
   - `crates/knoblerd/src/rpc/phone.rs` — listener state per spec; sets the authenticated device around `handle`.
   - `crates/kn/src/main.rs` — `--lan` both forms for `service plist|install`; doctor ✗ with Hebrew next step for an inactive listener.
   - `crates/kn/tests/phone.rs` — device-id provenance test; lo0 interface-form test.
   - `crates/kn/tests/service_lan.rs` — inactive listener now ✗, exit 1.
   - `evidence/T122/*`.
6. Requests
   - None outside paths. Phone methods (`phone_method`) do not include `approval.answer` today; if it is added, its events get `device_id` through the same `record` path with no further change.
   - `device.pair`/`revoke` events are written by knobler-policy (outside paths) and name the device in `entity`; unchanged.
   - MEMORY: `run.stop` halts the whole project, so a later `plan.approve` in the same project is `policy_denied`; order tests accordingly.
7. Open risks and next action
   - The iPhone app keeps the address it paired with; when an interface-form listener moves, the phone must learn the new address (follow-up task for apps/ios, e.g. re-dial via pairing data or Bonjour).
   - Re-resolution lag is up to 5 s after an address change.

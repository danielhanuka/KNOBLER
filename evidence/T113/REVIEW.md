# Review T113 — Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch at e021d672bcc1356d7122fd612522fbe5ceff88b1
- `CARGO_TARGET_DIR=/tmp/t113-review-target cargo build -p kn -p knoblerd` -> `Finished dev profile`.
- `CARGO_TARGET_DIR=/tmp/t113-review-target cargo test -p kn -p knoblerd` -> every suite `test result: ok` (2 ignored tests need Ollama / rust-analyzer; unrelated). Deciding lines:
  ```
  test the_launch_agent_carries_every_lan_argument ... ok
  test tests::plist_carries_every_lan_address_and_none_by_default ... ok
  test tests::finds_the_interface_in_ifconfig_output ... ok
  running 7 tests   (crates/kn/tests/service_lan.rs)
  test plist_subcommand_prints_the_lan_arguments ... ok
  test install_refuses_addresses_that_may_not_listen_and_changes_nothing ... ok
  test an_approved_address_that_is_not_up_yet_keeps_the_service_running_on_loopback ... ok
  test a_real_private_interface_address_is_reported_with_its_interface ... ok
  test without_lan_nothing_listens_beyond_loopback ... ok
  test install_replaces_a_hand_started_daemon ... ok
  test install_with_lan_writes_the_argument_reloads_and_doctor_names_the_listener ... ok
  test result: ok. 7 passed; 0 failed
  ```
  Existing T109/T110 phone tests (`phone_pairs_reads_approves_stops_and_is_cut_off_by_revoke`, `the_listener_never_binds_a_non_approved_address`, ...) still pass.
- `cargo fmt --check -p kn -p knoblerd` -> exit 0. `cargo clippy -p kn -p knoblerd --all-targets`: warnings only at crates/knoblerd/src/rpc.rs lines 923, 1807, 2651+ — none in lines this diff touches (pre-existing).
- CHECKS.txt: `CHECKS: PASS`.

## 2. Accept clauses rerun by me

### a) The generated LaunchAgent carries every `--lan` argument — pass
```
$ knoblerd --root R --print-launch-agent --lan 192.168.1.20:47834 --lan '[fe80::1%4]:47835'
  <array>
    <string>/tmp/t113-review-target/debug/knoblerd</string>
    <string>--root</string> <string>/root</string>
    <string>--port</string> <string>47833</string>
    <string>--lan</string> <string>192.168.1.20:47834</string>
    <string>--lan</string> <string>[fe80::1%4]:47835</string>
  </array>
exit 0
$ knoblerd --root R --print-launch-agent | grep -c -- --lan
0
$ kn --root R service plist --lan 10.0.0.5:47834 --lan 10.0.0.5:47834 | grep -c '<string>--lan</string>'
1          (duplicates collapsed)
```
Also `kn service install` writes the same arguments to `~/Library/LaunchAgents/com.knobler.knoblerd.plist` (see b).

### b) `kn service install --lan` reloads the agent and `kn doctor` lists the address and approved interface — pass
Manual run with HOME in /tmp and `KNOBLER_LAUNCHCTL` pointing at the test's fake launchctl (runs the plist's ProgramArguments, kills on bootout):
```
$ kn --root R service install --port 47998 --lan 127.0.0.1:63049
ה־LaunchAgent הותקן ונטען: ⁨/tmp/t113-rev-26779/home/Library/LaunchAgents/com.knobler.knoblerd.plist⁩.
✓ מאזין ב־⁨127.0.0.1:63049⁩ בממשק ⁨lo0⁩ (רשת מקומית מאושרת).
exit 0
$ kn --root R doctor
✓ האזנה לטלפון: מאזין ב־⁨127.0.0.1:63049⁩ בממשק ⁨lo0⁩ (רשת מקומית מאושרת).
כל הבדיקות עברו.
```
launchctl call log: `bootout gui/501/com.knobler.knoblerd` then `bootstrap gui/501 <plist>` on every install (the test asserts 2+2 for two installs). The real-interface test (`a_real_private_interface_address_is_reported_with_its_interface`) ran against this Mac's private en* address and passed. Real `/bin/launchctl`: **unverified** (would replace the owner's live agent; see Open).

### c) Without `--lan` nothing listens beyond loopback (tested) — pass
`without_lan_nothing_listens_beyond_loopback` checks the plist, doctor "כבויה", `lsof -iTCP -sTCP:LISTEN` of the daemon PID shows only 127.0.0.1/[::1], and a connect to the Mac's private IP on those ports fails. Manual: reinstalling without `--lan` after a `--lan` install:
```
$ kn --root R service install --port 47998
✓ כבויה. דבר לא מאזין מחוץ ללולאה המקומית (127.0.0.1). להפעלה: ⁨kn service install --lan ADDR:PORT⁩.
$ nc -z -G1 127.0.0.1 63049 ; echo $?
1          (the earlier listener is gone)
```

## 3. Scope
```
$ python3 scripts/plan.py scope T113
10 files changed, 0 out of scope
```
Changed: crates/kn/src/main.rs, crates/kn/tests/service_lan.rs, crates/knoblerd/src/{lib.rs,main.rs,rpc.rs,rpc/phone.rs}, crates/knoblerd/tests/daemon.rs, evidence/T113/*.

## 4. Adversarial probes
- Non-approved addresses to `knoblerd --print-launch-agent --lan`: `8.8.8.8:1`, `0.0.0.0:4000`, `[::]:4000`, `169.254.1.1:0`, `[2001:db8::1]:4000` -> each exit 77, 0 bytes on stdout, Hebrew error. `kn service install` with public/CGNAT/unspecified/port-0/garbage/absent-interface -> 77 or 64, no plist written, launchctl never called (test).
- LAN port already held by another process: `kn service install --lan 127.0.0.1:<busy>` -> agent loaded, daemon exits with `לא ניתן להאזין בכתובת ⁨127.0.0.1:63047⁩...`, install reports `השירות לא ענה תוך עשר שניות` and exits 69. Honest failure, nothing silently degraded to a wider bind.
- Extra options on other actions: `kn service status --lan 10.0.0.5:1` -> usage, exit 64.
- Hand-started daemon holding the data-root lock is shut down before bootstrap (test `install_replaces_a_hand_started_daemon`).
- Code read: the plist only ever contains `SocketAddr` display strings (no XML injection path; addresses are parsed before formatting). An approved-but-absent address is retried in a background thread every 5 s via `bind_approved_lan`, which keeps the approval check — it cannot widen the bind.

## 5. Defects
None blocking.
- Minor (not in Accept): when the LAN port is busy, the daemon exits 69 and launchd's `KeepAlive` will restart it in a throttled loop; the install message points at `daemon.log` while the reason is on stderr. Worth a follow-up only if it shows on the device.
- Minor: loopback `--lan 127.0.0.1:P` is reported as "רשת מקומית מאושרת" on lo0; correct per `is_approved_lan`, slightly odd wording.

## Open at requirement level
- IOS-01 / SEC-06: pairing from the physical iPhone against the launchd-managed daemon, and one `kn service install --lan <en0-ip>:47834` with the real `/bin/launchctl` on the owner's Mac (then `kn doctor`), are for the owner/device tasks; this sandbox cannot run the real launchctl without replacing the live agent.

VERDICT: PASS

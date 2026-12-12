# Report T113
1. Task T113, branch `task-T113`, base eb172fd, Claude Code / claude-sonnet-5-5.
2. Environment: macOS (Darwin 27.2.0), cargo with `CARGO_TARGET_DIR=/tmp/t113-target` (the worktree root is not writable, so `target/` cannot be created there). en0 = <LAN_ADDRESS>.
3. Acceptance
   - **The generated LaunchAgent carries every `--lan` argument.**
     `cargo test -p knoblerd --test daemon` (`the_launch_agent_carries_every_lan_argument`) plus unit test `plist_carries_every_lan_address_and_none_by_default`: 2 `--lan` pairs for 2 addresses, none by default; public, `0.0.0.0`, CGNAT and port-0 addresses exit 77 with no output. `test result: ok. 3 passed`. **pass**
   - **`kn service install --lan` reloads the agent.**
     `cargo test -p kn --test service_lan`: with a fake launchctl that runs the plist's ProgramArguments as launchd does, install runs `bootout` then `bootstrap` (twice for two installs, recorded in `calls`), replaces a hand-started daemon, and the daemon listens on the address. `7 passed`. Real `/bin/launchctl`: **unverified** (launchctl is denied in this sandbox, and running it would replace the owner's real agent).
   - **`kn doctor` lists the listener address and its approved interface.**
     Verbatim from the test run:
     `✓ האזנה לטלפון: מאזין ב־⁨<LAN_ADDRESS>:62218⁩ בממשק ⁨en0⁩ (רשת מקומית מאושרת).`
     `✓ האזנה לטלפון: מאזין ב־⁨127.0.0.1:62238⁩ בממשק ⁨lo0⁩ (רשת מקומית מאושרת).`
     An approved address no interface carries yet shows `!` "מוגדרת אך אינה פעילה" and the daemon stays up. **pass**
   - **Without `--lan` nothing listens beyond loopback (tested).**
     `without_lan_nothing_listens_beyond_loopback`: plist has no `--lan`; doctor says "כבויה"; `lsof -a -p PID -iTCP -sTCP:LISTEN` shows only 127.0.0.1/[::1]; a connect to <LAN_ADDRESS>:<those ports> fails. **pass**
   - Full suites: `cargo test -p kn -p knoblerd` all `ok` (incl. existing phone.rs T109 tests); `cargo fmt` applied. Clippy warnings seen are in other crates, none in kn or knoblerd.
4. Fixtures: none.
5. Files
   - crates/knoblerd/src/lib.rs: plist takes `lan`; `lan_address_approved`, `interface_of` (+ unit tests)
   - crates/knoblerd/src/main.rs: validate `--lan` for `--print-launch-agent`; approved-but-absent address is retried in the background instead of exit 69
   - crates/knoblerd/src/rpc.rs, rpc/phone.rs: `local.doctor` returns `lan`; `phone_listening`, `phone_listeners`
   - crates/knoblerd/tests/daemon.rs: plist test
   - crates/kn/src/main.rs: `service plist|install` options, reload, doctor line
   - crates/kn/tests/service_lan.rs: new, 7 tests
6. Requests: none. `plan.py scope T113` fails with `KeyError: 'T113'` (the ledger in this worktree has no T113 row); every changed file is under crates/knoblerd, crates/kn or evidence/T113.
   MEMORY: worktree roots are write-protected outside task paths; build with `CARGO_TARGET_DIR=/tmp/<name>`. The owner's real daemon holds loopback port 47833, so tests must pass `--port`.
7. Risks: real launchd behaviour (bootout timing) is unverified; the bootstrap retry (10 x 0.5 s) covers the usual race. The Mac key and TLS identity are still per process (existing T109 note), so a restart under launchd needs the phone to re-pair; not changed here.

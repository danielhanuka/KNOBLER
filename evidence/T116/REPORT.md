# Report T116
1. Task T116, branch `task-T116`, base 07974c7, Claude Code / claude-sonnet-5-5.
2. Environment: macOS Darwin 27.2.0, cargo/rustc 1.100.1, Python 3, built with `--offline --locked`. The session is inside an OS sandbox: `sandbox-exec` fails (`sandbox_apply: Operation not permitted`), so the daemon cannot run real steps here. Ollama serves on 127.0.0.1:11434 with `qwen2.5-coder:1.5b`; the Mac has <LAN_ADDRESS>.
3. Acceptance
   - **Script exits 0 on a correct build.** `python3 tests/installed/gate.py --bin-dir <target>/debug` in a plain shell.
     Result here: **unverified**. It runs and passes `install`, `plist`, `daemon-start`, `lan` (real listener on <LAN_ADDRESS>), `adapter-lookup` (ollama and codex resolved from `/opt/homebrew/bin` under `PATH=/usr/bin:/bin:/usr/sbin:/sbin`), then exits 2: `GATE BLOCKED stage=confinement: ... sandbox_apply: Operation not permitted`. With the diagnostic `--no-preflight` it also passes `sim:project`, `sim:goal`, `sim:plan` and stops at `sim:approve` (`outcome_unknown`, the unconfined refusal). The stages `sim:approve` to `sim:doctor`, `ollama:*` and `network` have never run: **unverified**. Their calls mirror the T114 test that passed in a plain shell (`projects.rs`), but expect to fix details on the first plain-shell run.
   - **Non-zero with the failing stage named, for each seeded fault.** `python3 tests/installed/faults.py --allow-blocked` (source mutations built from a copy of the tracked tree):
     ```
     fault adapter-lookup  expect stage=adapter-lookup   rc=1 detected
       GATE FAILED stage=adapter-lookup: /opt/homebrew/bin/ollama exists but the daemon, run with PATH=/usr/bin:/bin:/usr/sbin:/sbin, did not resolve it (...)
     fault execution       expect stage=sim:approve      rc=2 unverified (gate BLOCKED: no host confinement)
     fault lan-flag        expect stage=lan              rc=1 detected
       GATE FAILED stage=lan: `--lan <LAN_ADDRESS>:52862` is not reflected by the daemon (...); the flag was dropped between `kn service plist` and the running daemon
     ```
     Execution fault, only as far as this host allows (`--no-preflight`): clean build `GATE FAILED stage=sim:approve: ... outcome_unknown`; faulted build `GATE FAILED stage=sim:approve: approval recorded but nothing ran (steps_done=None, ...)`. Both stop at the same stage here, so the execution fault is **unverified** until the plain-shell run (faults.py without `--allow-blocked` fails while it is).
   - **`scripts/ci.sh` runs it outside the sandbox with one flag.** Not done by me (lead wires it). Command to wire: `python3 tests/installed/gate.py --bin-dir "${CARGO_TARGET_DIR:-target}/debug"` after `cargo build -p knoblerd -p kn`, plus `python3 tests/installed/faults.py` in the same flag. **unverified**.
   - CORE-07: `network` stage samples the daemon's sockets with `lsof` (listeners only on loopback and the configured LAN address, no outbound connection). It is a sample, not a proof of an offline run; the network-disabled run is not covered. **unverified**.
4. Fixtures: none.
5. Files
   - tests/installed/gate.py: the gate
   - tests/installed/faults.py: seeded-fault harness (mutations of `main.rs` and `providers.rs` in a scratch copy; nothing in the repo is modified)
   - tests/installed/README.md: usage
   - evidence/T116/CHECKPOINT.md, REPORT.md
6. Requests
   - Lead: wire the flag in `scripts/ci.sh`; run in a plain shell `gate.py` (expect `GATE PASSED`, with ollama serving) and `faults.py` (expect all three `detected`), and record the output.
   - MEMORY: a Unix socket path is limited to about 100 bytes, so the gate puts its data root under a short temp directory (`/tmp/kg-*` when `$TMPDIR` is long).
7. Risks / next
   - The scenario half is untested end to end (see above). The ollama stage uses a project without `package.json`, so its gate is `git diff --check`; a 1.5B model may fail the "Shalom" change, which fails the stage honestly.
   - Run order puts adapter lookup and LAN before the confinement check so those defects are caught even on a host that cannot confine.

## Attempt 2 addendum
Fixes: (1) commit stage compares tree ids instead of file-name lists (lead note: ollama edit-only change misreported as "no change landed"); (2) `--selftest` for that case, output `selftest ok: edit-only change detected, identical trees equal`; (3) unexpected exceptions now print `GATE FAILED stage=<name>`.
In this sandboxed session: `gate.py --bin-dir target/debug --ollama skip` -> `GATE BLOCKED stage=confinement` (no host confinement), so the full pass is **unverified here**; the lead must rerun in a plain shell. ci.sh flag is the lead's step.

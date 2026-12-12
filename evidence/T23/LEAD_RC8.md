# T23 — lead checks on phase2-rc8 before the owner's card, 12 Dec 2026

Not the owner's run and not a sign-off: the automated part of the card, run by the lead on the installed build, so the owner's walkthrough starts from a build whose central step is known to work.

## Build
- `phase2-rc8` → `dd645f0` (main after T127, T128, T129 and the restore-permission fix `5bd35ae`). `python3 packaging/apple_release.py mac --tag phase2-rc8`: `ci: PASS in 422s`, no step failed or skipped; signed app `Knobler-phase2-rc8-macos-arm64.zip`, every line of `SHA256SUMS` OK, `codesign --verify --deep --strict` OK.
- Installed: binaries `~/.local/opt/knobler-phase2-rc8/bin/{kn,knoblerd}` (built at the tag; HEAD differs from it only in `evidence/`), `kn service install --port 47833 --lan en0:4733`, app in `/Applications`. Data root `~/.knobler` kept; copy taken before the switch in `~/.knobler-backups/pre-phase2-rc8-20261212-0206`. Previous app kept in `~/.local/opt/knobler-phase2-rc7/app/`.
- `kn doctor`: `כל הבדיקות עברו` (journal hash chain intact, LAN listener on en0, `ollama` / `qwen2.5-coder:7b` selected; `codex` not offered: by design only adapters with no sign-in are eligible in this release).

## Checks
| Check | Result |
|---|---|
| Installed-build gate T116: `python3 tests/installed/gate.py --bin-dir ~/.local/opt/knobler-phase2-rc8/bin --ollama require` | `GATE PASSED`; network stage: listeners and connections loopback or the configured LAN address only |
| Card's central step on the local model (T127 replay, Hebrew goals incl. the card's wording): `model_replay.py --bin-dir …rc8/bin --repeat 2` | 6/6 PASS (5.8–7.6 s), `{"passes": [2, 2, 2]}` |
| Connection sample during that replay (`evidence/T23/connection_sample.sh`) | peers only `127.0.0.1:*`; `outbound (non-loopback) connections: []` |
| Relaunch with the owner's long history (T128), installed app | window 920×879, split view 920×879; `resume-run`, `chat-plan-card`, `emergency-stop`, `message-composer` inside it and each reached by an accessibility hit test at its centre |
| Backup and restore on the owner's data (T129) | rc7 export of 647 events; restore with the fixed `kn` into an empty root: private (0700/0600), daemon on it shows the same 645 project events byte-identical, doctor clean; tampered export and non-empty root refused in Hebrew |

## Defects found and fixed on the way
- `kn export restore` left the restored root 0755/0644, so knoblerd refused it and the history was readable by other users: fixed in `5bd35ae` with a test that runs the real command.
- Release notices shipped a dead link to `licenses/XcodeGen-2.46.0.txt`; validate walked into release output: `3282e7a`.
- PTY incremental-read test raced under load (product verified correct from a captured failing stream): `b8ce087`, made deterministic in `d6657a3` (0/300 under load).
- Supervisor: Swift (`dd6fe8e`) and Rust (`febba1d`) sessions could not build inside their sandbox.

## Left for the owner (the card)
Phone approval and STOP, reading the plan and diff in the clients, relaunch and Resume by hand, and step 5 with the network physically off. Walkthrough: the artifact linked in the lead's message; results are pasted back as text.

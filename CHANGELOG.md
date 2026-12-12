# Changelog

All notable changes are recorded here, in the style of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). KNOBLER is a release candidate: tags are `phase2-rcN` and none is a stable release. The task ledger ([`IMPLEMENTATION_TODOS.md`](IMPLEMENTATION_TODOS.md)) and `git log` are the full record; entries below summarise them.

## [Unreleased]

Changes on `main` after `phase2-rc8`; not in any built candidate yet.

### Fixed
- **`kn service stop` now stays stopped.** The LaunchAgent restarted the daemon right after a clean shutdown (`KeepAlive` was unconditional), so the command reported a stop while a new daemon was already running. launchd now restarts the daemon only after a crash (`KeepAlive` → `SuccessfulExit: false`); checked on launchd with `kill -9` (restarted) and `kn service stop` (stayed stopped) (`d0d889d`). Existing installs pick this up on the next `kn service install`.
- **Dark mode frame in the Mac chat and diff.** The Surface Kit page kept a light document with the default body margin around a dark surface, so a white frame showed around the transcript and the diff. The page now follows the surface's colour scheme edge to edge.

### Added
- **`kn service uninstall`.** Unloads the LaunchAgent and removes its plist; the data root is kept. There was no supported way to remove the service before. Tested on a fake launchd (`service_lan.rs`).

- **`kn doctor` failed on a Mac without Codex.** An adapter whose binary is not installed at all was reported as a fault, so `kn doctor` exited 1 on a clean machine with only Ollama (found by the public CI on a clean runner; hidden on the owner's Mac, where Codex is installed). Now only an installed adapter that cannot be used, the selected adapter, or having no eligible adapter at all is a fault.

### Changed
- **Prevention checks.** `plan.py validate` now fails when the README task badge or the status chart disagrees with the ledger, when a README image (`src=`) is missing, or when build output or a file over 5 MiB is tracked under `evidence/`. `scripts/ci.sh` picks a probe scratch directory under `$HOME` itself. `scripts/publish_public.py` leaves evidence media and lead memory out and publishes an image only if its exact bytes are listed in `docs/assets/REVIEWED_MEDIA.sha256` after a review by eye.

## [phase2-rc8] - 2026-12-12 (release candidate)

Tag `phase2-rc8` at development-repository commit `dd645f0`. This entry covers everything since `phase2-rc5` (tasks T127 and T128 first shipped in rc6, T129 in rc7). Installed and verified by automated gates; pending owner acceptance (T23) and the final gate (G8). See [`docs/RELEASE_NOTES_phase2-rc8.md`](docs/RELEASE_NOTES_phase2-rc8.md).

### Added
- **T127: local-model step.** The owner card's central step now completes on the installed build with the local Ollama model (replay of Hebrew goals, 15/15 on the task build; 6/6 on the installed rc8).
- **T128: Mac relaunch layout.** After a relaunch with a long conversation the Mac window is usable again: the detail pane is sized by the window, and the resume, plan card, emergency stop and composer controls are reachable.
- **T129: backup and restore.** `kn export create --out DIR` (through the running service) and `kn export restore --from DIR --root NEWROOT` (offline, into an empty root). Exports are verified before publication; a corrupt export or a non-empty root is refused. Real steps are in [`docs/RECOVERY.md`](docs/RECOVERY.md).
- Release output now ships `docs/licenses` together with the notices.

### Fixed
- **Restore privacy.** `kn export restore` left the restored root world-readable (0755/0644), so the daemon refused it and the history was readable by other users. The restored root is now private (0700/0600), with a test that runs the real command (`5bd35ae`).
- **Release tooling.** Release notices no longer ship a dead link to `licenses/XcodeGen-2.46.0.txt`, and `plan.py validate` skips release output (`3282e7a`).
- A race in the PTY incremental-read test was made deterministic (`b8ce087`, `d6657a3`).
- Supervisor: Swift and Rust task sessions can build inside their sandbox (`dd6fe8e`, `febba1d`).

### Documentation
- RECOVERY gains real backup and restore steps for the installed build (`dd645f0`).

## phase2-rc7 (12 Dec 2026)
T129 backup and restore merged. The restore-permission defect was found afterwards, on the owner's data, and fixed in rc8.

## phase2-rc6 (12 Dec 2026)
Merged since rc5: T127 (local-model step), T128 (Mac relaunch layout), T126 (phone real-daemon test repaired) and T72 (phone offline drafts and revision validation on reconnect).

## phase2-rc5 (10 Dec 2026)
Merged since rc4: Mac app follow-ups and the real step-to-result path (T120, T124), honest step failure reasons and coherent STOP (T119, T125), phone pairing, provenance and terminal view under an explicit input grant (T19, T121, T122, T123, T76), T70, T78, T86, T118. D-19 defers purchase-dependent capabilities (T74, T77).

## phase2-rc4 (10 Dec 2026)
Merged since rc3: the Mac app composes a real conversation, plan and result against the daemon (T115), the daemon runs approved work for any registered project and keeps the approved LAN listener (T113, T114), the installed-build gate (T116), the independent security audit (T93) and the fix for its critical finding, a client able to forge DONE (T117).

## phase2-rc3 (10 Dec 2026)
Merged since rc2: adapter follow-ups (T107, T110) and phone pairing keys on P-256 (D-17, T112).

## phase2-rc2 (10 Dec 2026)
Merged since rc1: the daily-use slice in the daemon (T99), real step execution and real adapters driven from the daemon (T100, T101), Mac app wiring (T102, T108), T103 to T106, T109, T111, release hardening (T91) and the release build (T22).

## phase2-rc1 (9 Dec 2026)
First Phase-2 release candidate (71 ledger tasks verified by then), ad-hoc signed Mac build unblocked under D-14 and D-15.

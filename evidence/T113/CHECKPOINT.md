# Checkpoint T113 — 2026-12-10 — Claude Code, Opus 5.5 (reviewer)
## Done
- Rebuilt e021d67 with CARGO_TARGET_DIR=/tmp/t113-review-target; `cargo test -p kn -p knoblerd` all ok.
- Clause 1 (plist carries every --lan): rerun by hand and by test: pass.
- Clause 2 (install reloads, doctor lists address + interface): rerun with fake launchctl: pass.
- Clause 3 (without --lan only loopback): test + manual reinstall-without-lan probe: pass.
- Adversarial: bad addresses, busy LAN port, reinstall dropping --lan, extra args to `service status`.
- REVIEW.md written.
## Next
- Nothing; the supervisor acts on REVIEW.md.
## Decisions
- Real /bin/launchctl not run: it would replace the owner's live agent. Fake launchctl that runs ProgramArguments is accepted as the test boundary.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR=/tmp/t113-review-target cargo test -p kn -p knoblerd` -> all ok

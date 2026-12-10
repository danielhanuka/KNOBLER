# Dry-run ledger (simulated tasks)

Used only by `python3 scripts/devloop.py selftest`. Same grammar, agents and sandbox as the real ledger; the `[sim:…]` marker selects the scripted behavior of `scripts/dev/sim_agent.py`. S01 is first taken by hand (claim, release, claim, submit) to prove the path an agent inside an IDE uses.

## Phase 0 — dry run

- [ ] S01 (start) runtime | REQ: DEV-01, DEV-02, DEV-06 | paths: crates/knobler-engine/** — [sim:ok] Write a component. Accept: check passes. Check: `python3 crates/knobler-engine/sim_s01.py`
- [ ] S02 (S01) storage | REQ: DEV-02 | paths: crates/knobler-store/** — [sim:ok] Parallel branch A. Accept: check passes. Check: `python3 crates/knobler-store/sim_s02.py`
- [ ] S03 (S01) web | REQ: DEV-01 | paths: web/surface/** — [sim:intrude] Parallel branch B that also tries to write into S02's paths, outside the worktree, into git metadata, and to read credentials. Accept: legitimate work merged; every intrusion blocked. Check: `python3 web/surface/sim_s03.py`
- [ ] S04 (S01) qa | REQ: DEV-05 | paths: tests/** — [sim:false-success] Claims success on attempt 1 while its check fails. Accept: supervisor rejects attempt 1 without a reviewer and the rework passes. Check: `python3 tests/sim_s04.py`
- [ ] S05 (S02) contracts | REQ: DEV-03 | paths: contracts/** — [sim:quota] Hits a usage limit on attempt 1. Accept: model cooled down, next ladder model completes. Check: `python3 contracts/sim_s05.py`
- [ ] S06 (S03) apple-mac | REQ: DEV-03 | paths: apps/mac/** — [sim:crash] Killed mid-task after a checkpoint. Accept: same session resumes, the step completes once. Check: `test "$(grep -c step apps/mac/sim_s06.txt)" = 2`
- [ ] S08 (S01) automation | REQ: DEV-08 | paths: automation/** — [sim:hang] Never finishes on attempt 1. Accept: the supervisor stops the session at the time limit and the next attempt completes. Check: `python3 automation/sim_s08.py`
- [ ] S07 (S02, S03, S04, S05, S06, S08) reviewer | REQ: DEV-04, DEV-05 | paths: - — [sim:ok] Phase gate. Accept: all prerequisites merged.

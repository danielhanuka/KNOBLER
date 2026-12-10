# Checkpoint T116 — 2026-12-10 — Claude Code / claude-sonnet-5-5 (attempt 2)
## Done
- Lead note defect fixed: gate.py commit stage now compares tree ids (`trees_equal`), so an edit-only change counts as landed. The ollama scenario still asserts the "Shalom" content via its extra_check.
- Self-check added: `python3 tests/installed/gate.py --selftest` covers "existing file edited, none added" and identical trees.
- Review defect 1 fixed: an unexpected exception in any stage prints `GATE FAILED stage=<name>: unexpected <Type>: ...` and exits 1.
## Next
- Lead: plain-shell run of gate.py (expect GATE PASSED incl. ollama:commit) and faults.py; wire the ci.sh flag.
## Decisions
- Tree-id comparison over `git diff --quiet`: the same check, no extra process.
## Open questions / blockers
- This session is sandboxed (confinement BLOCKED), so the full run is unverified here.
## How to verify what is done
- `python3 tests/installed/gate.py --selftest` -> selftest ok
- `python3 tests/installed/gate.py --bin-dir target/debug` (plain shell) -> GATE PASSED
- `python3 tests/installed/faults.py --clean-bin-dir target/debug` (plain shell) -> three detected, rc=0

# Checkpoint T116 review (attempt 2) — 2026-12-10 — Claude Code / claude-opus-5-5
## Done
- Rebuilt at 5e07d85; `gate.py --selftest` ok; gate.py -> BLOCKED stage=confinement (sandbox, rc=2); exception probe -> `GATE FAILED stage=adapter-lookup: unexpected KeyError` rc=1.
## Next
- Review written (VERDICT: BLOCKED). Lead: plain-shell gate.py + faults.py, wire ci.sh flag.
## Done (cont.)
- faults.py --allow-blocked: adapter-lookup detected, lan-flag detected, execution BLOCKED here; rc=0.

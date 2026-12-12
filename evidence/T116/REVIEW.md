# Review T116 (attempt 2): Claude Code / claude-opus-5-5 (implementer: claude:sonnet)

## 1. Rebuilt from the task branch at 5e07d85
`cargo build --offline --locked -p knoblerd -p kn` -> `Finished dev profile`.
Host check: `/usr/bin/sandbox-exec -p '(version 1)(allow default)' /usr/bin/true` -> `sandbox-exec: sandbox_apply: Operation not permitted`, rc=71. This review session runs inside the agent sandbox and cannot apply OS confinement, so the daemon refuses real steps here (by design).
Supervisor CHECKS.txt: `CHECKS: PASS` (ci.sh --fast).

Attempt-2 diff (`git diff ef17323 2339245 -- tests/`):
- The commit stage now compares tree ids (`rev-parse <rev>^{tree}`) instead of file-name lists. This fixes the lead's ollama false failure, where an edit-only change was reported as "no change landed".
- Added `--selftest`.
- A generic `except Exception` now prints `GATE FAILED stage=<name>` (my attempt-1 defect 1).

The ollama scenario still checks that `Shalom` is in `src/greet.js` at the integration tip (gate.py:480-483).

## 2. Accept clauses, rerun by me

### a. "the script exits 0 on a correct build"
`python3 -B tests/installed/gate.py --selftest`
```
selftest ok: edit-only change detected, identical trees equal
rc=0
```
`python3 -B tests/installed/gate.py --bin-dir target/debug --ollama skip`
```
stage install ok (prefix /private/tmp/kg-jwuedw_z/prefix)
stage plist ok (--root /private/tmp/kg-jwuedw_z/d --port 54732 --lan <LAN_ADDRESS>:54733)
stage daemon-start ok (pid 64981)
stage lan ok (listening on <LAN_ADDRESS>:54733)
stage adapter-lookup ok (resolved: ollama, codex)
GATE BLOCKED stage=confinement: this session cannot apply OS confinement, so the daemon refuses to run real steps (sandbox-exec: sandbox_apply: Operation not permitted); run the gate in a plain shell outside any sandbox
rc=2
```
Result: **BLOCKED here**. The lead's plain-shell runs (LEAD_NOTE.md) showed every `sim:*` stage and `ollama:select..ollama:run` passing on this build. The only failure was `ollama:commit`, and attempt 2 fixes exactly that. No one has seen `GATE PASSED` with the fixed gate yet.

### b. "non-zero with the failing stage named when execution, adapter lookup or the LAN flag is broken (each shown by a seeded fault)"
`python3 -B tests/installed/faults.py --allow-blocked --clean-bin-dir target/debug --work /tmp/kf-rv2`
```
fault adapter-lookup  expect stage=adapter-lookup   rc=1 detected
    GATE FAILED stage=adapter-lookup: /opt/homebrew/bin/ollama exists but the daemon, run with PATH=/usr/bin:/bin:/usr/sbin:/sbin, did not resolve it (doctor line: '✗ מתאם (adapter): ollama אינו מוצע לבחירה; מצב unavailable unprobed provider_unavailable: ollama: No such file or directory (os error 2).')
fault execution       expect stage=sim:approve      rc=2 unverified (gate BLOCKED: no host confinement)
    GATE BLOCKED stage=confinement: ...
fault lan-flag        expect stage=lan              rc=1 detected
    GATE FAILED stage=lan: `--lan <LAN_ADDRESS>:54758` is not reflected by the daemon (...); the flag was dropped between `kn service plist` and the running daemon
rc=0
```
- Adapter lookup: **pass**.
- LAN flag: **pass**.
- Execution fault: **BLOCKED here**. The lead's plain-shell run recorded it as `detected` at `sim:approve` (LEAD_NOTE.md). The attempt-2 diff does not touch the stages before the commit stage, so that result should still hold, but I have not seen it.

### c. "`scripts/ci.sh` can run it outside the agent sandbox with one flag (the lead wires that flag ...)"
`grep -n "installed\|gate.py" scripts/ci.sh` -> only line 3 (a comment, unrelated). Not wired. By the clause this is the lead's step, outside the task's paths: **open for the lead**.

## 3. Scope
`python3 scripts/plan.py scope T116` -> `8 files changed, 0 out of scope`

## 4. Adversarial probes
- **Unexpected exception inside a stage.** I patched `Gate.check_adapters` to raise `KeyError` after `begin("adapter-lookup")` and ran with `--report`. Output: `GATE FAILED stage=adapter-lookup: unexpected KeyError: 'rev'`, rc=1. The report JSON reads `FAILED adapter-lookup unexpected KeyError: 'rev'`. Afterwards `pgrep -f kg-4wr_dshn/prefix` found no daemon and the temp root was gone, so cleanup runs on this path.
- **Comparison logic.** `trees_equal` is plain tree-id equality. An empty commit or a commit that reverts its own change leaves the tree equal to main and is still caught. An edit-only change is now accepted (selftest).
- **Missing binaries.** The attempt-1 probe still holds: the error branch is unchanged.

## 5. Defects
- None blocking.
- Minor: `--selftest` covers `trees_equal` in isolation, not the call site in `scenario()`. The call site was read and is correct: `f"{integration}^{{tree}}"` produces `<sha>^{tree}`.
- Still true from attempt 1: on a host with neither ollama nor codex under a Homebrew directory, adapter-lookup passes with a note, so the adapter fault would show as MISSED. That is an honest failure, not a false pass.

## Open at requirement level
- CORE-07: the network-disabled run and the empty outbound list. The gate only samples the daemon's sockets with lsof.
- REL-03: traceability is recorded by the supervisor at merge.

## What the lead must run outside the sandbox (plain Terminal, in this worktree)
```
cargo build --offline --locked -p knoblerd -p kn
python3 tests/installed/gate.py --bin-dir target/debug --report /tmp/t116-gate.json   # expect GATE PASSED, rc=0 (ollama serving)
python3 tests/installed/faults.py --clean-bin-dir target/debug                          # expect three `detected`, rc=0
```
Then wire the flag in `scripts/ci.sh` and record a plain-shell run.
- If gate.py fails at a `sim:` or `ollama:` stage on this build for a reason in gate.py, the task returns as FAIL.
- If `ollama:commit` fails because the 1.5B model did not make the change, check `git diff main knobler/integration` with `--keep` before blaming the gate.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 11:43: lead: gate PASSED 3/3 and faults 3/3 in a plain shell; ci.sh flag wired by the lead after merge
VERDICT: PASS

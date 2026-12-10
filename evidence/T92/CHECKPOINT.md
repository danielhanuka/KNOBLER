# Checkpoint T92 — 2026-12-09 — OpenCode Kimi K3.1 Pro (attempt 7)
## Done
- Resumed from `CHECKPOINT.md`, `CHECKS.txt` and `REVIEW.md`; preserved the reviewed harness and fixed the reported unsupported B9 diagnosis. `tests/bench/bench.py` now records `cause unverified from the captured output` and points to `B9_live` instead of claiming Ollama was unavailable.
- Acceptance clause 1: rebuilt release binaries and ran the full default benchmark with 3 repetitions at revision `4c5817f841487c43a3f880bb7df404ef4fca26f5`. `results.json` has `errors: []`; source/daemon hashes match; all measured phases have median/p95; B1–B12 are present; B8 is `0 DONE`; B10/offline list has 0 non-loopback sockets over 9 lsof samples; history and evidence recovery pass.
- P33/CI: the final full benchmark completed 3/3 `ci.sh --fast` runs with `ci: PASS` (`101s`, `102s`, `101s`). The earlier supervisor `intel` failure also passed standalone (`7 passed; 0 failed`); it did not reproduce.
- Acceptance clause 1 verification: final result assertions, adversarial lsof-denial/P33/B-row probes, renderer `diff -u`, standalone perf smoke (`0.04s`, budget 30s), `git diff --check`, and scope all passed. Verbatim output is in `evidence/T92/verification-attempt7.txt`.
- Acceptance clause 2: `BENCHMARK_RESULTS.md` retains explicit `unverified` iPhone P20–P23, OpenHands/Codex CLI/T3 Code and T34 interactive rows plus the owner procedure after T22. No owner-only numbers were invented.
- Measured misses are visible rather than hidden: P04 cold/warm median and P05 cold/warm median. All other measured phases meet their median and p95 rule in this run.
- Final evidence audit corrected stale P28/P30 explanations after the T82/T90 sync and changed the offline label to the actual doctor/event/journal samples. No new measurement entrypoint or product code was added.
- Final `REPORT.md` written with exact commands/output, current metrics and fixture hashes, owner procedures, non-reproduced supervisor CI failure, sandbox denials and requirement-level risks.
## Next
- Stop; supervisor should rerun deterministic `CHECKS.txt` and queue independent review. Do not treat the old pre-attempt-7 CHECKS failure or REVIEW hash as current.
## Decisions
- Keep the previously reviewed benchmark implementation; attempt 7 changes B9 attribution and stale evidence labels, then refreshes measurements so the recorded source hash always matches the harness that produced them.
- Treat the earlier `CHECKS.txt` failure as non-reproduced, not as a pass overwritten by prose: current evidence includes one standalone Intel test pass and three complete CI passes.
- Do not edit `knobler-learn` or other out-of-scope code.
## Open questions / blockers
- Owner-only iPhone, reference-system, T34 interactive, reboot/network-disabled and eligible local-model measurements remain unverified. B9 live still exits `[1, 1, 1]` with provider error events; its cause is unverified.
- Requirement-level performance misses P04/P05 need defects or owner-approved ADRs. Later-phase targets without exact product measurement entrypoints remain unverified.
## How to verify what is done
- `python3 tests/bench/bench.py --out evidence/T92/results.json --md evidence/T92/BENCHMARK_RESULTS.md` -> full 3-repetition run, `errors: []` (release daemon must be built first).
- `python3 tests/bench/render.py evidence/T92/results.json docs/PERFORMANCE_TARGETS.md | diff -u evidence/T92/BENCHMARK_RESULTS.md -` -> no diff.
- `python3 scripts/perf_smoke.py` -> `perf smoke: plan.py validate 0.04s (budget 30s)` in this session.
- `python3 scripts/plan.py scope T92` -> `8 files changed, 0 out of scope`.

- Reviewer (Sonnet 5.5): all clauses rechecked; REVIEW.md written, VERDICT PASS.

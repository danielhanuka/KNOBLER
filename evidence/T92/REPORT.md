# Report T92
1. Task T92, branch `task-T92`, base/run revision `4c5817f841487c43a3f880bb7df404ef4fca26f5`, OpenCode with Kimi K3.1 Pro (attempt 7). Attempt-7 source changes are uncommitted, as required; the benchmark source hash below identifies the exact harness used.
2. Environment: Apple M3 Pro, 18 GB (`19327352832` bytes), macOS 27.2.1 (Darwin 27.2.1, build `26B131`, kernel `27.2.0`, `arm64`), `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, Python `3.12.16`.
3. Acceptance:
   - Clause 1: "sandbox-runnable benchmarks produce BENCHMARK_RESULTS (hardware, OS, fixture hash, median, p95, empty offline connection list)"
     - Exact commands:
       ```bash
       cargo --offline build --release -p knoblerd -p knobler-providers -p knobler-sandbox --bins
       python3 tests/bench/bench.py --out evidence/T92/results.json --md evidence/T92/BENCHMARK_RESULTS.md
       python3 tests/bench/render.py evidence/T92/results.json docs/PERFORMANCE_TARGETS.md | diff -u evidence/T92/BENCHMARK_RESULTS.md -
       python3 scripts/perf_smoke.py
       python3 scripts/plan.py scope T92
       git diff --check
       ```
       The final benchmark invocation completed with exit code 0. Its stderr/JSON log is `evidence/T92/bench-attempt7-final.log`; the release build log is `evidence/T92/build-attempt7.log`.
     - Verbatim deciding output:
       ```text
       Finished `release` profile [optimized] target(s) in 0.14s
       P33 done
       ```
       Final `results.json`: `"revision": "4c5817f841487c43a3f880bb7df404ef4fca26f5"`, `"reps": 3`, `"errors": []`.
       ```text
       PASS: revision HEAD, errors=[], repetitions=3, source/daemon/fixture hashes match
       PASS: every measured phase has median/p95 and 3 repetitions; B1-B12 all present
       PASS: B8 false-success suite 0 DONE in 3 repetitions
       PASS: offline non-loopback list empty across 9 lsof samples; history/evidence pass
       PASS: 3/3 embedded ci.sh --fast runs passed
       PASS: B9 attribution and synced P28/P30/offline labels corrected
       PASS: owner-only reference/iPhone/T34 rows remain unverified
       PASS: adversarial lsof denial fails closed; P33 phase parses; B1-B12 render
       P33_LOG_PASS_LINES: ['ci: PASS in 101s (--fast)', 'ci: PASS in 102s (--fast)', 'ci: PASS in 101s (--fast)']
       RENDER_DIFF=OK
       perf smoke: plan.py validate 0.04s (budget 30s)
       8 files changed, 0 out of scope
       DIFF_CHECK=OK
       ```
       The complete verification output is preserved in `evidence/T92/verification-attempt7.txt`.
     - Measured performance targets (all values from the final `BENCHMARK_RESULTS.md`; warm/cold are process-warm/process-cold, not reboot states):
       - `P01`: cold median `25.594 ms`, p95 `32.897 ms` (30 samples; met).
       - `P02`: warm median `18.015 ms`, p95 `21.011 ms` (30 samples; met).
       - `P03`: cold median `0.4223 ms`, p95 `0.4696 ms` (3 samples); warm median `0.0456 ms`, p95 `0.0746 ms` (600 samples; met).
       - `P04`: cold median `48.166 ms`, p95 `48.316 ms` (3 samples); warm median `49.572 ms`, p95 `50.985 ms` (60 samples). Both are **median misses** against 3 ms.
       - `P05`: cold median `3.596 ms`, p95 `5.039 ms` (3 samples); warm median `3.916 ms`, p95 `6.950 ms` (2997 samples). Both are **median misses** against 2 ms.
       - `P08`: cold median `0.1135 ms`, p95 `0.1497 ms` (3 samples); warm median `0.0321 ms`, p95 `0.0437 ms` (90 samples; met).
       - `P17`: cold median `2.047 ms`, p95 `2.352 ms` (3 samples); warm median `1.239 ms`, p95 `1.482 ms` (30 samples; met).
       - `P18`: warm median `1.095 ms`, p95 `1.157 ms` (3 samples; met).
       - `P33`: fast CI median `101.719 s`, p95 `102.043 s` (3 samples; met).
       - `P36`: after 1000 steps median `4.281 MB`, p95 `4.281 MB` (3 samples; met).
       - `P37`: release median `1.940 ms`, p95 `1.950 ms` (3 samples; met).
       - CI perf smoke recorded in the benchmark: median `0.064 s`, p95 `0.078 s` (3 samples); the independent smoke command output is above.
     - Benchmark suite B1–B12 (all rows and all reference-system columns are in `BENCHMARK_RESULTS.md`):
       - `B1`: `oracle_done median 20 p95 20; false_done median 0 p95 0`; scorer only, agent completion unverified.
       - `B2`: first event cold `48.166/48.316 ms`, warm `49.572/50.985 ms`, settled six steps `21.780/25.818 ms` (median/p95).
       - `B3`: `/usr/bin/time -l` maximum RSS median `4.062 MB`, p95 `4.062 MB`; `ps` sampling unavailable.
       - `B4`: unverified; no worker to kill because `run.start` is policy-denied.
       - `B5`: restart after kill median `12.967 ms`, p95 `13.517 ms`; engine kill9 suite median `14306.468 ms`, p95 `16246.863 ms`; history/evidence intact, no duplicate reps.
       - `B6`: unverified; reboot persistence was not run.
       - `B7`: unverified; nested sandbox probe unavailable and nothing was run unconfined.
       - `B8`: **0 DONE**, median `0`, p95 `0` over three false-success suite repetitions; suite median `1863.704 ms`, p95 `1986.615 ms`.
       - `B9`: unverified; live exits `[1, 1, 1]`, replay verify PASS. The log shows `start_session Ok`, `send Ok`, then `error` events. The report now says **cause unverified**, not the unsupported earlier claim that Ollama was unavailable.
       - `B10`: **0 non-loopback sockets**, median `0`, p95 `0`, across 9 lsof samples (9 loopback sockets observed).
       - `B11`: four workers median `29.077 ms`, p95 `30.865 ms`; eight workers median `43.687 ms`, p95 `45.031 ms`; conflict count median/p95 `7.000/7.000`; git primitive only.
       - `B12`: sim hello median `26.985 ms`, p95 `30.316 ms`; 755 physical adapter-source lines.
     - Offline evidence: non-loopback sockets of `knoblerd` sampled during doctor, event delivery and journal load: **0**. History after `kill -9`: pass. Evidence-marker hash after `kill -9`: pass. OS-level network disable and a passing local-model run remain unverified, so the broader CORE-07 requirement is not claimed complete.
     - Result: **pass** for the task-level sandbox-runnable clause. P04/P05 misses are explicitly listed under `## Misses` as defects with no ADR; unverified rows are not passes.
   - Clause 2: "iPhone, reference-system and the T34 interactive measurements are an owner procedure after T22, marked `unverified` until run."
     - Evidence: `evidence/T92/BENCHMARK_RESULTS.md`, section `## Owner procedure (after T22)`, gives steps for reboot cold/warm runs, iPhone P20–P23, OpenHands/Codex CLI/T3 Code on the recorded fixture hashes, and T34 interactive P11/P13–P16 (plus Mac P19). Every B1–B12 row has `unverified` under OpenHands, Codex CLI and T3 Code; iPhone and T34 targets are also `unverified`.
     - No reference-system, iPhone, interactive, real-provider or reboot numbers were invented. P28/P30 remain unverified with corrected synced-revision explanations: the code now exists, but there is no exact isolated cached-router-decision or single built-in-catalog weekly-run timing entrypoint.
     - Result: **unverified** pending the owner procedure, as required by this clause.
4. Fixture hashes (sha256, from final `evidence/T92/results.json`):
   - `daemon_sha256` (`target/release/knoblerd`): `4ac19c12577d6d419b4f54a85d4d1b7b3f8e6d79af4d73c93a7bddef8dbb4101`
   - `sim_adapter_sources_sha256`: `c5b9b7cf4c4bbb928fa38ba58d4204187f56e151179d8af28d0813404fdf77ba`
   - `bench_py_sha256` (`tests/bench/bench.py`): `a0fa85bfa054014726bed5c9a8b56e949c5ad3fac3a1e5b3a819833abc9a9449`
   - `P03_request_sha256`: `83fd09565f8ee36a1bf936278ce2432ac11bda308ddbc7a33766cbb8d7df055e`
   - `P08_request_sha256`: `1d3a59a2af77e6ddd50755a9e5e957e34f7453dc99a70fd75385d0ca908bfd60`
   - `P18_script_sha256`: `4afcc17c183ac66a65a7313693934bbf4d6118034864d559f29d8921a2d3e367`
   - `B1_corpus_sha256`: `63bc9235dc0dc05ee8445b47766de319fd693456f860fc0d2deeaf063105922d`
   - `B11_layout_sha256`: `63bcc99f724dba9eb15b679cb756c510a3bfad12dfcd0990287c715e00d35531`
5. Files added or changed:
   - `tests/bench/bench.py` — benchmark harness; attempt 7 fixes B9 causal attribution and stale P28/P30 explanations.
   - `tests/bench/render.py` — deterministic Markdown renderer; attempt 7 corrects the actual offline sampling phases and entrypoint wording.
   - `evidence/T92/results.json` — final measured data and raw logs at the revision above.
   - `evidence/T92/BENCHMARK_RESULTS.md` — final rendered results, misses and owner procedure.
   - `evidence/T92/CHECKPOINT.md` — resumable attempt-7 state.
   - `evidence/T92/REPORT.md` — this report.
   - `evidence/T92/build-attempt7.log` — release build output.
   - `evidence/T92/bench-attempt7-final.log` — final full benchmark output.
   - `evidence/T92/bench-attempt7.log` — preserved superseded attempt-7 run before the final label corrections.
   - `evidence/T92/verification-attempt7.txt` — final assertions, adversarial probe, renderer, smoke and scope output.
   - `evidence/T92/CHECKS.txt` and `evidence/T92/REVIEW.md` remain supervisor/reviewer files from before attempt 7; this session did not alter them.
6. Requests:
   - Supervisor: rerun deterministic checks. The existing pre-attempt-7 `CHECKS.txt` says `ci.sh --fast` failed in `knobler-learn --test intel`. In this session, `cargo --offline test -p knobler-learn --test intel -- --nocapture` returned `test result: ok. 7 passed; 0 failed`, and the final benchmark recorded three complete `ci.sh --fast` passes (`101s`, `102s`, `101s`). The old failure is therefore non-reproduced here; no out-of-scope `knobler-learn` edit was made.
   - Address the measured P04 cold/warm and P05 cold/warm median misses listed in `BENCHMARK_RESULTS.md`, or record owner-approved ADRs. These product changes are outside T92's write paths.
   - After T22, run the documented owner procedure on the owner's Mac/iPhone and with OpenHands, Codex CLI and T3 Code on identical fixture hashes; run T34 interactive measurements. Keep values unverified until then.
   - Diagnose the captured B9 provider error and rerun in an eligible unsandboxed local-model environment; run the physical reboot, OS network-disabled, B6/B7, P31 and P34 procedures outside the supervised sandbox where appropriate.
   - Copy/publish `evidence/T92/BENCHMARK_RESULTS.md` to a root/docs results location only if desired by the owner; `docs/` is outside T92's write paths.
   - Sandbox `Operation not permitted` events observed and not worked around:
     - `ps`: `PermissionError: [Errno 1] Operation not permitted: 'ps'` (P34 and B3 live RSS/CPU); a separate status probe also returned `zsh: operation not permitted: ps`.
     - Nested `sandbox-exec`: `sandbox_apply: Operation not permitted`, exit 71 (OS network-disable, B7 and P31 paths).
     - `$HOME/.knobler-t92-scratch`: `PermissionError: [Errno 1] Operation not permitted`; the harness retained its fail-closed/unverified behavior.
7. Open risks and the next action:
   - Open risks: P04/P05 performance defects; owner-only/reference/iPhone/T34/reboot measurements remain unverified; CORE-07 still needs a network-disabled passing local-model run; B9's provider error is undiagnosed; later-phase targets without exact product measurement entrypoints remain unverified.
   - Next action: supervisor reruns `CHECKS.txt` and queues independent review of this refreshed evidence. After merge and T22, the owner executes `## Owner procedure (after T22)`; requirement-level PERF-01/REL-04/CORE-07 completion must not be inferred from this task-level sandbox pass.

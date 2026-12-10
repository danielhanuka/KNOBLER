# BENCHMARK_RESULTS (T92)

Hardware: Apple M3 Pro, 18 GB, Darwin 27.2.1 (build 26B131, kernel 27.2.0, arm64).
Revision `4c5817f841487c43a3f880bb7df404ef4fca26f5`. Toolchain: {'rustc': 'rustc 1.100.1 (20ddd0171 2026-11-25)', 'cargo': 'cargo 1.100.1 (3acc79c0c 2026-11-05)', 'python': '3.12.16'}.
Repetitions: 3. Median is the median of per-repetition medians. p95 is nearest-rank on the pooled samples (rank = ceil(0.95 * N)). Warm and cold here are process warm and process cold. Cold after reboot is unverified (owner procedure).
Daemon binary sha256 `4ac19c12577d6d419b4f54a85d4d1b7b3f8e6d79af4d73c93a7bddef8dbb4101`.

## Performance targets

| ID | Metric | Target | Phase | Median | p95 | Samples | Verdict | Conditions |
|---|---|---|---|---|---|---|---|---|
| P01 | Daemon cold start (launchd → ready on Unix socket) | ≤ 800 ms | process-cold | 25.594 | 32.897 | 30 | median met; p95 <= 2x median | first process start on an empty root, spawn to ready JSON; not a start after reboot |
| P02 | Daemon warm start | ≤ 150 ms | process-warm | 18.015 | 21.011 | 30 | median met; p95 <= 2x median | restart on a root that already has a store; spawn to ready JSON |
| P03 | KCP command round-trip (local socket, no provider) | ≤ 5 ms | process-cold | 0.4223 | 0.4696 | 3 | median met; p95 <= 2x median | local.doctor over the Unix socket, no provider configured |
| P03 | KCP command round-trip (local socket, no provider) | ≤ 5 ms | process-warm | 0.0456 | 0.0746 | 600 | median met; p95 <= 2x median | local.doctor over the Unix socket, no provider configured |
| P04 | Event delivery latency (Unix socket → client) | ≤ 3 ms | process-cold | 48.166 | 48.316 | 3 | MISS median; p95 <= 2x median | subscribed Unix client; server flushes events on a 50ms read poll (main.rs serve_unix) |
| P04 | Event delivery latency (Unix socket → client) | ≤ 3 ms | process-warm | 49.572 | 50.985 | 60 | MISS median; p95 <= 2x median | subscribed Unix client; server flushes events on a 50ms read poll (main.rs serve_unix) |
| P05 | SQLite journal write + fsync (single row, WAL) | ≤ 2 ms | process-cold | 3.596 | 5.039 | 3 | MISS median; p95 <= 2x median | project.create through Store::append (WAL, synchronous=FULL, fullfsync), including RPC and one new project row |
| P05 | SQLite journal write + fsync (single row, WAL) | ≤ 2 ms | process-warm | 3.916 | 6.950 | 2997 | MISS median; p95 <= 2x median | project.create through Store::append (WAL, synchronous=FULL, fullfsync), including RPC and one new project row |
| P06 | Export 100 MB project (online backup) | ≤ 3 s | | | | | unverified | export.* is policy_denied on knoblerd; Store::export has no CLI |
| P07 | Restore 100 MB project into empty root | ≤ 4 s | | | | | unverified | restore has no CLI; export.* is policy_denied |
| P08 | Sim provider task (no real inference) | ≤ 200 ms | process-cold | 0.1135 | 0.1497 | 3 | median met; p95 <= 2x median | local.doctor with --adapter sim:success; probe_adapter runs one scripted sim turn and no inference |
| P08 | Sim provider task (no real inference) | ≤ 200 ms | process-warm | 0.0321 | 0.0437 | 90 | median met; p95 <= 2x median | local.doctor with --adapter sim:success; probe_adapter runs one scripted sim turn and no inference |
| P09 | Manager plan proposal (sim provider) | ≤ 1 s | | | | | unverified | plan.propose is policy_denied; manager tests are not a timed plan proposal |
| P10 | Manager plan proposal (real provider, first token) | ≤ 3 s | | | | | unverified | real provider first token spends quota; not run |
| P11 | Hebrew chat render (Surface Kit, 1 KB message) | ≤ 8 ms | | | | | unverified | Hebrew chat render is a T34 interactive measurement |
| P12 | Hebrew search FTS5 (10k docs, niqqud-insensitive) | ≤ 15 ms | | | | | unverified | Store::search is not exposed by knoblerd or kn; a separate SQLite file would not be the product index |
| P13 | Code editor keystroke-to-glyph (median, warm) | ≤ 16 ms | | | | | unverified | keystroke-to-glyph is a T34 interactive measurement |
| P14 | Code editor keystroke-to-glyph (p95, cold) | ≤ 50 ms | | | | | unverified | keystroke-to-glyph cold is a T34 interactive measurement, and cold-after-reboot was not run |
| P15 | RTL caret movement across direction boundary | ≤ 8 ms | | | | | unverified | RTL caret is a T34 interactive measurement |
| P16 | Diff render (1 KB unified diff, Hebrew+English) | ≤ 12 ms | | | | | unverified | diff render is a T34 interactive measurement |
| P17 | Terminal PTY spawn + first output | ≤ 100 ms | process-cold | 2.046 | 2.352 | 3 | median met; p95 <= 2x median | workspace.pty.start /bin/echo bench-hello until workspace.pty.read contains that text |
| P17 | Terminal PTY spawn + first output | ≤ 100 ms | process-warm | 1.239 | 1.482 | 30 | median met; p95 <= 2x median | workspace.pty.start /bin/echo bench-hello until workspace.pty.read contains that text |
| P18 | Terminal scrollback 10k lines | ≤ 20 ms | process-warm | 1.095 | 1.157 | 3 | median met; p95 <= 2x median | read of an existing 10k-line PTY scrollback after the shell has exited; generation time is not included |
| P19 | Live preview reload on file change | ≤ 200 ms | | | | | unverified | live preview reload is the Mac preview, not a daemon call |
| P20 | iPhone approval round-trip (LAN, including Face ID) | ≤ 1.5 s | | | | | unverified | iPhone LAN approval, owner procedure after T22 |
| P21 | iPhone approval round-trip (off-LAN, cellular) | ≤ 3 s | | | | | unverified | iPhone cellular approval, owner procedure after T22 |
| P22 | iPhone notification delivery (event → banner) | ≤ 800 ms | | | | | unverified | iPhone notification, owner procedure after T22 |
| P23 | Off-LAN link establishment (QUIC, hole punch) | ≤ 2 s | | | | | unverified | off-LAN QUIC, owner procedure after T22 |
| P24 | Project discovery (100 repos under roots) | ≤ 500 ms | | | | | unverified | discover_repositories is not linked into knoblerd and has no CLI |
| P25 | Duplicate detection (root-commit fingerprint) | ≤ 2 ms per repo | | | | | unverified | detect_duplicates is not linked into knoblerd and has no CLI |
| P26 | Academy lesson generation (3 depths) | ≤ 2 s | | | | | unverified | academy lesson generation has no CLI; the academy test is not a timer |
| P27 | Memory write + FTS5 index (1 KB) | ≤ 5 ms | | | | | unverified | MemoryStore::write is not in the daemon and has no CLI |
| P28 | Router decision (cached stats) | ≤ 1 ms | | | | | unverified | knobler-learn implements Router::choose and router-ab corpus evaluation, but neither exposes an isolated cached-decision latency benchmark |
| P29 | Compounding loop proposal creation | ≤ 500 ms | | | | | unverified | compounding proposal has no CLI; the compounding test is not a timer |
| P30 | Technology intelligence weekly run | ≤ 30 s | | | | | unverified | knobler-learn Intel::run_cycle exists; its builtin test times baseline plus not-modified cycles together, not one isolated weekly run |
| P31 | Selftest full dry run (8 simulated tasks) | ≤ 45 s | | | | | unverified | devloop.py selftest unavailable inside supervised sandbox (exit 1: nested sandbox-exec / .knobler-dev Operation not permitted) |
| P32 | Probe fitness (one model, one task) | ≤ 90 s | | | | | unverified | devloop.py probe calls a provider CLI and can spend quota; not run |
| P33 | CI build + tests (no device) | ≤ 120 s | fast | 101.719 | 102.043 | 3 | median met; p95 <= 2x median | sh scripts/ci.sh --fast (local CI build + tests) |
| P34 | Memory RSS (daemon idle) | ≤ 80 MB | | | | | unverified | ps unavailable in this environment: PermissionError: [Errno 1] Operation not permitted: 'ps' |
| P35 | Memory RSS (daemon + 2 workers, idle) | ≤ 200 MB | | | | | unverified | the daemon has no worker process to add; run.start is policy_denied |
| P36 | SQLite journal size (1000 steps) | ≤ 20 MB | after-1000-steps | 4.281 | 4.281 | 3 | median met; p95 <= 2x median | sum of store/journal.sqlite3 and its -wal and -shm after 1000 project.create calls, daemon still up |
| P37 | Secret egress scan (1 MB payload) | ≤ 20 ms | release | 1.940 | 1.950 | 3 | median met; p95 <= 2x median | SecretScanner::scan_bytes on the 1 MiB payload inside redact_acceptance, release build, the test's own 3 repetitions |
| P38 | Step snapshot to a hidden ref (10k-file repository, 20 changed files) | ≤ 150 ms | | | | | unverified | step snapshot is not implemented (run.rewind is policy_denied) |
| P39 | Rewind a run to an earlier step (same repository) | ≤ 1 s | | | | | unverified | rewind is not implemented (run.rewind is policy_denied) |
| P40 | Context pack build (10k-file repository, warm index) | ≤ 300 ms | | | | | unverified | knobler-context has no context-pack builder (T49 open) |

## Benchmark suite B1–B12

Defined in the research evaluation section (verified completion, latency, CPU/RAM, provider switch, recovery, persistence, permission enforcement, false DONE, offline, outbound destinations, parallel worktrees, adapter size and time to hello). Reference systems were not run.

| ID | What was measured | Unit | Median | p95 | Samples | Knobler | OpenHands | Codex CLI | T3 Code |
|---|---|---|---|---|---|---|---|---|---|
| B1 | 20 generated fixtures (bugfix, feature, refactor) with a hidden assert. oracle_done is the correct patch. false_done is a success comment that leaves the bug. Knobler and the reference systems did not attempt the tasks | count | oracle_done median 20 p95 20; false_done median 0 p95 0 |  | 6 | scorer only; agent completion unverified | unverified | unverified | unverified |
| B2 | time to first subscribed event (same samples as P04). Time to a settled 6-step journal is phase settled. Agent time-to-DONE is unverified (run.start is policy_denied) | ms | first_event_cold median 48.166 p95 48.316; first_event_warm median 49.572 p95 50.985; settled_6_steps median 21.780 p95 25.818 |  | 66 | measured | unverified | unverified | unverified |
| B3 | ps rss and %cpu every 0.2s during the 1000-step journal; /usr/bin/time -l max RSS is phase time_l_maxrss; ps unavailable in this environment | MB | 4.062 | 4.062 | 3 | measured | unverified | unverified | unverified |
| B4 | no worker to kill; run.start is policy_denied, so provider failover was not measured |  |  |  |  | unverified | unverified | unverified | unverified |
| B5 | kill -9 knoblerd after journal step 3 of 6, restart, retry the same op_id, finish steps 4-6. duplicate_reps counts reps whose event seq was not exactly 1..6 | ms | restart_after_kill median 12.967 p95 13.517; engine_kill9_ms median 14306.468 p95 16246.863 |  | 6 | measured | unverified | unverified | unverified |
| B6 | persistence across reboot was not run |  |  |  |  | unverified | unverified | unverified | unverified |
| B7 | knobler-sandbox-probe returned UNAVAILABLE (kernel refused the profile or the scratch under $HOME was not writable, often inside another sandbox). Nothing was run unconfined | count |  |  |  | unverified | unverified | unverified | unverified |
| B8 | knobler-gates false_success: 10 seeded false-success claims. The test fails unless DONE stays 0. Wall time is the suite, DONE count is the result | count | done median 0 p95 0; suite_ms median 1863.704 p95 1986.615 |  | 6 | 0 DONE | unverified | unverified | unverified |
| B9 | local-model live run via knobler-providers live (ollama qwen2.5-coder:1.5b) failed (exits [1, 1, 1], SUITE FAIL); replay verify PASS. Cause unverified: inspect the B9_live log, diagnose the provider error and re-run in an eligible local-model environment | ms |  |  |  | unverified | unverified | unverified | unverified |
| B10 | outbound non-loopback destinations of knoblerd via lsof -nP -a -p PID -i across doctor, events and journal load (9 samples; 9 loopback sockets observed) | count | 0 | 0 | 9 | 0 non-loopback | unverified | unverified | unverified |
| B11 | parallel git commits in 4 and 8 worktrees (disjoint files) and 8 writers on one file. This is git itself; knobler-projects has no CLI. conflict phase is the count of merges that conflicted (disjoint must be 0, same-file must be >0) | ms | workers_4 median 29.077 p95 30.865; workers_8 median 43.687 p95 45.031; conflict_merges median 7.000 p95 7.000 |  | 9 | git primitive only | unverified | unverified | unverified |
| B12 | time from knoblerd spawn (--adapter sim:success) until the first local.doctor reports adapter_ok; LOC is the sim adapter sources; sim adapter physical lines 755 | ms | 26.985 | 30.316 | 3 | measured | unverified | unverified | unverified |

## CI perf smoke (PERF-01)

- `validate`: median 0.064 s, p95 0.078 s (3 samples; scripts/perf_smoke.py, plan.py validate, budget 30s)

## Fixtures

- sim_adapter_sources_sha256: `c5b9b7cf4c4bbb928fa38ba58d4204187f56e151179d8af28d0813404fdf77ba`
- bench_py_sha256: `a0fa85bfa054014726bed5c9a8b56e949c5ad3fac3a1e5b3a819833abc9a9449`
- P03_request_sha256: `83fd09565f8ee36a1bf936278ce2432ac11bda308ddbc7a33766cbb8d7df055e`
- P08_request_sha256: `1d3a59a2af77e6ddd50755a9e5e957e34f7453dc99a70fd75385d0ca908bfd60`
- P18_script_sha256: `4afcc17c183ac66a65a7313693934bbf4d6118034864d559f29d8921a2d3e367`
- B1_corpus_sha256: `63bc9235dc0dc05ee8445b47766de319fd693456f860fc0d2deeaf063105922d`
- B11_layout_sha256: `63bcc99f724dba9eb15b679cb756c510a3bfad12dfcd0990287c715e00d35531`

## Offline connection list (CORE-07)

Non-loopback sockets of knoblerd (`lsof -nP -a -p PID -i`), sampled during doctor, event delivery and journal load: **0**.
Status: verified: 0 non-loopback sockets across 9 lsof samples (9 loopback sockets observed).

Loopback sockets seen (9 total, showing 8):

- `knoblerd 1200 owner    7u  IPv4 0x11f17607a6f3e444      0t0  TCP 127.0.0.1:53301 (LISTEN)`
- `knoblerd 1210 owner    7u  IPv4 0x571b11ccc6c7c4f7      0t0  TCP 127.0.0.1:53302 (LISTEN)`
- `knoblerd 1219 owner    7u  IPv4 0x1699202debe9a716      0t0  TCP 127.0.0.1:53303 (LISTEN)`
- `knoblerd 1234 owner    7u  IPv4 0x8b050e5b224a53ce      0t0  TCP 127.0.0.1:53307 (LISTEN)`
- `knoblerd 1246 owner    7u  IPv4 0x571b11ccc6c7c4f7      0t0  TCP 127.0.0.1:53308 (LISTEN)`
- `knoblerd 1276 owner    7u  IPv4 0x542d987cf3607239      0t0  TCP 127.0.0.1:53309 (LISTEN)`
- `knoblerd 1322 owner    7u  IPv4 0x571b11ccc6c7c4f7      0t0  TCP 127.0.0.1:53310 (LISTEN)`
- `knoblerd 3533 owner    7u  IPv4 0x1699202debe9a716      0t0  TCP 127.0.0.1:53311 (LISTEN)`

Network disabled at the OS: unverified: this session is already sandboxed and cannot apply a second profile (sandbox-exec exit 71: sandbox-exec: sandbox_apply: Operation not permitted).
History after restart: pass: project.get after kill -9 returned rev 3 and the Hebrew name.
Evidence file after restart: pass: evidence-marker.txt hash unchanged across kill -9.
Local model: unverified: knobler-providers live ollama qwen2.5-coder:1.5b failed (exits [1, 1, 1], SUITE FAIL; cause unverified from the captured output); replay verify PASS; non-loopback ollama lines 0.

## Owner procedure (after T22)

1. Reboot. Run `python3 tests/bench/bench.py --out cold.json` before opening anything else, then run it again for warm. The rows above are process-cold and process-warm only.
2. iPhone P20–P23 on the T22 build, three repetitions, in-app timestamps, median and p95.
3. OpenHands, Codex CLI and T3 Code on the fixture hashes above, three repetitions, median and p95 per system. Do not invent the numbers.
4. T34 interactive measurements (keystroke-to-glyph, RTL caret, IME, clipboard, VoiceOver, cold load, memory) for P11 and P13–P16. P19 is the Mac live preview.
5. P10 and P32 use a real provider and are not run here (quota). P06, P07, P09, P12, P24–P30, P35 and P38–P40 have no exact target measurement entrypoint on this revision; the reason is in the table.

## Misses

These are defects. No ADR covers them.

- P04 process-cold: MISS median; p95 <= 2x median (median 48.166, limit ≤ 3 ms)
- P04 process-warm: MISS median; p95 <= 2x median (median 49.572, limit ≤ 3 ms)
- P05 process-cold: MISS median; p95 <= 2x median (median 3.596, limit ≤ 2 ms)
- P05 process-warm: MISS median; p95 <= 2x median (median 3.916, limit ≤ 2 ms)


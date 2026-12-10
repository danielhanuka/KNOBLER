# KNOBLER 3.0 — Performance targets

Measured on the owner's Mac (M3 Pro, 18 GB, macOS 27.2.1) and iPhone (iOS 26). Each target is the **median** of 3 repetitions; p95 must not exceed 2× median. Warm = service and model already running; cold = first launch after reboot.

| ID | Metric | Target (median) | Phase |
|---|---|---|---|
| P01 | Daemon cold start (launchd → ready on Unix socket) | ≤ 800 ms | 1 |
| P02 | Daemon warm start | ≤ 150 ms | 1 |
| P03 | KCP command round-trip (local socket, no provider) | ≤ 5 ms | 1 |
| P04 | Event delivery latency (Unix socket → client) | ≤ 3 ms | 1 |
| P05 | SQLite journal write + fsync (single row, WAL) | ≤ 2 ms | 1 |
| P06 | Export 100 MB project (online backup) | ≤ 3 s | 1 |
| P07 | Restore 100 MB project into empty root | ≤ 4 s | 1 |
| P08 | Sim provider task (no real inference) | ≤ 200 ms | 1 |
| P09 | Manager plan proposal (sim provider) | ≤ 1 s | 2 |
| P10 | Manager plan proposal (real provider, first token) | ≤ 3 s | 2 |
| P11 | Hebrew chat render (Surface Kit, 1 KB message) | ≤ 8 ms | 2 |
| P12 | Hebrew search FTS5 (10k docs, niqqud-insensitive) | ≤ 15 ms | 3 |
| P13 | Code editor keystroke-to-glyph (median, warm) | ≤ 16 ms | 4 |
| P14 | Code editor keystroke-to-glyph (p95, cold) | ≤ 50 ms | 4 |
| P15 | RTL caret movement across direction boundary | ≤ 8 ms | 4 |
| P16 | Diff render (1 KB unified diff, Hebrew+English) | ≤ 12 ms | 4 |
| P17 | Terminal PTY spawn + first output | ≤ 100 ms | 4 |
| P18 | Terminal scrollback 10k lines | ≤ 20 ms | 4 |
| P19 | Live preview reload on file change | ≤ 200 ms | 4 |
| P20 | iPhone approval round-trip (LAN, including Face ID) | ≤ 1.5 s | 6 |
| P21 | iPhone approval round-trip (off-LAN, cellular) | ≤ 3 s | 6 |
| P22 | iPhone notification delivery (event → banner) | ≤ 800 ms | 6 |
| P23 | Off-LAN link establishment (QUIC, hole punch) | ≤ 2 s | 6 |
| P24 | Project discovery (100 repos under roots) | ≤ 500 ms | 3 |
| P25 | Duplicate detection (root-commit fingerprint) | ≤ 2 ms per repo | 3 |
| P26 | Academy lesson generation (3 depths) | ≤ 2 s | 7 |
| P27 | Memory write + FTS5 index (1 KB) | ≤ 5 ms | 3 |
| P28 | Router decision (cached stats) | ≤ 1 ms | 7 |
| P29 | Compounding loop proposal creation | ≤ 500 ms | 7 |
| P30 | Technology intelligence weekly run | ≤ 30 s | 8 |
| P31 | Selftest full dry run (8 simulated tasks) | ≤ 45 s | 0 |
| P32 | Probe fitness (one model, one task) | ≤ 90 s | 0 |
| P33 | CI build + tests (no device) | ≤ 120 s | 1+ |
| P34 | Memory RSS (daemon idle) | ≤ 80 MB | 1 |
| P35 | Memory RSS (daemon + 2 workers, idle) | ≤ 200 MB | 2 |
| P36 | SQLite journal size (1000 steps) | ≤ 20 MB | 1 |
| P37 | Secret egress scan (1 MB payload) | ≤ 20 ms | 2 |
| P38 | Step snapshot to a hidden ref (10k-file repository, 20 changed files) | ≤ 150 ms | 3 |
| P39 | Rewind a run to an earlier step (same repository) | ≤ 1 s | 3 |
| P40 | Context pack build (10k-file repository, warm index) | ≤ 300 ms | 3 |

All targets must be measured and recorded in `BENCHMARK_RESULTS.md` before G8. Misses are defects or owner-approved ADRs.

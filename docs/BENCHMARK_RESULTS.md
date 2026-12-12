# Benchmark results

The phase 0 baseline had no measurements. T92 has since run the benchmark suite once; the full table, hardware, revision and conditions are in [`evidence/T92/BENCHMARK_RESULTS.md`](../evidence/T92/BENCHMARK_RESULTS.md) (Apple M3 Pro, 3 repetitions, process-warm and process-cold; cold after reboot not run). Summary of that run: P01 to P03, P08, P17 and P18 met their targets by median; **P04 (event delivery, about 49 ms against 3 ms) and P05 (journal write with fsync, about 3.9 ms against 2 ms) missed** and need a fix or an owner-approved ADR; P06, P07, P09 to P16, P19 to P24 are unverified. The table below remains the per-ID status by group and is not a measurement. Proposed targets and repetition rules live in [PERFORMANCE_TARGETS](PERFORMANCE_TARGETS.md). D-05 leaves target approval open pending the target-device baseline. [Owner decisions](DECISIONS.md)

| Target IDs | Baseline status |
|---|---|
| P01–P08 | Unverified. Core daemon, persistence, backup and simulator. |
| P09–P19 | Unverified. Manager, Hebrew rendering and retrieval, editor, terminal and preview. |
| P20–P23 | Unverified. iPhone approval and transport. |
| P24 and later | Unverified. Project, learning, tooling and resource measurements. |

For each completed run, record the target ID, revision, device and OS, provider or simulator, fixture hash, exact command or device steps, warm or cold conditions, units, sample count, median and p95. Record the percentile method with the raw samples, RSS or first-token latency where applicable, the result against the current target, and the evidence path. Keep comparisons on the same workload and identify changed conditions.

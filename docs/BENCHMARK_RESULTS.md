# Benchmark results

The phase 0 documentation baseline has no measured product performance results. Proposed targets and repetition rules live in [PERFORMANCE_TARGETS](PERFORMANCE_TARGETS.md). D-05 leaves target approval open pending the target-device baseline. [Owner decisions](DECISIONS.md)

| Target IDs | Baseline status |
|---|---|
| P01–P08 | Unverified. Core daemon, persistence, backup and simulator. |
| P09–P19 | Unverified. Manager, Hebrew rendering and retrieval, editor, terminal and preview. |
| P20–P23 | Unverified. iPhone approval and transport. |
| P24 and later | Unverified. Project, learning, tooling and resource measurements. |

For each completed run, record the target ID, revision, device and OS, provider or simulator, fixture hash, exact command or device steps, warm or cold conditions, units, sample count, median and p95. Record the percentile method with the raw samples, RSS or first-token latency where applicable, the result against the current target, and the evidence path. Keep comparisons on the same workload and identify changed conditions.

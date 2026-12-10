use std::{fs::File, io};

use crate::record;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Metric {
    DaemonColdStart,
    DaemonWarmStart,
    KcpRoundTrip,
    EventDelivery,
    JournalWrite,
    Export100Mb,
    Restore100Mb,
    SimTask,
    CiBuildAndTest,
    IdleRss,
    Journal1000Steps,
}

impl Metric {
    // Timing samples use microseconds. Size samples use bytes.
    const BUDGETS: [(Self, u64); 11] = [
        (Self::DaemonColdStart, 800_000),
        (Self::DaemonWarmStart, 150_000),
        (Self::KcpRoundTrip, 5_000),
        (Self::EventDelivery, 3_000),
        (Self::JournalWrite, 2_000),
        (Self::Export100Mb, 3_000_000),
        (Self::Restore100Mb, 4_000_000),
        (Self::SimTask, 200_000),
        (Self::CiBuildAndTest, 120_000_000),
        (Self::IdleRss, 80_000_000),
        (Self::Journal1000Steps, 20_000_000),
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Cold,
    Warm,
}

/// Trusted CI fixture adapter. Cold and warm setup belong to the adapter.
/// Each invocation must collect three independent samples for that metric and phase.
pub trait PerformanceProbe {
    fn samples(&mut self, metric: Metric, phase: Phase) -> io::Result<[u64; 3]>;
}

pub(super) fn verify(probe: &mut impl PerformanceProbe, evidence: &mut File) -> io::Result<()> {
    for (metric, limit) in Metric::BUDGETS {
        let phases: &[_] = match metric {
            Metric::DaemonColdStart => &[Phase::Cold],
            Metric::DaemonWarmStart => &[Phase::Warm],
            _ => &[Phase::Cold, Phase::Warm],
        };
        for &phase in phases {
            let name = format!("perf-smoke {metric:?} {phase:?}");
            let result = probe
                .samples(metric, phase)
                .map_err(|_| io::Error::other("measurement unavailable"))
                .and_then(|mut samples| {
                    samples.sort_unstable();
                    // Nearest-rank p95 for three observations is the maximum.
                    let [_, median, p95] = samples;
                    let detail =
                        format!("samples={samples:?} median={median} p95={p95} limit={limit}");
                    if median <= limit && p95 <= median.saturating_mul(2) {
                        Ok(detail)
                    } else {
                        Err(io::Error::other(detail))
                    }
                });
            record(evidence, &name, result)?;
        }
    }
    Ok(())
}

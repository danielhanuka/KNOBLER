//! Learned router (LRN-03, T82).
//!
//! The router learns from verified outcomes recorded per provider and task family (the rows T45
//! writes). It never spends money: only candidates flagged zero-cost are ever returned, and
//! exploration draws from the same set. The fixed-rule baseline stays the fallback and is the
//! only choice until a sample minimum is met *and* the benchmark in [`bench`] shows a gain.
//! The owner's session model choice is never overridden.

pub mod bench;

use std::collections::BTreeMap;

pub use bench::{BenchConfig, BenchReport, Decision, Task, evaluate, parse_tasks};

/// One recorded, gate-verified (or failed) attempt of a provider on a task family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub provider: String,
    pub family: String,
    /// True only when the gate runner landed the result.
    pub verified: bool,
    pub wall_ms: u64,
    pub rework: u32,
    pub quota_units: u32,
    /// `-` when verified, else a stable token such as `gate-fail`.
    pub failure_mode: String,
}

/// An adapter the dispatch gate offers for this decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub adapter: String,
    /// Proven zero-cost by the dispatch gate. Anything else is dropped.
    pub zero_cost: bool,
    /// Remaining share of the current quota window in basis points, when known.
    pub quota_remaining_bp: Option<u32>,
}

impl Candidate {
    pub fn free(adapter: &str) -> Self {
        Self {
            adapter: adapter.to_string(),
            zero_cost: true,
            quota_remaining_bp: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The owner pinned a session model.
    Pinned,
    /// Learned provider beat the baseline with enough evidence.
    Learned,
    /// Fixed rules: not enough evidence, no proven gain, or the router is not adopted.
    Baseline,
    /// The baseline was not eligible; best eligible adapter chosen instead.
    BaselineIneligible,
    /// Exploration among under-sampled zero-cost adapters.
    Explore,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub adapter: String,
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteError {
    /// No zero-cost candidate exists. Dispatch must block; there is no paid fallback.
    NoEligible,
}

#[derive(Clone, Debug)]
pub struct Query<'a> {
    pub family: &'a str,
    pub candidates: &'a [Candidate],
    /// The fixed-rule choice for this family.
    pub baseline: &'a str,
    /// Owner's session model choice, if any.
    pub pinned: Option<&'a str>,
    /// A long step avoids providers near the end of their quota window.
    pub long_step: bool,
}

#[derive(Clone, Debug)]
pub struct RouterConfig {
    /// Minimum rows per provider and family cell before the cell is trusted.
    pub min_samples: u32,
    /// Explore on every n-th decision; 0 disables exploration.
    pub explore_every: u32,
    /// Quota share (bp) below which a provider is skipped for long steps.
    pub low_quota_bp: u32,
}

impl Default for RouterConfig {
    fn default() -> Self {
        Self {
            min_samples: 10,
            explore_every: 0,
            low_quota_bp: 1_000,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Cell {
    total: u32,
    verified: u32,
    quota: u64,
    rework: u64,
}

/// Router state: outcome tallies plus the adoption gate.
#[derive(Clone, Debug)]
pub struct Router {
    config: RouterConfig,
    cells: BTreeMap<(String, String), Cell>,
    adopted: bool,
    decisions: u64,
}

impl Router {
    /// A router starts on the baseline. It must be adopted by a benchmark win.
    pub fn new(config: RouterConfig) -> Self {
        Self {
            config,
            cells: BTreeMap::new(),
            adopted: false,
            decisions: 0,
        }
    }

    pub fn record(&mut self, outcome: &Outcome) {
        let cell = self
            .cells
            .entry((outcome.provider.clone(), outcome.family.clone()))
            .or_default();
        cell.total += 1;
        cell.verified += u32::from(outcome.verified);
        cell.quota += u64::from(outcome.quota_units);
        cell.rework += u64::from(outcome.rework);
    }

    pub fn record_all<'a>(&mut self, outcomes: impl IntoIterator<Item = &'a Outcome>) {
        for outcome in outcomes {
            self.record(outcome);
        }
    }

    /// (verified, total) for a provider and family.
    pub fn tally(&self, provider: &str, family: &str) -> (u32, u32) {
        self.cells
            .get(&(provider.to_string(), family.to_string()))
            .map_or((0, 0), |c| (c.verified, c.total))
    }

    pub fn is_adopted(&self) -> bool {
        self.adopted
    }

    /// Adopt the learned policy only when the benchmark says so; otherwise stay on the baseline.
    pub fn apply_benchmark(&mut self, report: &BenchReport) {
        self.adopted = report.decision == Decision::Adopt;
    }

    /// Lower bound of the 95% Wilson interval for the verified rate of a cell.
    fn lower_bound(&self, provider: &str, family: &str) -> Option<f64> {
        let (v, t) = self.tally(provider, family);
        (t >= self.config.min_samples && t > 0).then(|| wilson_lower(v, t))
    }

    fn rate(&self, provider: &str, family: &str) -> Option<f64> {
        let (v, t) = self.tally(provider, family);
        (t >= self.config.min_samples && t > 0).then(|| f64::from(v) / f64::from(t))
    }

    fn mean_quota(&self, provider: &str, family: &str) -> f64 {
        self.cells
            .get(&(provider.to_string(), family.to_string()))
            .filter(|c| c.total > 0)
            .map_or(f64::MAX, |c| c.quota as f64 / f64::from(c.total))
    }

    /// Choose an adapter. Only zero-cost candidates are ever returned.
    pub fn choose(&mut self, query: &Query<'_>) -> Result<Choice, RouteError> {
        let eligible: Vec<&Candidate> = query.candidates.iter().filter(|c| c.zero_cost).collect();
        if eligible.is_empty() {
            return Err(RouteError::NoEligible);
        }
        self.decisions += 1;
        if let Some(pinned) = query.pinned {
            return match eligible.iter().find(|c| c.adapter == pinned) {
                Some(c) => Ok(choice(&c.adapter, Reason::Pinned)),
                None => Err(RouteError::NoEligible),
            };
        }
        let usable: Vec<&Candidate> = eligible
            .iter()
            .copied()
            .filter(|c| {
                !(query.long_step
                    && c.quota_remaining_bp
                        .is_some_and(|bp| bp < self.config.low_quota_bp))
            })
            .collect();
        let pool = if usable.is_empty() {
            &eligible
        } else {
            &usable
        };
        let baseline_ok = pool.iter().any(|c| c.adapter == query.baseline);

        if self.config.explore_every > 0
            && self.decisions % u64::from(self.config.explore_every) == 0
        {
            let pick = pool
                .iter()
                .filter(|c| self.tally(&c.adapter, query.family).1 < self.config.min_samples)
                .min_by_key(|c| self.tally(&c.adapter, query.family).1);
            if let Some(c) = pick {
                return Ok(choice(&c.adapter, Reason::Explore));
            }
        }

        let best = if self.adopted {
            let base_rate = self.rate(query.baseline, query.family);
            pool.iter()
                .filter_map(|c| {
                    self.lower_bound(&c.adapter, query.family)
                        .map(|lb| (c.adapter.as_str(), lb))
                })
                .max_by(|a, b| {
                    a.1.total_cmp(&b.1).then_with(|| {
                        // Cheaper quota wins ties; then name order for determinism.
                        self.mean_quota(b.0, query.family)
                            .total_cmp(&self.mean_quota(a.0, query.family))
                            .then_with(|| b.0.cmp(a.0))
                    })
                })
                .filter(|(adapter, lb)| {
                    *adapter != query.baseline && base_rate.is_some_and(|b| *lb > b)
                })
        } else {
            None
        };
        if let Some((adapter, _)) = best {
            return Ok(choice(adapter, Reason::Learned));
        }
        if baseline_ok {
            return Ok(choice(query.baseline, Reason::Baseline));
        }
        // Baseline not eligible: best known eligible adapter, else the first one.
        let fallback = pool
            .iter()
            .filter_map(|c| {
                self.lower_bound(&c.adapter, query.family)
                    .map(|lb| (c.adapter.as_str(), lb))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(a, _)| a)
            .unwrap_or(pool[0].adapter.as_str());
        Ok(choice(fallback, Reason::BaselineIneligible))
    }
}

fn choice(adapter: &str, reason: Reason) -> Choice {
    Choice {
        adapter: adapter.to_string(),
        reason,
    }
}

/// Lower bound of the 95% Wilson score interval.
pub fn wilson_lower(verified: u32, total: u32) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let n = f64::from(total);
    let p = f64::from(verified) / n;
    let z = 1.96_f64;
    let denom = 1.0 + z * z / n;
    let centre = p + z * z / (2.0 * n);
    let margin = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt();
    ((centre - margin) / denom).max(0.0)
}

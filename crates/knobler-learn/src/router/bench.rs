//! Internal benchmark: replay recorded outcomes (sim provider, T26) and compare the learned
//! router with the fixed-rule baseline on held-out tasks. Nothing here calls a provider.

use std::collections::BTreeMap;

use super::{Candidate, Outcome, Query, Router, RouterConfig};

/// One recorded task: the outcome each provider produced on identical work.
#[derive(Clone, Debug)]
pub struct Task {
    pub family: String,
    pub outcomes: BTreeMap<String, Outcome>,
}

#[derive(Clone, Debug)]
pub struct BenchConfig {
    pub router: RouterConfig,
    /// Every n-th task (index % n == n-1) is held out for testing. Must be >= 2.
    pub holdout_every: usize,
    /// Learned verified rate must beat the baseline by more than this to be adopted.
    pub min_gain: f64,
}

impl Default for BenchConfig {
    fn default() -> Self {
        Self {
            router: RouterConfig::default(),
            holdout_every: 3,
            min_gain: 0.02,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Adopt,
    StayOnBaseline,
}

#[derive(Clone, Debug)]
pub struct BenchReport {
    pub train_tasks: usize,
    pub test_tasks: usize,
    pub baseline_verified: u32,
    pub learned_verified: u32,
    pub baseline_rate: f64,
    pub learned_rate: f64,
    pub decision: Decision,
}

impl BenchReport {
    pub fn render(&self) -> String {
        format!(
            "train={} test={} baseline={}/{} ({:.4}) learned={}/{} ({:.4}) decision={}",
            self.train_tasks,
            self.test_tasks,
            self.baseline_verified,
            self.test_tasks,
            self.baseline_rate,
            self.learned_verified,
            self.test_tasks,
            self.learned_rate,
            match self.decision {
                Decision::Adopt => "adopt",
                Decision::StayOnBaseline => "stay-on-baseline",
            }
        )
    }
}

/// Train on the non-held-out tasks, then replay the held-out ones through the baseline and the
/// learned router. A chosen provider with no recorded outcome counts as unverified. The learned
/// router is adopted only on a gain above `min_gain` with no family worse than baseline.
pub fn evaluate(
    tasks: &[Task],
    baselines: &BTreeMap<String, String>,
    zero_cost: &[String],
    config: &BenchConfig,
) -> BenchReport {
    let every = config.holdout_every.max(2);
    let mut router = Router::new(config.router.clone());
    let (mut train, mut test) = (0, Vec::new());
    for (index, task) in tasks.iter().enumerate() {
        if index % every == every - 1 {
            test.push(task);
        } else {
            train += 1;
            router.record_all(task.outcomes.values());
        }
    }
    // Replay with the learned policy switched on; exploration is off during measurement.
    let mut trial = router.clone();
    trial.adopted = true;
    trial.config.explore_every = 0;

    let candidates: Vec<Candidate> = zero_cost.iter().map(|a| Candidate::free(a)).collect();
    let verified =
        |task: &Task, provider: &str| task.outcomes.get(provider).is_some_and(|o| o.verified);
    let (mut base_ok, mut learned_ok) = (0u32, 0u32);
    let mut per_family: BTreeMap<&str, (i64, i64)> = BTreeMap::new();
    for task in &test {
        let Some(baseline) = baselines.get(&task.family) else {
            continue;
        };
        let query = Query {
            family: &task.family,
            candidates: &candidates,
            baseline,
            pinned: None,
            long_step: false,
        };
        let learned = trial
            .choose(&query)
            .map(|c| c.adapter)
            .unwrap_or_else(|_| baseline.clone());
        let b = i64::from(verified(task, baseline));
        let l = i64::from(verified(task, &learned));
        base_ok += b as u32;
        learned_ok += l as u32;
        let slot = per_family.entry(&task.family).or_default();
        slot.0 += b;
        slot.1 += l;
    }
    let n = test.len();
    let rate = |v: u32| if n == 0 { 0.0 } else { f64::from(v) / n as f64 };
    let (baseline_rate, learned_rate) = (rate(base_ok), rate(learned_ok));
    let regressed = per_family.values().any(|(b, l)| l < b);
    let decision = if n > 0 && learned_rate > baseline_rate + config.min_gain && !regressed {
        Decision::Adopt
    } else {
        Decision::StayOnBaseline
    };
    BenchReport {
        train_tasks: train,
        test_tasks: n,
        baseline_verified: base_ok,
        learned_verified: learned_ok,
        baseline_rate,
        learned_rate,
        decision,
    }
}

/// Parse recorded outcomes: tab-separated `task_id family provider verified wall_ms rework quota
/// failure` lines, `#` comments allowed. Rows sharing a task id form one [`Task`], in file order.
/// A task must have one family and at most one outcome per provider; ambiguous records are rejected.
pub fn parse_tasks(text: &str) -> Result<Vec<Task>, String> {
    let mut order: Vec<String> = vec![];
    let mut by_id: BTreeMap<String, Task> = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 8 {
            return Err(format!("line {}: expected 8 fields", n + 1));
        }
        let num = |s: &str| {
            s.parse::<u64>()
                .map_err(|_| format!("line {}: bad number", n + 1))
        };
        let outcome = Outcome {
            provider: f[2].to_string(),
            family: f[1].to_string(),
            verified: match f[3] {
                "1" | "true" => true,
                "0" | "false" => false,
                _ => return Err(format!("line {}: bad verified flag", n + 1)),
            },
            wall_ms: num(f[4])?,
            rework: num(f[5])? as u32,
            quota_units: num(f[6])? as u32,
            failure_mode: f[7].to_string(),
        };
        if !by_id.contains_key(f[0]) {
            order.push(f[0].to_string());
        }
        let task = by_id.entry(f[0].to_string()).or_insert_with(|| Task {
            family: f[1].to_string(),
            outcomes: BTreeMap::new(),
        });
        if task.family != outcome.family {
            return Err(format!(
                "line {}: inconsistent family for task {}",
                n + 1,
                f[0]
            ));
        }
        if task.outcomes.contains_key(&outcome.provider) {
            return Err(format!(
                "line {}: duplicate outcome for task {} provider {}",
                n + 1,
                f[0],
                f[2]
            ));
        }
        task.outcomes.insert(outcome.provider.clone(), outcome);
    }
    Ok(order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect())
}

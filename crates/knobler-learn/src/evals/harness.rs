//! Zero-cost deterministic eval harness and strict baseline comparison.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use super::corpus::{EvalCorpus, EvalTask, EvalWorkItem, hex};
use super::types::{
    AdapterAttestation, EvalComparison, EvalError, Result, Score, SkillVersion, non_empty,
};

/// Execution boundary for eval adapters. The harness validates both cost
/// attestations before invoking `run` even once.
pub trait EvalAdapter {
    fn attestation(&self) -> AdapterAttestation;
    fn run(&mut self, task: &EvalWorkItem, skill_artifact: &str) -> Result<String>;
}

/// Offline replay adapter for deterministic tests and local evaluation. It is
/// keyed only by public task ID and never receives hidden expected outputs.
pub struct ReplayAdapter {
    attestation: AdapterAttestation,
    outputs: BTreeMap<String, String>,
    calls: usize,
}

impl ReplayAdapter {
    pub fn new<I, K, V>(attestation: AdapterAttestation, outputs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            attestation,
            outputs: outputs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
            calls: 0,
        }
    }

    pub fn sim<I, K, V>(name: &str, outputs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self::new(AdapterAttestation::sim(name), outputs)
    }

    pub fn calls(&self) -> usize {
        self.calls
    }
}

impl EvalAdapter for ReplayAdapter {
    fn attestation(&self) -> AdapterAttestation {
        self.attestation.clone()
    }

    fn run(&mut self, task: &EvalWorkItem, _skill_artifact: &str) -> Result<String> {
        self.calls += 1;
        self.outputs.get(&task.id).cloned().ok_or_else(|| {
            EvalError::Adapter(format!(
                "replay adapter `{}` has no output for task `{}`",
                self.attestation.name, task.id
            ))
        })
    }
}

/// Stateless comparison engine.
pub struct EvalHarness;

impl EvalHarness {
    /// Run baseline and candidate against identical golden and holdout suites.
    /// Only aggregate scores leave the holdout boundary.
    #[allow(clippy::too_many_arguments)]
    pub fn compare(
        corpus: &EvalCorpus,
        baseline: &SkillVersion,
        candidate: &SkillVersion,
        baseline_adapter: &mut dyn EvalAdapter,
        candidate_adapter: &mut dyn EvalAdapter,
        comparison_id: &str,
        order: u64,
        recorded_at: &str,
    ) -> Result<EvalComparison> {
        non_empty(comparison_id, "comparison_id")?;
        non_empty(recorded_at, "recorded_at")?;
        if baseline.skill_id != candidate.skill_id || baseline.skill_id.is_empty() {
            return Err(EvalError::Validation(
                "baseline and candidate must belong to one named skill".into(),
            ));
        }
        if baseline.version == candidate.version {
            return Err(EvalError::Validation(
                "baseline and candidate versions must differ".into(),
            ));
        }
        validate_artifact(baseline)?;
        validate_artifact(candidate)?;
        if baseline.artifact_sha256 == candidate.artifact_sha256 {
            return Err(EvalError::Validation(
                "a skill proposal must change the artifact".into(),
            ));
        }

        // Fail closed before either adapter can perform work.
        let baseline_attestation = baseline_adapter.attestation();
        let candidate_attestation = candidate_adapter.attestation();
        baseline_attestation.validate_zero_cost()?;
        candidate_attestation.validate_zero_cost()?;

        let golden_baseline = run_suite(corpus, &corpus.golden, baseline, baseline_adapter)?;
        let holdout_baseline = run_suite(corpus, &corpus.holdout, baseline, baseline_adapter)?;
        let golden_candidate = run_suite(corpus, &corpus.golden, candidate, candidate_adapter)?;
        let holdout_candidate = run_suite(corpus, &corpus.holdout, candidate, candidate_adapter)?;

        Ok(EvalComparison {
            comparison_id: comparison_id.into(),
            skill_id: candidate.skill_id.clone(),
            candidate_version: candidate.version.clone(),
            candidate_sha256: candidate.artifact_sha256.clone(),
            baseline_version: baseline.version.clone(),
            baseline_sha256: baseline.artifact_sha256.clone(),
            corpus_sha256: corpus.digest().to_owned(),
            golden_candidate,
            golden_baseline,
            holdout_candidate,
            holdout_baseline,
            candidate_adapter: candidate_attestation,
            baseline_adapter: baseline_attestation,
            order,
            recorded_at: recorded_at.into(),
        })
    }
}

fn validate_artifact(version: &SkillVersion) -> Result<()> {
    non_empty(&version.version, "skill version")?;
    if version.artifact.trim().is_empty() || version.artifact.len() > 1024 * 1024 {
        return Err(EvalError::Validation(
            "skill artifact must be non-empty and at most 1 MiB".into(),
        ));
    }
    let actual = artifact_digest(&version.artifact);
    if actual != version.artifact_sha256 {
        return Err(EvalError::Validation(format!(
            "artifact digest mismatch for {}/{}",
            version.skill_id, version.version
        )));
    }
    Ok(())
}

fn run_suite(
    _corpus: &EvalCorpus,
    tasks: &[EvalTask],
    subject: &SkillVersion,
    adapter: &mut dyn EvalAdapter,
) -> Result<Score> {
    let total = u32::try_from(tasks.len())
        .map_err(|_| EvalError::Validation("too many eval tasks".into()))?;
    let mut passed = 0u32;
    for task in tasks {
        let output = adapter.run(&task.work, &subject.artifact)?;
        if task.passes(&output) {
            passed = passed
                .checked_add(1)
                .ok_or_else(|| EvalError::Validation("eval pass count overflow".into()))?;
        }
    }
    Ok(Score { passed, total })
}

pub fn artifact_digest(artifact: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER skill artifact v1\0");
    hasher.update((artifact.len() as u64).to_be_bytes());
    hasher.update(artifact.as_bytes());
    format!("sha256:{}", hex(&hasher.finalize()))
}

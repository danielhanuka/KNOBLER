//! Golden and holdout fixture loading with a deliberately narrow public view.
//!
//! Proposal/tuning code may call [`EvalCorpus::golden_tasks`], which returns
//! prompts without expected outputs. Holdout tasks and all hidden assertions
//! remain private to this module and the harness.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use knobler_proto::Value;
use sha2::{Digest, Sha256};

use super::types::{EvalError, Result, non_empty};

/// Public task input supplied to an eval adapter. It contains no expected
/// output, so a replay/model adapter cannot inspect hidden tests.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvalWorkItem {
    pub id: String,
    pub family: String,
    pub prompt: String,
}

#[derive(Clone, Debug)]
enum HiddenTest {
    Exact(String),
    Contains(String),
}

impl HiddenTest {
    fn passes(&self, output: &str) -> bool {
        match self {
            Self::Exact(expected) => output == expected,
            Self::Contains(expected) => output.contains(expected),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct EvalTask {
    pub work: EvalWorkItem,
    hidden_tests: Vec<HiddenTest>,
}

impl EvalTask {
    pub fn passes(&self, output: &str) -> bool {
        self.hidden_tests.iter().all(|test| test.passes(output))
    }
}

/// Immutable golden + holdout corpus. No `Debug` implementation is provided:
/// accidentally logging the corpus must not disclose holdout fixtures.
pub struct EvalCorpus {
    pub(crate) golden: Vec<EvalTask>,
    pub(crate) holdout: Vec<EvalTask>,
    digest: String,
}

impl EvalCorpus {
    /// Load `golden.json` and `holdout.json` from an eval fixture directory.
    pub fn load(root: &Path) -> Result<Self> {
        let golden = fs::read_to_string(root.join("golden.json"))?;
        let holdout = fs::read_to_string(root.join("holdout.json"))?;
        Self::from_json(&golden, &holdout)
    }

    /// Parse both suites. The digest covers the exact source bytes of both
    /// files, binding every comparison to one immutable tuning/holdout split.
    pub fn from_json(golden: &str, holdout: &str) -> Result<Self> {
        let golden_tasks = parse_suite(golden, "golden")?;
        let holdout_tasks = parse_suite(holdout, "holdout")?;
        validate_split(&golden_tasks, &holdout_tasks)?;

        let mut hasher = Sha256::new();
        hasher.update(b"KNOBLER eval corpus v1\0");
        hash_bytes(&mut hasher, golden.as_bytes());
        hash_bytes(&mut hasher, holdout.as_bytes());
        let digest = format!("sha256:{}", hex(&hasher.finalize()));

        Ok(Self {
            golden: golden_tasks,
            holdout: holdout_tasks,
            digest,
        })
    }

    /// Tuning-visible golden prompts, with hidden assertions removed.
    pub fn golden_tasks(&self) -> Vec<EvalWorkItem> {
        self.golden.iter().map(|task| task.work.clone()).collect()
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn holdout_len(&self) -> usize {
        self.holdout.len()
    }
}

fn parse_suite(source: &str, suite: &str) -> Result<Vec<EvalTask>> {
    let value = Value::parse(source).map_err(EvalError::Codec)?;
    let object = value.as_object().map_err(EvalError::Codec)?;
    match object.get("schema") {
        Some(Value::String(schema)) if schema == "knobler-evals-v1" => {}
        _ => {
            return Err(EvalError::Validation(format!(
                "{suite} suite must use schema knobler-evals-v1"
            )));
        }
    }
    let tasks = match object.get("tasks") {
        Some(Value::Array(tasks)) => tasks,
        _ => {
            return Err(EvalError::Validation(format!(
                "{suite} suite requires a tasks array"
            )));
        }
    };
    if tasks.is_empty() {
        return Err(EvalError::Validation(format!(
            "{suite} suite must not be empty"
        )));
    }

    tasks
        .iter()
        .enumerate()
        .map(|(index, value)| parse_task(value, suite, index))
        .collect()
}

fn parse_task(value: &Value, suite: &str, index: usize) -> Result<EvalTask> {
    let object = value.as_object().map_err(EvalError::Codec)?;
    let id = string_field(object, "id", suite, index)?;
    let family = string_field(object, "family", suite, index)?;
    let prompt = string_field(object, "prompt", suite, index)?;
    non_empty(&id, "eval task id")?;
    non_empty(&family, "eval task family")?;
    non_empty(&prompt, "eval task prompt")?;

    let tests = match object.get("hidden_tests") {
        Some(Value::Array(tests)) if !tests.is_empty() => tests,
        _ => {
            return Err(EvalError::Validation(format!(
                "{suite} task {index} requires non-empty hidden_tests"
            )));
        }
    };
    let hidden_tests = tests
        .iter()
        .map(|value| {
            let object = value.as_object().map_err(EvalError::Codec)?;
            match (object.get("exact"), object.get("contains")) {
                (Some(Value::String(expected)), None) if !expected.is_empty() => {
                    Ok(HiddenTest::Exact(expected.clone()))
                }
                (None, Some(Value::String(expected))) if !expected.is_empty() => {
                    Ok(HiddenTest::Contains(expected.clone()))
                }
                _ => Err(EvalError::Validation(format!(
                    "{suite} task {index} has an invalid hidden test"
                ))),
            }
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(EvalTask {
        work: EvalWorkItem { id, family, prompt },
        hidden_tests,
    })
}

fn string_field(
    object: &knobler_proto::Object,
    key: &str,
    suite: &str,
    index: usize,
) -> Result<String> {
    match object.get(key) {
        Some(Value::String(value)) => Ok(value.clone()),
        _ => Err(EvalError::Validation(format!(
            "{suite} task {index} requires string field {key}"
        ))),
    }
}

fn validate_split(golden: &[EvalTask], holdout: &[EvalTask]) -> Result<()> {
    let mut ids = BTreeSet::new();
    for task in golden.iter().chain(holdout) {
        if !ids.insert(task.work.id.clone()) {
            return Err(EvalError::Validation(format!(
                "task ID `{}` occurs more than once or crosses the holdout boundary",
                task.work.id
            )));
        }
    }
    if golden.is_empty() || holdout.is_empty() {
        return Err(EvalError::Validation(
            "golden and holdout suites must both be non-empty".into(),
        ));
    }
    Ok(())
}

fn hash_bytes(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_be_bytes());
    hasher.update(bytes);
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

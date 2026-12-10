//! Journal-backed snapshots for the skill lifecycle.
//!
//! Every accepted command appends a complete, content-addressed snapshot to the
//! project's hash-chained journal. Large artifacts automatically use the store
//! CAS. The latest snapshot is the projection; earlier snapshots remain audit
//! history and retain every prior artifact needed for rollback.

use std::collections::{BTreeMap, BTreeSet};

use knobler_proto::{Object, Value, Wire};
use knobler_store::{Change, EntityType, Store};
use sha2::{Digest, Sha256};

use super::corpus::hex;
use super::types::{
    EvalComparison, EvalError, IndependentReview, OwnerApproval, Result, RollbackDrill,
    RollbackRecord, SkillStage, SkillVersion, TransitionRecord, encode_option, non_empty, object,
    optional, required,
};

const EVENT_KIND: &str = "learn.eval.state.v1";
const ENTITY_ID: &str = "knobler-learn-evals-v1";
const PAGE_SIZE: u32 = 512;

/// All versions and routing state for one skill.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Skill {
    pub id: String,
    pub baseline_owner: String,
    pub versions: BTreeMap<String, SkillVersion>,
    pub active_version: Option<String>,
    pub last_active: Option<String>,
    pub last_transition_order: u64,
}

impl Skill {
    pub fn version(&self, version: &str) -> Option<&SkillVersion> {
        self.versions.get(version)
    }

    pub fn versions(&self) -> impl Iterator<Item = &SkillVersion> {
        self.versions.values()
    }

    pub fn active(&self) -> Option<&SkillVersion> {
        self.active_version
            .as_ref()
            .and_then(|version| self.versions.get(version))
    }

    pub fn active_version(&self) -> Option<&str> {
        self.active_version.as_deref()
    }
}

impl Wire for Skill {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        let versions: Vec<SkillVersion> = required(object, "versions")?;
        let versions = versions
            .into_iter()
            .map(|version| (version.version.clone(), version))
            .collect();
        Ok(Self {
            id: required(object, "id")?,
            baseline_owner: required(object, "baseline_owner")?,
            versions,
            active_version: optional(object, "active_version")?,
            last_active: optional(object, "last_active")?,
            last_transition_order: required(object, "last_transition_order")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("id", self.id.encode()),
            ("baseline_owner", self.baseline_owner.encode()),
            (
                "versions",
                self.versions.values().cloned().collect::<Vec<_>>().encode(),
            ),
            ("active_version", encode_option(&self.active_version)),
            ("last_active", encode_option(&self.last_active)),
            ("last_transition_order", self.last_transition_order.encode()),
        ])
    }
}

/// Rebuildable project projection. Fields are crate-private so only guarded
/// lifecycle commands can mutate them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LifecycleState {
    pub project_id: String,
    pub revision: i64,
    pub sequence: u64,
    pub skills: BTreeMap<String, Skill>,
    pub comparisons: BTreeMap<String, EvalComparison>,
    pub reviews: BTreeMap<String, IndependentReview>,
    pub approvals: BTreeMap<String, OwnerApproval>,
    pub drills: BTreeMap<String, RollbackDrill>,
    pub used_comparisons: BTreeSet<String>,
    pub used_reviews: BTreeSet<String>,
    pub transitions: Vec<TransitionRecord>,
    pub rollbacks: Vec<RollbackRecord>,
    pub operations: BTreeSet<String>,
}

impl LifecycleState {
    pub fn new(project_id: &str) -> Self {
        Self {
            project_id: project_id.into(),
            revision: 0,
            sequence: 0,
            skills: BTreeMap::new(),
            comparisons: BTreeMap::new(),
            reviews: BTreeMap::new(),
            approvals: BTreeMap::new(),
            drills: BTreeMap::new(),
            used_comparisons: BTreeSet::new(),
            used_reviews: BTreeSet::new(),
            transitions: Vec::new(),
            rollbacks: Vec::new(),
            operations: BTreeSet::new(),
        }
    }

    pub fn skill(&self, skill_id: &str) -> Option<&Skill> {
        self.skills.get(skill_id)
    }

    pub fn comparison(&self, comparison_id: &str) -> Option<&EvalComparison> {
        self.comparisons.get(comparison_id)
    }

    pub fn comparisons(&self) -> impl Iterator<Item = &EvalComparison> {
        self.comparisons.values()
    }

    pub fn review(&self, review_id: &str) -> Option<&IndependentReview> {
        self.reviews.get(review_id)
    }

    pub fn drill(&self, drill_id: &str) -> Option<&RollbackDrill> {
        self.drills.get(drill_id)
    }

    pub fn transitions(&self) -> &[TransitionRecord] {
        &self.transitions
    }

    pub fn rollbacks(&self) -> &[RollbackRecord] {
        &self.rollbacks
    }

    /// Deterministic bounded-share routing. Ineligible tasks and tasks outside
    /// the canary bucket always use the active baseline. Shadow has no effect.
    pub fn route(&self, skill_id: &str, task_id: &str, eligible: bool) -> Option<&SkillVersion> {
        let skill = self.skills.get(skill_id)?;
        if eligible {
            if let Some(candidate) = skill
                .versions
                .values()
                .find(|version| version.stage == SkillStage::Canary)
            {
                let share = candidate.canary_basis_points.unwrap_or(0);
                if canary_bucket(skill_id, candidate, task_id) < share {
                    return Some(candidate);
                }
            }
        }
        skill.active()
    }

    pub fn ensure_fresh_operation(&self, op_id: &str) -> Result<()> {
        non_empty(op_id, "op_id")?;
        if op_id.len() > 512 {
            return Err(EvalError::Validation(
                "op_id must be at most 512 bytes".into(),
            ));
        }
        if self.operations.contains(op_id) {
            return Err(EvalError::Conflict(format!(
                "operation ID `{op_id}` was already recorded"
            )));
        }
        Ok(())
    }

    pub fn next_order(&mut self) -> Result<u64> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| EvalError::Conflict("lifecycle sequence exhausted".into()))?;
        Ok(self.sequence)
    }
}

impl Wire for LifecycleState {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object = value.as_object()?;
        let skills: Vec<Skill> = required(object, "skills")?;
        let comparisons: Vec<EvalComparison> = required(object, "comparisons")?;
        let reviews: Vec<IndependentReview> = required(object, "reviews")?;
        let approvals: Vec<OwnerApproval> = required(object, "approvals")?;
        let drills: Vec<RollbackDrill> = required(object, "drills")?;
        let used_comparisons: Vec<String> = required(object, "used_comparisons")?;
        let used_reviews: Vec<String> = required(object, "used_reviews")?;
        Ok(Self {
            project_id: required(object, "project_id")?,
            revision: 0,
            sequence: required(object, "sequence")?,
            skills: skills
                .into_iter()
                .map(|skill| (skill.id.clone(), skill))
                .collect(),
            comparisons: comparisons
                .into_iter()
                .map(|comparison| (comparison.comparison_id.clone(), comparison))
                .collect(),
            reviews: reviews
                .into_iter()
                .map(|review| (review.review_id.clone(), review))
                .collect(),
            approvals: approvals
                .into_iter()
                .map(|approval| (approval.approval_id.clone(), approval))
                .collect(),
            drills: drills
                .into_iter()
                .map(|drill| (drill.drill_id.clone(), drill))
                .collect(),
            used_comparisons: used_comparisons.into_iter().collect(),
            used_reviews: used_reviews.into_iter().collect(),
            transitions: required(object, "transitions")?,
            rollbacks: required(object, "rollbacks")?,
            operations: BTreeSet::new(),
        })
    }

    fn encode(&self) -> Value {
        object([
            ("project_id", self.project_id.encode()),
            ("sequence", self.sequence.encode()),
            (
                "skills",
                self.skills.values().cloned().collect::<Vec<_>>().encode(),
            ),
            (
                "comparisons",
                self.comparisons
                    .values()
                    .cloned()
                    .collect::<Vec<_>>()
                    .encode(),
            ),
            (
                "reviews",
                self.reviews.values().cloned().collect::<Vec<_>>().encode(),
            ),
            (
                "approvals",
                self.approvals
                    .values()
                    .cloned()
                    .collect::<Vec<_>>()
                    .encode(),
            ),
            (
                "drills",
                self.drills.values().cloned().collect::<Vec<_>>().encode(),
            ),
            (
                "used_comparisons",
                self.used_comparisons
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .encode(),
            ),
            (
                "used_reviews",
                self.used_reviews
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .encode(),
            ),
            ("transitions", self.transitions.encode()),
            ("rollbacks", self.rollbacks.encode()),
        ])
    }
}

#[derive(Clone)]
struct StateEnvelope {
    op_id: String,
    state: LifecycleState,
}

impl Wire for StateEnvelope {
    fn decode(value: &Value) -> std::result::Result<Self, String> {
        let object: &Object = value.as_object()?;
        Ok(Self {
            op_id: required(object, "op_id")?,
            state: required(object, "state")?,
        })
    }

    fn encode(&self) -> Value {
        object([
            ("op_id", self.op_id.encode()),
            ("state", self.state.encode()),
        ])
    }
}

pub fn load(store: &Store, project_id: &str) -> Result<LifecycleState> {
    non_empty(project_id, "project_id")?;
    let mut latest: Option<LifecycleState> = None;
    let mut operations = BTreeSet::new();
    let mut cursor = 0;
    loop {
        let batch = store.events_after(cursor, PAGE_SIZE)?;
        if batch.is_empty() {
            break;
        }
        for event in batch {
            cursor = event.seq;
            if event.project_id != project_id || event.kind != EVENT_KIND {
                continue;
            }
            if event.entity_id != ENTITY_ID {
                return Err(EvalError::Codec(
                    "eval event has an unexpected entity ID".into(),
                ));
            }
            let bytes = store.read_payload(&event.payload)?;
            let text = std::str::from_utf8(&bytes).map_err(|error| {
                EvalError::Codec(format!("eval snapshot is not UTF-8: {error}"))
            })?;
            let envelope = StateEnvelope::decode(&Value::parse(text).map_err(EvalError::Codec)?)
                .map_err(EvalError::Codec)?;
            if envelope.state.project_id != project_id {
                return Err(EvalError::Codec(
                    "eval snapshot project does not match its journal event".into(),
                ));
            }
            operations.insert(envelope.op_id);
            let mut state = envelope.state;
            state.revision = event.rev;
            latest = Some(state);
        }
    }
    let mut state = latest.unwrap_or_else(|| LifecycleState::new(project_id));
    state.operations = operations;
    Ok(state)
}

pub fn save(store: &mut Store, state: &mut LifecycleState, op_id: &str, at: &str) -> Result<()> {
    state.ensure_fresh_operation(op_id)?;
    non_empty(at, "at")?;
    let envelope = StateEnvelope {
        op_id: op_id.into(),
        state: state.clone(),
    };
    let payload = envelope.encode().to_json().into_bytes();
    let causation = format!("learn.eval/{op_id}");
    let search = format!("KNOBLER skill lifecycle {}", state.project_id);
    let event = store.append(Change {
        project_id: &state.project_id,
        entity_type: EntityType::Receipt,
        entity_id: ENTITY_ID,
        expected_rev: state.revision,
        kind: EVENT_KIND,
        at,
        causation_op_id: &causation,
        complete_step: false,
        payload: &payload,
        search_text: Some(&search),
    })?;
    state.revision = event.rev;
    state.operations.insert(op_id.into());
    Ok(())
}

fn canary_bucket(skill_id: &str, candidate: &SkillVersion, task_id: &str) -> u16 {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER skill canary v1\0");
    for value in [skill_id, &candidate.artifact_sha256, task_id] {
        hasher.update((value.len() as u64).to_be_bytes());
        hasher.update(value.as_bytes());
    }
    let digest = hasher.finalize();
    u16::from_be_bytes([digest[0], digest[1]]) % 10_000
}

pub fn operation_id(prefix: &str, project_id: &str, op_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER eval operation v1\0");
    for value in [prefix, project_id, op_id] {
        hasher.update((value.len() as u64).to_be_bytes());
        hasher.update(value.as_bytes());
    }
    let digest = hex(&hasher.finalize());
    format!("{prefix}-{}", &digest[..24])
}

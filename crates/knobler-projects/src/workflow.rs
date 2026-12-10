//! Durable workflow tracking and unfinished workflow resumption after daemon restart (PRJ-01).

use std::collections::BTreeMap;
use std::path::PathBuf;

use knobler_proto::json::{Object, Value};
use knobler_store::{Change, EntityType, Store};

use crate::codec::{
    decode_path_map, encode_path_map, encode_string_vec, parse_object, req_bool, req_str,
    req_string_vec, to_json_bytes,
};
use crate::{Error, Result, load_all_events};

const WORKFLOW_PREFIX: &str = "workflow:";

/// State of a tracked project workflow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkflowState {
    Proposed,
    Approved,
    Running,
    Paused,
    Verifying,
    OutcomeUnknown,
    Done,
    Failed,
    Cancelled,
}

impl WorkflowState {
    /// Returns true if this workflow should be offered to the owner for resume after restart.
    pub fn is_unfinished(self) -> bool {
        matches!(
            self,
            Self::Proposed
                | Self::Approved
                | Self::Running
                | Self::Paused
                | Self::Verifying
                | Self::OutcomeUnknown
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Approved => "approved",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Verifying => "verifying",
            Self::OutcomeUnknown => "outcome_unknown",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "proposed" => Ok(Self::Proposed),
            "approved" => Ok(Self::Approved),
            "running" => Ok(Self::Running),
            "paused" => Ok(Self::Paused),
            "verifying" => Ok(Self::Verifying),
            "outcome_unknown" => Ok(Self::OutcomeUnknown),
            "done" => Ok(Self::Done),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(Error::Invalid(format!("unknown workflow state '{other}'"))),
        }
    }

    /// Hebrew status label for user-facing resume offers.
    pub fn label_he(self) -> &'static str {
        match self {
            Self::Proposed => "מוצע לאישור",
            Self::Approved => "מאושר להפעלה",
            Self::Running => "הופסק באמצע ריצה",
            Self::Paused => "מושהה",
            Self::Verifying => "בבדיקת שערים",
            Self::OutcomeUnknown => "תוצאה לא מאומתת",
            Self::Done => "הושלם",
            Self::Failed => "נכשל",
            Self::Cancelled => "בוטל",
        }
    }
}

/// One step inside a tracked workflow, optionally spanning multiple repositories.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkflowStep {
    pub step_id: String,
    pub title: String,
    pub repo_aliases: Vec<String>,
    pub completed: bool,
    pub worktree_paths: BTreeMap<String, PathBuf>,
}

impl WorkflowStep {
    fn encode(&self) -> Result<Value> {
        let mut obj = Object::new();
        obj.insert("step_id".into(), Value::String(self.step_id.clone()));
        obj.insert("title".into(), Value::String(self.title.clone()));
        obj.insert("repo_aliases".into(), encode_string_vec(&self.repo_aliases));
        obj.insert("completed".into(), Value::Bool(self.completed));
        obj.insert(
            "worktree_paths".into(),
            encode_path_map(&self.worktree_paths)?,
        );
        Ok(Value::Object(obj))
    }

    fn decode(value: &Value) -> Result<Self> {
        let obj = value
            .as_object()
            .map_err(|e| Error::Invalid(format!("workflow step: {e}")))?;
        Ok(Self {
            step_id: req_str(obj, "step_id")?,
            title: req_str(obj, "title")?,
            repo_aliases: req_string_vec(obj, "repo_aliases")?,
            completed: req_bool(obj, "completed")?,
            worktree_paths: decode_path_map(obj, "worktree_paths")?,
        })
    }
}

/// Draft used to create a durable workflow record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkflowDraft {
    pub workflow_id: String,
    pub project_id: String,
    pub title: String,
    pub state: WorkflowState,
    pub steps: Vec<WorkflowStep>,
    pub active_worktrees: BTreeMap<String, PathBuf>,
    pub resume_hint_he: String,
}

/// Durable workflow state reconstructed from the daemon event journal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkflowRecord {
    pub workflow_id: String,
    pub project_id: String,
    pub title: String,
    pub state: WorkflowState,
    pub rev: i64,
    pub created_at: String,
    pub updated_at: String,
    pub steps: Vec<WorkflowStep>,
    pub active_worktrees: BTreeMap<String, PathBuf>,
    pub resume_hint_he: String,
}

impl WorkflowRecord {
    fn encode(&self) -> Result<Vec<u8>> {
        let mut obj = Object::new();
        obj.insert("workflow_id".into(), Value::String(self.workflow_id.clone()));
        obj.insert("project_id".into(), Value::String(self.project_id.clone()));
        obj.insert("title".into(), Value::String(self.title.clone()));
        obj.insert("state".into(), Value::String(self.state.as_str().into()));
        obj.insert("created_at".into(), Value::String(self.created_at.clone()));
        obj.insert("updated_at".into(), Value::String(self.updated_at.clone()));
        let mut encoded_steps = Vec::with_capacity(self.steps.len());
        for step in &self.steps {
            encoded_steps.push(step.encode()?);
        }
        obj.insert("steps".into(), Value::Array(encoded_steps));
        obj.insert(
            "active_worktrees".into(),
            encode_path_map(&self.active_worktrees)?,
        );
        obj.insert(
            "resume_hint_he".into(),
            Value::String(self.resume_hint_he.clone()),
        );
        Ok(to_json_bytes(obj))
    }

    fn decode(bytes: &[u8], rev: i64) -> Result<Self> {
        let obj = parse_object(bytes)?;
        let steps_val = obj
            .get("steps")
            .ok_or_else(|| Error::Invalid("workflow missing 'steps'".into()))?;
        let raw_steps = match steps_val {
            Value::Array(items) => items,
            _ => return Err(Error::Invalid("workflow 'steps' must be an array".into())),
        };
        let mut steps = Vec::with_capacity(raw_steps.len());
        for item in raw_steps {
            steps.push(WorkflowStep::decode(item)?);
        }
        Ok(Self {
            workflow_id: req_str(&obj, "workflow_id")?,
            project_id: req_str(&obj, "project_id")?,
            title: req_str(&obj, "title")?,
            state: WorkflowState::parse(&req_str(&obj, "state")?)?,
            rev,
            created_at: req_str(&obj, "created_at")?,
            updated_at: req_str(&obj, "updated_at")?,
            steps,
            active_worktrees: decode_path_map(&obj, "active_worktrees")?,
            resume_hint_he: req_str(&obj, "resume_hint_he")?,
        })
    }
}

/// Actionable offer presented to the owner for resuming an unfinished workflow after restart.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResumeOffer {
    pub workflow: WorkflowRecord,
    pub completed_steps: usize,
    pub total_steps: usize,
    pub remaining_steps: usize,
    pub worktrees_present: BTreeMap<String, bool>,
    pub prompt_he: String,
}

pub fn create_workflow(
    store: &mut Store,
    draft: WorkflowDraft,
    op_id: &str,
    at: &str,
) -> Result<WorkflowRecord> {
    if draft.workflow_id.trim().is_empty() {
        return Err(Error::Invalid("workflow_id cannot be empty".into()));
    }
    if draft.project_id.trim().is_empty() {
        return Err(Error::Invalid("project_id cannot be empty".into()));
    }
    if draft.title.trim().is_empty() {
        return Err(Error::Invalid("workflow title cannot be empty".into()));
    }

    let hint = if draft.resume_hint_he.trim().is_empty() {
        "העבודה שנשמרה ב-worktree זמינה להמשך מאותה נקודה.".into()
    } else {
        draft.resume_hint_he
    };

    let mut record = WorkflowRecord {
        workflow_id: draft.workflow_id,
        project_id: draft.project_id,
        title: draft.title,
        state: draft.state,
        rev: 0,
        created_at: at.to_owned(),
        updated_at: at.to_owned(),
        steps: draft.steps,
        active_worktrees: draft.active_worktrees,
        resume_hint_he: hint,
    };

    let entity_id = format!("{WORKFLOW_PREFIX}{}", record.workflow_id);
    let payload = record.encode()?;
    let event = store.append(Change {
        project_id: &record.project_id,
        entity_type: EntityType::Plan,
        entity_id: &entity_id,
        expected_rev: 0,
        kind: "workflow.created",
        at,
        causation_op_id: op_id,
        complete_step: false,
        payload: &payload,
        search_text: Some(&record.title),
    })?;
    record.rev = event.rev;
    Ok(record)
}

pub fn load_workflow(
    store: &Store,
    project_id: &str,
    workflow_id: &str,
) -> Result<Option<WorkflowRecord>> {
    let entity_id = format!("{WORKFLOW_PREFIX}{workflow_id}");
    let Some(event) = store.state(project_id, EntityType::Plan, &entity_id)? else {
        return Ok(None);
    };
    let bytes = store.read_payload(&event.payload)?;
    Ok(Some(WorkflowRecord::decode(&bytes, event.rev)?))
}

pub fn update_workflow_state(
    store: &mut Store,
    project_id: &str,
    workflow_id: &str,
    expected_rev: i64,
    new_state: WorkflowState,
    resume_hint_he: Option<String>,
    op_id: &str,
    at: &str,
) -> Result<WorkflowRecord> {
    let mut record = load_workflow(store, project_id, workflow_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "workflow '{workflow_id}' in project '{project_id}'"
        ))
    })?;
    record.state = new_state;
    record.updated_at = at.to_owned();
    if let Some(hint) = resume_hint_he {
        record.resume_hint_he = hint;
    }

    let kind = match new_state {
        WorkflowState::Paused => "workflow.paused",
        WorkflowState::Done => "workflow.completed",
        WorkflowState::Failed => "workflow.failed",
        WorkflowState::Cancelled => "workflow.cancelled",
        _ => "workflow.updated",
    };
    save_workflow(store, &mut record, expected_rev, kind, op_id, at)?;
    Ok(record)
}

pub fn complete_workflow_step(
    store: &mut Store,
    project_id: &str,
    workflow_id: &str,
    expected_rev: i64,
    step_id: &str,
    op_id: &str,
    at: &str,
) -> Result<WorkflowRecord> {
    let mut record = load_workflow(store, project_id, workflow_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "workflow '{workflow_id}' in project '{project_id}'"
        ))
    })?;
    let mut found = false;
    for step in &mut record.steps {
        if step.step_id == step_id {
            step.completed = true;
            found = true;
            break;
        }
    }
    if !found {
        return Err(Error::NotFound(format!(
            "step '{step_id}' in workflow '{workflow_id}'"
        )));
    }
    record.updated_at = at.to_owned();
    save_workflow(
        store,
        &mut record,
        expected_rev,
        "workflow.step_completed",
        op_id,
        at,
    )?;
    Ok(record)
}

pub fn set_workflow_worktrees(
    store: &mut Store,
    project_id: &str,
    workflow_id: &str,
    expected_rev: i64,
    worktrees: BTreeMap<String, PathBuf>,
    op_id: &str,
    at: &str,
) -> Result<WorkflowRecord> {
    let mut record = load_workflow(store, project_id, workflow_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "workflow '{workflow_id}' in project '{project_id}'"
        ))
    })?;
    record.active_worktrees = worktrees;
    record.updated_at = at.to_owned();
    save_workflow(
        store,
        &mut record,
        expected_rev,
        "workflow.worktrees_updated",
        op_id,
        at,
    )?;
    Ok(record)
}

/// Replay the durable journal and return all unfinished workflows offered for resume.
pub fn unfinished_workflows(
    store: &Store,
    project_id_filter: Option<&str>,
) -> Result<Vec<ResumeOffer>> {
    let events = load_all_events(store)?;
    let mut latest: BTreeMap<(String, String), (Vec<u8>, i64)> = BTreeMap::new();
    for event in events {
        if event.entity_type != "plan" || !event.entity_id.starts_with(WORKFLOW_PREFIX) {
            continue;
        }
        if let Some(filter) = project_id_filter {
            if event.project_id != filter {
                continue;
            }
        }
        let bytes = store.read_payload(&event.payload)?;
        latest.insert((event.project_id, event.entity_id), (bytes, event.rev));
    }

    let mut offers = Vec::new();
    for (bytes, rev) in latest.into_values() {
        let workflow = WorkflowRecord::decode(&bytes, rev)?;
        if !workflow.state.is_unfinished() {
            continue;
        }
        let total_steps = workflow.steps.len();
        let completed_steps = workflow.steps.iter().filter(|s| s.completed).count();
        let remaining_steps = total_steps.saturating_sub(completed_steps);
        let mut worktrees_present = BTreeMap::new();
        for (alias, path) in &workflow.active_worktrees {
            worktrees_present.insert(alias.clone(), path.exists());
        }
        let preserved_count = worktrees_present.values().filter(|&&ok| ok).count();
        let prompt_he = format!(
            "נמצא תהליך עבודה שלא הושלם: \"{}\" ({}) — {}/{} שלבים הושלמו, {} סביבות עבודה שמורות. {}",
            workflow.title,
            workflow.state.label_he(),
            completed_steps,
            total_steps,
            preserved_count,
            workflow.resume_hint_he
        );
        offers.push(ResumeOffer {
            workflow,
            completed_steps,
            total_steps,
            remaining_steps,
            worktrees_present,
            prompt_he,
        });
    }

    offers.sort_by(|a, b| {
        a.workflow
            .project_id
            .cmp(&b.workflow.project_id)
            .then_with(|| a.workflow.workflow_id.cmp(&b.workflow.workflow_id))
    });
    Ok(offers)
}

/// Resume an unfinished workflow after a restart without re-running completed steps.
pub fn resume_workflow(
    store: &mut Store,
    project_id: &str,
    workflow_id: &str,
    op_id: &str,
    at: &str,
) -> Result<WorkflowRecord> {
    let mut record = load_workflow(store, project_id, workflow_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "workflow '{workflow_id}' in project '{project_id}'"
        ))
    })?;
    if !record.state.is_unfinished() {
        return Err(Error::Invalid(format!(
            "workflow '{workflow_id}' is in terminal state '{}'",
            record.state.as_str()
        )));
    }
    let expected_rev = record.rev;
    record.state = WorkflowState::Running;
    record.updated_at = at.to_owned();
    save_workflow(
        store,
        &mut record,
        expected_rev,
        "workflow.resumed",
        op_id,
        at,
    )?;
    Ok(record)
}

fn save_workflow(
    store: &mut Store,
    record: &mut WorkflowRecord,
    expected_rev: i64,
    kind: &str,
    op_id: &str,
    at: &str,
) -> Result<()> {
    let entity_id = format!("{WORKFLOW_PREFIX}{}", record.workflow_id);
    let payload = record.encode()?;
    let event = store.append(Change {
        project_id: &record.project_id,
        entity_type: EntityType::Plan,
        entity_id: &entity_id,
        expected_rev,
        kind,
        at,
        causation_op_id: op_id,
        complete_step: false,
        payload: &payload,
        search_text: Some(&record.title),
    })?;
    record.rev = event.rev;
    Ok(())
}

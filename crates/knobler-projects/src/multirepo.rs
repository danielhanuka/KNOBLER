//! Multi-repository projects with coordinated worktrees, review and atomic-style merge (PRJ-02).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use knobler_proto::json::{Object, Value};
use knobler_store::{Change, EntityType, Store};

use crate::codec::{
    decode_string_map, encode_path, encode_string_map, opt_str, parse_object, req_bool, req_path,
    req_str, to_json_bytes,
};
use crate::git::{self, GitAuthor};
use crate::workflow::{self, WorkflowDraft, WorkflowState, WorkflowStep};
use crate::{Error, Result, load_all_events, validate_identifier};

const PROJECT_MANIFEST_ENTITY: &str = "manifest";
const MULTIREPO_TASK_PREFIX: &str = "multirepo:";

/// One Git repository belonging to a KNOBLER project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoMember {
    pub alias: String,
    pub path: PathBuf,
    pub default_branch: String,
}

impl RepoMember {
    fn encode(&self) -> Result<Value> {
        let mut obj = Object::new();
        obj.insert("alias".into(), Value::String(self.alias.clone()));
        obj.insert("path".into(), encode_path(&self.path)?);
        obj.insert(
            "default_branch".into(),
            Value::String(self.default_branch.clone()),
        );
        Ok(Value::Object(obj))
    }

    fn decode(value: &Value) -> Result<Self> {
        let obj = value
            .as_object()
            .map_err(|e| Error::Invalid(format!("repo member: {e}")))?;
        Ok(Self {
            alias: req_str(obj, "alias")?,
            path: req_path(obj, "path")?,
            default_branch: req_str(obj, "default_branch")?,
        })
    }
}

/// A KNOBLER project that may span one or several Git repositories.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiRepoProject {
    pub project_id: String,
    pub name: String,
    pub workspace_root: PathBuf,
    pub repos: BTreeMap<String, RepoMember>,
    pub rev: i64,
}

impl MultiRepoProject {
    pub fn new(
        project_id: impl Into<String>,
        name: impl Into<String>,
        workspace_root: PathBuf,
        repos: Vec<RepoMember>,
    ) -> Result<Self> {
        let project_id = project_id.into();
        let name = name.into();
        validate_identifier(&project_id, "project_id")?;
        if name.trim().is_empty() {
            return Err(Error::Invalid("project name cannot be empty".into()));
        }
        if repos.is_empty() {
            return Err(Error::Invalid(
                "project must contain at least one repository".into(),
            ));
        }
        let mut map = BTreeMap::new();
        for mut member in repos {
            validate_identifier(&member.alias, "repo alias")?;
            if member.default_branch.trim().is_empty() {
                return Err(Error::Invalid(format!(
                    "default branch for repo '{}' cannot be empty",
                    member.alias
                )));
            }
            if member.path.exists() {
                member.path = fs::canonicalize(&member.path)?;
            }
            if map.insert(member.alias.clone(), member).is_some() {
                return Err(Error::Invalid("duplicate repo alias in project".into()));
            }
        }
        let canonical_root = if workspace_root.exists() {
            fs::canonicalize(&workspace_root)?
        } else {
            workspace_root
        };
        Ok(Self {
            project_id,
            name,
            workspace_root: canonical_root,
            repos: map,
            rev: 0,
        })
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>> {
        let mut obj = Object::new();
        obj.insert("project_id".into(), Value::String(self.project_id.clone()));
        obj.insert("name".into(), Value::String(self.name.clone()));
        obj.insert("workspace_root".into(), encode_path(&self.workspace_root)?);
        let mut repos_val = Vec::with_capacity(self.repos.len());
        for member in self.repos.values() {
            repos_val.push(member.encode()?);
        }
        obj.insert("repos".into(), Value::Array(repos_val));
        Ok(to_json_bytes(obj))
    }

    fn decode(bytes: &[u8], rev: i64) -> Result<Self> {
        let obj = parse_object(bytes)?;
        let raw_repos = match obj.get("repos") {
            Some(Value::Array(items)) => items,
            _ => return Err(Error::Invalid("project manifest missing 'repos'".into())),
        };
        let mut repos = BTreeMap::new();
        for item in raw_repos {
            let member = RepoMember::decode(item)?;
            repos.insert(member.alias.clone(), member);
        }
        Ok(Self {
            project_id: req_str(&obj, "project_id")?,
            name: req_str(&obj, "name")?,
            workspace_root: req_path(&obj, "workspace_root")?,
            repos,
            rev,
        })
    }
}

/// Planned change within one repository participating in a coordinated multi-repo task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoChangePlan {
    pub repo_alias: String,
    pub base_branch: String,
    pub branch_name: String,
    pub summary: String,
    pub acceptance_command: Option<String>,
}

impl RepoChangePlan {
    fn encode(&self) -> Value {
        let mut obj = Object::new();
        obj.insert("repo_alias".into(), Value::String(self.repo_alias.clone()));
        obj.insert(
            "base_branch".into(),
            Value::String(self.base_branch.clone()),
        );
        obj.insert(
            "branch_name".into(),
            Value::String(self.branch_name.clone()),
        );
        obj.insert("summary".into(), Value::String(self.summary.clone()));
        if let Some(cmd) = &self.acceptance_command {
            obj.insert("acceptance_command".into(), Value::String(cmd.clone()));
        }
        Value::Object(obj)
    }

    fn decode(value: &Value) -> Result<Self> {
        let obj = value
            .as_object()
            .map_err(|e| Error::Invalid(format!("repo change plan: {e}")))?;
        Ok(Self {
            repo_alias: req_str(obj, "repo_alias")?,
            base_branch: req_str(obj, "base_branch")?,
            branch_name: req_str(obj, "branch_name")?,
            summary: req_str(obj, "summary")?,
            acceptance_command: opt_str(obj, "acceptance_command")?,
        })
    }
}

/// Lifecycle state of a coordinated multi-repository task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoordinatedTaskState {
    Planned,
    WorktreesReady,
    Reviewed,
    Rejected,
    Merged,
    RolledBack,
}

impl CoordinatedTaskState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::WorktreesReady => "worktrees_ready",
            Self::Reviewed => "reviewed",
            Self::Rejected => "rejected",
            Self::Merged => "merged",
            Self::RolledBack => "rolled_back",
        }
    }

    fn parse(raw: &str) -> Result<Self> {
        match raw {
            "planned" => Ok(Self::Planned),
            "worktrees_ready" => Ok(Self::WorktreesReady),
            "reviewed" => Ok(Self::Reviewed),
            "rejected" => Ok(Self::Rejected),
            "merged" => Ok(Self::Merged),
            "rolled_back" => Ok(Self::RolledBack),
            other => Err(Error::Invalid(format!(
                "unknown coordinated task state '{other}'"
            ))),
        }
    }
}

/// Worktree prepared for one repository in a coordinated task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoordinatedWorktree {
    pub repo_alias: String,
    pub repo_root: PathBuf,
    pub worktree_path: PathBuf,
    pub branch: String,
    pub base_branch: String,
    pub base_commit: String,
}

impl CoordinatedWorktree {
    fn encode(&self) -> Result<Value> {
        let mut obj = Object::new();
        obj.insert("repo_alias".into(), Value::String(self.repo_alias.clone()));
        obj.insert("repo_root".into(), encode_path(&self.repo_root)?);
        obj.insert("worktree_path".into(), encode_path(&self.worktree_path)?);
        obj.insert("branch".into(), Value::String(self.branch.clone()));
        obj.insert(
            "base_branch".into(),
            Value::String(self.base_branch.clone()),
        );
        obj.insert(
            "base_commit".into(),
            Value::String(self.base_commit.clone()),
        );
        Ok(Value::Object(obj))
    }

    fn decode(value: &Value) -> Result<Self> {
        let obj = value
            .as_object()
            .map_err(|e| Error::Invalid(format!("coordinated worktree: {e}")))?;
        Ok(Self {
            repo_alias: req_str(obj, "repo_alias")?,
            repo_root: req_path(obj, "repo_root")?,
            worktree_path: req_path(obj, "worktree_path")?,
            branch: req_str(obj, "branch")?,
            base_branch: req_str(obj, "base_branch")?,
            base_commit: req_str(obj, "base_commit")?,
        })
    }
}

/// Input plan for a coordinated multi-repository task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoordinatedTaskPlan {
    pub task_id: String,
    pub project_id: String,
    pub title: String,
    pub repo_changes: Vec<RepoChangePlan>,
}

/// Durable record of a coordinated multi-repository task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoordinatedTaskRecord {
    pub task_id: String,
    pub project_id: String,
    pub title: String,
    pub state: CoordinatedTaskState,
    pub repo_changes: Vec<RepoChangePlan>,
    pub worktrees: BTreeMap<String, CoordinatedWorktree>,
    pub review_approved: bool,
    pub reviewer_note: Option<String>,
    pub merged_commits: BTreeMap<String, String>,
    pub rev: i64,
}

impl CoordinatedTaskRecord {
    fn encode(&self) -> Result<Vec<u8>> {
        let mut obj = Object::new();
        obj.insert("task_id".into(), Value::String(self.task_id.clone()));
        obj.insert("project_id".into(), Value::String(self.project_id.clone()));
        obj.insert("title".into(), Value::String(self.title.clone()));
        obj.insert("state".into(), Value::String(self.state.as_str().into()));
        obj.insert(
            "repo_changes".into(),
            Value::Array(
                self.repo_changes
                    .iter()
                    .map(RepoChangePlan::encode)
                    .collect(),
            ),
        );
        let mut wt_list = Vec::with_capacity(self.worktrees.len());
        for wt in self.worktrees.values() {
            wt_list.push(wt.encode()?);
        }
        obj.insert("worktrees".into(), Value::Array(wt_list));
        obj.insert("review_approved".into(), Value::Bool(self.review_approved));
        if let Some(note) = &self.reviewer_note {
            obj.insert("reviewer_note".into(), Value::String(note.clone()));
        }
        obj.insert(
            "merged_commits".into(),
            encode_string_map(&self.merged_commits),
        );
        Ok(to_json_bytes(obj))
    }

    fn decode(bytes: &[u8], rev: i64) -> Result<Self> {
        let obj = parse_object(bytes)?;
        let raw_changes = match obj.get("repo_changes") {
            Some(Value::Array(items)) => items,
            _ => return Err(Error::Invalid("task missing 'repo_changes'".into())),
        };
        let mut repo_changes = Vec::with_capacity(raw_changes.len());
        for item in raw_changes {
            repo_changes.push(RepoChangePlan::decode(item)?);
        }

        let raw_worktrees = match obj.get("worktrees") {
            Some(Value::Array(items)) => items,
            _ => return Err(Error::Invalid("task missing 'worktrees'".into())),
        };
        let mut worktrees = BTreeMap::new();
        for item in raw_worktrees {
            let wt = CoordinatedWorktree::decode(item)?;
            worktrees.insert(wt.repo_alias.clone(), wt);
        }

        Ok(Self {
            task_id: req_str(&obj, "task_id")?,
            project_id: req_str(&obj, "project_id")?,
            title: req_str(&obj, "title")?,
            state: CoordinatedTaskState::parse(&req_str(&obj, "state")?)?,
            repo_changes,
            worktrees,
            review_approved: req_bool(&obj, "review_approved")?,
            reviewer_note: opt_str(&obj, "reviewer_note")?,
            merged_commits: decode_string_map(&obj, "merged_commits")?,
            rev,
        })
    }
}

/// Set of coordinated worktrees created for one multi-repo task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoordinatedWorkspace {
    pub task_id: String,
    pub project_id: String,
    pub worktrees: BTreeMap<String, CoordinatedWorktree>,
}

/// Diff summary for one repository inside a coordinated review.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RepoDiffReport {
    pub repo_alias: String,
    pub changed_files: Vec<String>,
    pub commits_ahead: u64,
    pub diff_text: String,
    pub clean_working_tree: bool,
}

/// Unified review result across all repositories participating in one task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoordinatedReview {
    pub task_id: String,
    pub project_id: String,
    pub repo_diffs: BTreeMap<String, RepoDiffReport>,
    pub approved: bool,
    pub reviewer_note: String,
}

/// Result of merging all repositories of a coordinated task together.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoordinatedMergeResult {
    pub task_id: String,
    pub project_id: String,
    pub merged_commits: BTreeMap<String, String>,
    pub previous_heads: BTreeMap<String, String>,
}

pub fn register_project(
    store: &mut Store,
    mut project: MultiRepoProject,
    op_id: &str,
    at: &str,
) -> Result<MultiRepoProject> {
    let existing_rev = store
        .state(&project.project_id, EntityType::Project, PROJECT_MANIFEST_ENTITY)?
        .map_or(0, |event| event.rev);
    let kind = if existing_rev == 0 {
        "project.registered"
    } else {
        "project.updated"
    };
    let payload = project.encode()?;
    let event = store.append(Change {
        project_id: &project.project_id,
        entity_type: EntityType::Project,
        entity_id: PROJECT_MANIFEST_ENTITY,
        expected_rev: existing_rev,
        kind,
        at,
        causation_op_id: op_id,
        complete_step: false,
        payload: &payload,
        search_text: Some(&project.name),
    })?;
    project.rev = event.rev;
    Ok(project)
}

pub fn get_project(store: &Store, project_id: &str) -> Result<Option<MultiRepoProject>> {
    let Some(event) = store.state(project_id, EntityType::Project, PROJECT_MANIFEST_ENTITY)?
    else {
        return Ok(None);
    };
    let bytes = store.read_payload(&event.payload)?;
    Ok(Some(MultiRepoProject::decode(&bytes, event.rev)?))
}

pub fn list_projects(store: &Store) -> Result<Vec<MultiRepoProject>> {
    let events = load_all_events(store)?;
    let mut latest: BTreeMap<String, (Vec<u8>, i64)> = BTreeMap::new();
    for event in events {
        if event.entity_type == "project" && event.entity_id == PROJECT_MANIFEST_ENTITY {
            let bytes = store.read_payload(&event.payload)?;
            latest.insert(event.project_id, (bytes, event.rev));
        }
    }
    let mut projects = Vec::with_capacity(latest.len());
    for (bytes, rev) in latest.into_values() {
        projects.push(MultiRepoProject::decode(&bytes, rev)?);
    }
    projects.sort_by(|a, b| a.project_id.cmp(&b.project_id));
    Ok(projects)
}

pub fn load_task(
    store: &Store,
    project_id: &str,
    task_id: &str,
) -> Result<Option<CoordinatedTaskRecord>> {
    let entity_id = format!("{MULTIREPO_TASK_PREFIX}{task_id}");
    let Some(event) = store.state(project_id, EntityType::Plan, &entity_id)? else {
        return Ok(None);
    };
    let bytes = store.read_payload(&event.payload)?;
    Ok(Some(CoordinatedTaskRecord::decode(&bytes, event.rev)?))
}

pub fn plan_task(
    store: &mut Store,
    project: &MultiRepoProject,
    plan: CoordinatedTaskPlan,
    op_id: &str,
    at: &str,
) -> Result<CoordinatedTaskRecord> {
    validate_identifier(&plan.task_id, "task_id")?;
    if plan.project_id != project.project_id {
        return Err(Error::Invalid(format!(
            "plan project_id '{}' does not match project '{}'",
            plan.project_id, project.project_id
        )));
    }
    if plan.title.trim().is_empty() {
        return Err(Error::Invalid("task title cannot be empty".into()));
    }
    if plan.repo_changes.is_empty() {
        return Err(Error::Invalid(
            "coordinated task must target at least one repository".into(),
        ));
    }

    let mut seen_aliases = BTreeSet::new();
    let mut steps = Vec::with_capacity(plan.repo_changes.len());
    for change in &plan.repo_changes {
        if !project.repos.contains_key(&change.repo_alias) {
            return Err(Error::NotFound(format!(
                "repository alias '{}' in project '{}'",
                change.repo_alias, project.project_id
            )));
        }
        if !seen_aliases.insert(change.repo_alias.clone()) {
            return Err(Error::Invalid(format!(
                "duplicate repository alias '{}' in coordinated task",
                change.repo_alias
            )));
        }
        if change.branch_name.trim().is_empty() || change.base_branch.trim().is_empty() {
            return Err(Error::Invalid(format!(
                "branch names for repo '{}' cannot be empty",
                change.repo_alias
            )));
        }
        steps.push(WorkflowStep {
            step_id: format!("repo:{}", change.repo_alias),
            title: change.summary.clone(),
            repo_aliases: vec![change.repo_alias.clone()],
            completed: false,
            worktree_paths: BTreeMap::new(),
        });
    }

    let mut record = CoordinatedTaskRecord {
        task_id: plan.task_id,
        project_id: plan.project_id,
        title: plan.title,
        state: CoordinatedTaskState::Planned,
        repo_changes: plan.repo_changes,
        worktrees: BTreeMap::new(),
        review_approved: false,
        reviewer_note: None,
        merged_commits: BTreeMap::new(),
        rev: 0,
    };

    save_task(store, &mut record, 0, "multirepo.task.planned", op_id, at)?;

    let wf_id = linked_workflow_id(&record.task_id);
    let wf_op = format!("{op_id}:workflow");
    workflow::create_workflow(
        store,
        WorkflowDraft {
            workflow_id: wf_id,
            project_id: record.project_id.clone(),
            title: record.title.clone(),
            state: WorkflowState::Proposed,
            steps,
            active_worktrees: BTreeMap::new(),
            resume_hint_he: "תוכנית רב-מאגרית מוכנה להכנת סביבות עבודה מתואמות.".into(),
        },
        &wf_op,
        at,
    )?;

    Ok(record)
}

pub fn prepare_worktrees(
    store: &mut Store,
    project: &MultiRepoProject,
    task_id: &str,
    op_id: &str,
    at: &str,
) -> Result<CoordinatedWorkspace> {
    let mut task = load_task(store, &project.project_id, task_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "coordinated task '{task_id}' in project '{}'",
            project.project_id
        ))
    })?;
    if !matches!(
        task.state,
        CoordinatedTaskState::Planned | CoordinatedTaskState::WorktreesReady
    ) {
        return Err(Error::Invalid(format!(
            "cannot prepare worktrees for task '{task_id}' in state '{}'",
            task.state.as_str()
        )));
    }

    let worktree_base = project
        .workspace_root
        .join(".knobler")
        .join("worktrees")
        .join(&task.task_id);
    fs::create_dir_all(&worktree_base)?;

    let mut created_now: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut worktrees = BTreeMap::new();
    let mut active_paths = BTreeMap::new();

    for change in &task.repo_changes {
        let member = project.repos.get(&change.repo_alias).ok_or_else(|| {
            Error::NotFound(format!(
                "repository alias '{}' in project '{}'",
                change.repo_alias, project.project_id
            ))
        })?;
        let base_commit = match git::rev_parse(&member.path, &change.base_branch) {
            Ok(oid) => oid,
            Err(error) => {
                rollback_created_worktrees(&created_now);
                return Err(error);
            }
        };
        let target_path = worktree_base.join(&change.repo_alias);
        let worktree_path = if target_path.exists() {
            fs::canonicalize(&target_path)?
        } else {
            match git::add_worktree(&member.path, &target_path, &change.branch_name, &change.base_branch) {
                Ok(created) => {
                    created_now.push((member.path.clone(), created.clone()));
                    created
                }
                Err(error) => {
                    rollback_created_worktrees(&created_now);
                    return Err(error);
                }
            }
        };
        active_paths.insert(change.repo_alias.clone(), worktree_path.clone());
        worktrees.insert(
            change.repo_alias.clone(),
            CoordinatedWorktree {
                repo_alias: change.repo_alias.clone(),
                repo_root: member.path.clone(),
                worktree_path,
                branch: change.branch_name.clone(),
                base_branch: change.base_branch.clone(),
                base_commit,
            },
        );
    }

    let expected_rev = task.rev;
    task.worktrees = worktrees.clone();
    task.state = CoordinatedTaskState::WorktreesReady;
    save_task(
        store,
        &mut task,
        expected_rev,
        "multirepo.task.worktrees_ready",
        op_id,
        at,
    )?;

    let wf_id = linked_workflow_id(task_id);
    if let Some(wf) = workflow::load_workflow(store, &project.project_id, &wf_id)? {
        let wf = workflow::set_workflow_worktrees(
            store,
            &project.project_id,
            &wf_id,
            wf.rev,
            active_paths,
            &format!("{op_id}:wf_wt"),
            at,
        )?;
        let _ = workflow::update_workflow_state(
            store,
            &project.project_id,
            &wf_id,
            wf.rev,
            WorkflowState::Running,
            Some("סביבות העבודה המתואמות מוכנות; ניתן להמשיך בביצוע ובסקירה.".into()),
            &format!("{op_id}:wf_state"),
            at,
        )?;
    }

    Ok(CoordinatedWorkspace {
        task_id: task.task_id,
        project_id: task.project_id,
        worktrees,
    })
}

pub fn review_task(
    store: &mut Store,
    project: &MultiRepoProject,
    task_id: &str,
    approved: bool,
    reviewer_note: &str,
    op_id: &str,
    at: &str,
) -> Result<CoordinatedReview> {
    let mut task = load_task(store, &project.project_id, task_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "coordinated task '{task_id}' in project '{}'",
            project.project_id
        ))
    })?;
    if !matches!(
        task.state,
        CoordinatedTaskState::WorktreesReady
            | CoordinatedTaskState::Reviewed
            | CoordinatedTaskState::Rejected
    ) {
        return Err(Error::Invalid(format!(
            "cannot review task '{task_id}' in state '{}'",
            task.state.as_str()
        )));
    }
    if task.worktrees.is_empty() {
        return Err(Error::Invalid(
            "cannot review coordinated task before worktrees are prepared".into(),
        ));
    }

    let mut repo_diffs = BTreeMap::new();
    for (alias, wt) in &task.worktrees {
        let summary = git::diff_against_base(&wt.worktree_path, &wt.base_commit)?;
        if approved {
            if !summary.clean_working_tree {
                return Err(Error::Invalid(format!(
                    "cannot approve task '{task_id}': worktree for '{alias}' has uncommitted changes"
                )));
            }
            if summary.commits_ahead == 0 {
                return Err(Error::Invalid(format!(
                    "cannot approve task '{task_id}': repo '{alias}' has no committed changes ahead of '{}'",
                    wt.base_branch
                )));
            }
        }
        repo_diffs.insert(
            alias.clone(),
            RepoDiffReport {
                repo_alias: alias.clone(),
                changed_files: summary.changed_files,
                commits_ahead: summary.commits_ahead,
                diff_text: summary.diff_text,
                clean_working_tree: summary.clean_working_tree,
            },
        );
    }

    let expected_rev = task.rev;
    task.review_approved = approved;
    task.reviewer_note = Some(reviewer_note.to_owned());
    task.state = if approved {
        CoordinatedTaskState::Reviewed
    } else {
        CoordinatedTaskState::Rejected
    };
    save_task(
        store,
        &mut task,
        expected_rev,
        if approved {
            "multirepo.task.reviewed_pass"
        } else {
            "multirepo.task.reviewed_reject"
        },
        op_id,
        at,
    )?;

    let wf_id = linked_workflow_id(task_id);
    if let Some(wf) = workflow::load_workflow(store, &project.project_id, &wf_id)? {
        let (next_state, hint) = if approved {
            (
                WorkflowState::Verifying,
                "הסקירה הרב-מאגרית אושרה; המשימה מוכנה למיזוג מתואם.".into(),
            )
        } else {
            (
                WorkflowState::Paused,
                "הסקירה ביקשה תיקונים לפני מיזוג; סביבות העבודה נשמרו.".into(),
            )
        };
        let _ = workflow::update_workflow_state(
            store,
            &project.project_id,
            &wf_id,
            wf.rev,
            next_state,
            Some(hint),
            &format!("{op_id}:wf_review"),
            at,
        )?;
    }

    Ok(CoordinatedReview {
        task_id: task.task_id,
        project_id: task.project_id,
        repo_diffs,
        approved,
        reviewer_note: reviewer_note.to_owned(),
    })
}

pub fn merge_task(
    store: &mut Store,
    project: &MultiRepoProject,
    task_id: &str,
    cleanup_worktrees: bool,
    author: &GitAuthor,
    op_id: &str,
    at: &str,
) -> Result<CoordinatedMergeResult> {
    let mut task = load_task(store, &project.project_id, task_id)?.ok_or_else(|| {
        Error::NotFound(format!(
            "coordinated task '{task_id}' in project '{}'",
            project.project_id
        ))
    })?;
    if task.state != CoordinatedTaskState::Reviewed || !task.review_approved {
        return Err(Error::Invalid(format!(
            "cannot merge task '{task_id}': must be reviewed and approved first (current state: '{}')",
            task.state.as_str()
        )));
    }

    // Pre-flight checks across all participating repos before modifying any branch.
    let mut previous_heads: BTreeMap<String, String> = BTreeMap::new();
    let mut original_branches: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (alias, wt) in &task.worktrees {
        if git::is_dirty(&wt.repo_root)? {
            return Err(Error::Invalid(format!(
                "primary checkout for repo '{alias}' has uncommitted changes"
            )));
        }
        if git::is_dirty(&wt.worktree_path)? {
            return Err(Error::Invalid(format!(
                "coordinated worktree for repo '{alias}' has uncommitted changes"
            )));
        }
        let prev = git::rev_parse(&wt.repo_root, &wt.base_branch)?;
        let orig = git::current_branch(&wt.repo_root)?;
        previous_heads.insert(alias.clone(), prev);
        original_branches.insert(alias.clone(), orig);
    }

    let worktrees = task.worktrees.clone();
    let mut merged_commits: BTreeMap<String, String> = BTreeMap::new();
    let mut merged_aliases: Vec<String> = Vec::new();

    for (alias, wt) in &worktrees {
        let current = git::current_branch(&wt.repo_root)?;
        if current.as_deref() != Some(wt.base_branch.as_str()) {
            git::checkout_branch(&wt.repo_root, &wt.base_branch)?;
        }
        let message = format!(
            "merge coordinated task {} ({}): {}",
            task.task_id, alias, task.title
        );
        match git::merge_no_ff(&wt.repo_root, &wt.branch, &message, author) {
            Ok(commit_oid) => {
                merged_commits.insert(alias.clone(), commit_oid);
                merged_aliases.push(alias.clone());
            }
            Err(error) => {
                git::abort_merge(&wt.repo_root);
                if let Some(Some(orig)) = original_branches.get(alias) {
                    if orig != &wt.base_branch {
                        let _ = git::checkout_branch(&wt.repo_root, orig);
                    }
                }
                let mut rolled_back = Vec::new();
                for prev_alias in &merged_aliases {
                    if let (Some(prev_wt), Some(prev_head)) =
                        (worktrees.get(prev_alias), previous_heads.get(prev_alias))
                    {
                        let _ = git::checkout_branch(&prev_wt.repo_root, &prev_wt.base_branch);
                        let _ = git::reset_hard(&prev_wt.repo_root, prev_head);
                        if let Some(Some(orig)) = original_branches.get(prev_alias) {
                            if orig != &prev_wt.base_branch {
                                let _ = git::checkout_branch(&prev_wt.repo_root, orig);
                            }
                        }
                        rolled_back.push(prev_alias.clone());
                    }
                }

                let expected_rev = task.rev;
                task.state = CoordinatedTaskState::RolledBack;
                save_task(
                    store,
                    &mut task,
                    expected_rev,
                    "multirepo.task.rolled_back",
                    op_id,
                    at,
                )?;
                let wf_id = linked_workflow_id(task_id);
                if let Some(wf) = workflow::load_workflow(store, &project.project_id, &wf_id)? {
                    let _ = workflow::update_workflow_state(
                        store,
                        &project.project_id,
                        &wf_id,
                        wf.rev,
                        WorkflowState::Paused,
                        Some(format!(
                            "התנגשות מיזוג במאגר '{alias}'; כל המאגרים הוחזרו למצבם הקודם."
                        )),
                        &format!("{op_id}:wf_rollback"),
                        at,
                    )?;
                }

                return Err(Error::MergeConflict {
                    repo_alias: alias.clone(),
                    detail: error.to_string(),
                    rolled_back,
                });
            }
        }
    }

    if cleanup_worktrees {
        for wt in task.worktrees.values() {
            let _ = git::remove_worktree(&wt.repo_root, &wt.worktree_path, false);
        }
    }

    let expected_rev = task.rev;
    task.state = CoordinatedTaskState::Merged;
    task.merged_commits = merged_commits.clone();
    save_task(
        store,
        &mut task,
        expected_rev,
        "multirepo.task.merged",
        op_id,
        at,
    )?;

    let wf_id = linked_workflow_id(task_id);
    if let Some(mut wf) = workflow::load_workflow(store, &project.project_id, &wf_id)? {
        for (idx, change) in task.repo_changes.iter().enumerate() {
            let step_id = format!("repo:{}", change.repo_alias);
            wf = workflow::complete_workflow_step(
                store,
                &project.project_id,
                &wf_id,
                wf.rev,
                &step_id,
                &format!("{op_id}:wf_step_{idx}"),
                at,
            )?;
        }
        let _ = workflow::update_workflow_state(
            store,
            &project.project_id,
            &wf_id,
            wf.rev,
            WorkflowState::Done,
            Some("המשימה הרב-מאגרית מוזגה בהצלחה בכל המאגרים.".into()),
            &format!("{op_id}:wf_done"),
            at,
        )?;
    }

    Ok(CoordinatedMergeResult {
        task_id: task.task_id,
        project_id: task.project_id,
        merged_commits,
        previous_heads,
    })
}

pub(crate) fn linked_workflow_id(task_id: &str) -> String {
    format!("task:{task_id}")
}

fn rollback_created_worktrees(created: &[(PathBuf, PathBuf)]) {
    for (repo_root, wt_path) in created.iter().rev() {
        let _ = git::remove_worktree(repo_root, wt_path, true);
    }
}

fn save_task(
    store: &mut Store,
    record: &mut CoordinatedTaskRecord,
    expected_rev: i64,
    kind: &str,
    op_id: &str,
    at: &str,
) -> Result<()> {
    let entity_id = format!("{MULTIREPO_TASK_PREFIX}{}", record.task_id);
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

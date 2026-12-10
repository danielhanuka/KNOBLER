//! KNOBLER project intelligence, multi-repository coordination and zero-setup bootstrap.
//!
//! Covers:
//! - PRJ-01: Repository discovery under configured roots, duplicate clone detection by
//!   canonical remote URL or root commit, branch and worktree tracking, ADR log, and
//!   unfinished workflow resumption after restart.
//! - PRJ-02: Multi-repository projects with coordinated worktrees, unified review and
//!   all-or-nothing coordinated merge.
//! - PRJ-03: Zero manual setup creating folders, repositories, worktrees, `.knobler/`
//!   harness files and launching CLIs directly without owner terminal commands.

pub mod adr;
mod codec;
pub mod discovery;
pub mod git;
pub mod multirepo;
pub mod setup;
pub mod workflow;

#[cfg(test)]
mod tests;

use std::fmt;
use std::io;
use std::path::Path;

use knobler_store::{Event, Store};
use sha2::{Digest, Sha256};

pub use adr::{AdrDraft, AdrEntry, AdrStatus};
pub use discovery::{DiscoveredRepo, DiscoveryConfig, DiscoveryReport, DuplicateGroup, SkippedPath};
pub use git::{BranchInfo, GitAuthor, GitDiffSummary, GitRepoSnapshot, WorktreeInfo};
pub use multirepo::{
    CoordinatedMergeResult, CoordinatedReview, CoordinatedTaskPlan, CoordinatedTaskRecord,
    CoordinatedTaskState, CoordinatedWorkspace, CoordinatedWorktree, MultiRepoProject,
    RepoChangePlan, RepoDiffReport, RepoMember,
};
pub use setup::{
    BootstrapResult, CliLaunchOutcome, CliLaunchSpec, CliLauncher, HarnessInitSpec,
    ProcessCliLauncher, ProjectBootstrapSpec, RepoSetupSpec,
};
pub use workflow::{ResumeOffer, WorkflowDraft, WorkflowRecord, WorkflowState, WorkflowStep};

/// Crate name used by workspace smoke tests.
pub const NAME: &str = "knobler-projects";

pub type Result<T> = std::result::Result<T, Error>;

/// Typed error returned by project intelligence operations.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Store(knobler_store::Error),
    Git {
        command: String,
        detail: String,
    },
    Invalid(String),
    NotFound(String),
    MergeConflict {
        repo_alias: String,
        detail: String,
        rolled_back: Vec<String>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Store(error) => error.fmt(f),
            Self::Git { command, detail } => write!(f, "git command '{command}' failed: {detail}"),
            Self::Invalid(detail) => write!(f, "invalid project operation: {detail}"),
            Self::NotFound(detail) => write!(f, "not found: {detail}"),
            Self::MergeConflict {
                repo_alias,
                detail,
                rolled_back,
            } => write!(
                f,
                "merge conflict in repo '{repo_alias}' (rolled back: {:?}): {detail}",
                rolled_back
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<knobler_store::Error> for Error {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

/// High-level facade for KNOBLER project intelligence backed by the durable daemon journal.
pub struct ProjectIntelligence {
    store: Store,
    author: GitAuthor,
}

impl ProjectIntelligence {
    /// Open project intelligence against a daemon journal data root.
    pub fn open(store_root: &Path) -> Result<Self> {
        Ok(Self {
            store: Store::open(store_root)?,
            author: GitAuthor::default(),
        })
    }

    /// Wrap an already-open daemon `Store`.
    pub fn from_store(store: Store) -> Self {
        Self {
            store,
            author: GitAuthor::default(),
        }
    }

    pub fn with_author(mut self, author: GitAuthor) -> Self {
        self.author = author;
        self
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }

    /// Discover repositories under configured roots, detect duplicates and record the inventory.
    pub fn discover(
        &mut self,
        config: &DiscoveryConfig,
        op_id: &str,
        at: &str,
    ) -> Result<DiscoveryReport> {
        let report = discovery::discover_repositories(config)?;
        discovery::record_discovery_snapshot(&mut self.store, &report, op_id, at)?;
        Ok(report)
    }

    /// Register or update a single- or multi-repository project in the daemon journal.
    pub fn register_project(
        &mut self,
        project: MultiRepoProject,
        op_id: &str,
        at: &str,
    ) -> Result<MultiRepoProject> {
        multirepo::register_project(&mut self.store, project, op_id, at)
    }

    pub fn get_project(&self, project_id: &str) -> Result<Option<MultiRepoProject>> {
        multirepo::get_project(&self.store, project_id)
    }

    pub fn list_projects(&self) -> Result<Vec<MultiRepoProject>> {
        multirepo::list_projects(&self.store)
    }

    /// Bootstrap a project with zero manual terminal commands: folders, repos, harness files.
    pub fn bootstrap_project(
        &mut self,
        spec: &ProjectBootstrapSpec,
        op_id: &str,
        at: &str,
    ) -> Result<BootstrapResult> {
        setup::bootstrap_project(&mut self.store, spec, op_id, at)
    }

    /// Record a new ADR into the project's `.knobler/decisions/` directory and the journal.
    pub fn record_adr(
        &mut self,
        project_id: &str,
        draft: &AdrDraft,
        op_id: &str,
        at: &str,
    ) -> Result<AdrEntry> {
        let project = self.require_project(project_id)?;
        adr::record_adr(
            &mut self.store,
            project_id,
            &project.workspace_root,
            draft,
            op_id,
            at,
        )
    }

    /// Record a superseding ADR and mark the earlier decision as superseded.
    pub fn supersede_adr(
        &mut self,
        project_id: &str,
        old_number: u32,
        new_draft: &AdrDraft,
        op_id: &str,
        at: &str,
    ) -> Result<(AdrEntry, AdrEntry)> {
        let project = self.require_project(project_id)?;
        adr::supersede_adr(
            &mut self.store,
            project_id,
            &project.workspace_root,
            old_number,
            new_draft,
            op_id,
            at,
        )
    }

    pub fn list_adrs(&self, project_id: &str) -> Result<Vec<AdrEntry>> {
        adr::list_adrs(&self.store, project_id)
    }

    pub fn create_workflow(
        &mut self,
        draft: WorkflowDraft,
        op_id: &str,
        at: &str,
    ) -> Result<WorkflowRecord> {
        workflow::create_workflow(&mut self.store, draft, op_id, at)
    }

    pub fn update_workflow_state(
        &mut self,
        project_id: &str,
        workflow_id: &str,
        expected_rev: i64,
        state: WorkflowState,
        resume_hint_he: Option<String>,
        op_id: &str,
        at: &str,
    ) -> Result<WorkflowRecord> {
        workflow::update_workflow_state(
            &mut self.store,
            project_id,
            workflow_id,
            expected_rev,
            state,
            resume_hint_he,
            op_id,
            at,
        )
    }

    pub fn complete_workflow_step(
        &mut self,
        project_id: &str,
        workflow_id: &str,
        expected_rev: i64,
        step_id: &str,
        op_id: &str,
        at: &str,
    ) -> Result<WorkflowRecord> {
        workflow::complete_workflow_step(
            &mut self.store,
            project_id,
            workflow_id,
            expected_rev,
            step_id,
            op_id,
            at,
        )
    }

    /// Offer all unfinished workflows for resume (across one project or all projects) after restart.
    pub fn unfinished_workflows(&self, project_id: Option<&str>) -> Result<Vec<ResumeOffer>> {
        workflow::unfinished_workflows(&self.store, project_id)
    }

    /// Resume an unfinished workflow without re-running already completed steps.
    pub fn resume_workflow(
        &mut self,
        project_id: &str,
        workflow_id: &str,
        op_id: &str,
        at: &str,
    ) -> Result<WorkflowRecord> {
        workflow::resume_workflow(&mut self.store, project_id, workflow_id, op_id, at)
    }

    /// Plan a coordinated task spanning one or more repositories in a project.
    pub fn plan_multirepo_task(
        &mut self,
        plan: CoordinatedTaskPlan,
        op_id: &str,
        at: &str,
    ) -> Result<CoordinatedTaskRecord> {
        let project = self.require_project(&plan.project_id)?;
        multirepo::plan_task(&mut self.store, &project, plan, op_id, at)
    }

    /// Create coordinated worktrees across all repositories participating in a task.
    pub fn prepare_multirepo_worktrees(
        &mut self,
        project_id: &str,
        task_id: &str,
        op_id: &str,
        at: &str,
    ) -> Result<CoordinatedWorkspace> {
        let project = self.require_project(project_id)?;
        multirepo::prepare_worktrees(&mut self.store, &project, task_id, op_id, at)
    }

    /// Review all repository diffs of a coordinated task together as one unit.
    pub fn review_multirepo_task(
        &mut self,
        project_id: &str,
        task_id: &str,
        approved: bool,
        reviewer_note: &str,
        op_id: &str,
        at: &str,
    ) -> Result<CoordinatedReview> {
        let project = self.require_project(project_id)?;
        multirepo::review_task(
            &mut self.store,
            &project,
            task_id,
            approved,
            reviewer_note,
            op_id,
            at,
        )
    }

    /// Merge all approved repositories of a coordinated task together, rolling back on conflict.
    pub fn merge_multirepo_task(
        &mut self,
        project_id: &str,
        task_id: &str,
        cleanup_worktrees: bool,
        op_id: &str,
        at: &str,
    ) -> Result<CoordinatedMergeResult> {
        let project = self.require_project(project_id)?;
        multirepo::merge_task(
            &mut self.store,
            &project,
            task_id,
            cleanup_worktrees,
            &self.author,
            op_id,
            at,
        )
    }

    pub fn load_multirepo_task(
        &self,
        project_id: &str,
        task_id: &str,
    ) -> Result<Option<CoordinatedTaskRecord>> {
        multirepo::load_task(&self.store, project_id, task_id)
    }

    /// Launch an official tool/provider CLI directly inside a prepared workspace.
    pub fn launch_cli(
        &self,
        launcher: &dyn CliLauncher,
        spec: &CliLaunchSpec,
    ) -> Result<CliLaunchOutcome> {
        launcher.launch(spec)
    }

    fn require_project(&self, project_id: &str) -> Result<MultiRepoProject> {
        self.get_project(project_id)?
            .ok_or_else(|| Error::NotFound(format!("project '{project_id}'")))
    }
}

pub(crate) fn load_all_events(store: &Store) -> Result<Vec<Event>> {
    let mut all = Vec::new();
    let mut cursor = 0i64;
    loop {
        let batch = store.events_after(cursor, 500)?;
        if batch.is_empty() {
            break;
        }
        if let Some(last) = batch.last() {
            cursor = last.seq;
        }
        all.extend(batch);
    }
    Ok(all)
}

pub(crate) fn derive_id(prefix: &str, input: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"KNOBLER projects id v1\0");
    digest.update(prefix.as_bytes());
    digest.update(b"\0");
    digest.update(input.as_bytes());
    let bytes = digest.finalize();
    let hex: String = bytes[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{prefix}_{hex}")
}

pub(crate) fn validate_identifier(value: &str, label: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || value.contains("..")
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(Error::Invalid(format!(
            "{label} must be 1..=128 safe ASCII identifier characters: '{value}'"
        )));
    }
    Ok(())
}

//! Zero manual setup: create project folders, repositories, worktrees, harness files and launch CLIs (PRJ-03).

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use knobler_store::Store;

use crate::adr::write_atomic;
use crate::git::{self, GitAuthor};
use crate::multirepo::{self, MultiRepoProject, RepoMember};
use crate::{Error, Result, validate_identifier};

const HARNESS_SUBDIRS: &[&str] = &[
    "skills",
    "policies",
    "hooks",
    "agents",
    "templates",
    "tests",
    "decisions",
    "failures",
    "worktrees",
];

const DEFAULT_STRIP_ENV: &[&str] = &[
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENROUTER_API_KEY",
];

/// Specification for one repository during zero-setup project bootstrap.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RepoSetupSpec {
    /// Attach an existing Git repository already on disk.
    Existing {
        alias: String,
        path: PathBuf,
        default_branch: Option<String>,
    },
    /// Create folder, initialize Git repository and make an initial commit with zero owner commands.
    CreateNew {
        alias: String,
        relative_dir: PathBuf,
        default_branch: String,
        initial_commit_message: String,
        readme_content: Option<String>,
    },
}

/// Default harness files created under `<workspace_root>/.knobler/` when absent.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HarnessInitSpec {
    pub agents_md: Option<String>,
    pub default_policy_yaml: Option<String>,
}

/// Complete specification for zero-manual-setup project creation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectBootstrapSpec {
    pub project_id: String,
    pub name: String,
    pub workspace_root: PathBuf,
    pub repos: Vec<RepoSetupSpec>,
    pub harness: HarnessInitSpec,
    pub author: GitAuthor,
}

/// Outcome of zero-setup project bootstrap.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BootstrapResult {
    pub project: MultiRepoProject,
    pub harness_dir: PathBuf,
    pub created_dirs: Vec<PathBuf>,
    pub created_files: Vec<PathBuf>,
    pub initialized_repos: Vec<PathBuf>,
}

/// Non-shell specification for launching an official tool or provider CLI inside a prepared workspace.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliLaunchSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub strip_env: Vec<String>,
    pub stdin_data: Option<Vec<u8>>,
}

impl CliLaunchSpec {
    pub fn new(program: impl Into<PathBuf>, args: Vec<String>, cwd: PathBuf) -> Self {
        Self {
            program: program.into(),
            args,
            cwd,
            env: BTreeMap::new(),
            strip_env: DEFAULT_STRIP_ENV.iter().map(|k| (*k).to_owned()).collect(),
            stdin_data: None,
        }
    }
}

/// Observed result of launching a CLI process.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CliLaunchOutcome {
    pub program: PathBuf,
    pub cwd: PathBuf,
    pub exit_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Abstraction for launching official CLIs directly from KNOBLER without owner terminal commands.
pub trait CliLauncher {
    fn launch(&self, spec: &CliLaunchSpec) -> Result<CliLaunchOutcome>;
}

/// Standard OS process launcher that executes the target binary directly without a shell wrapper.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessCliLauncher;

impl CliLauncher for ProcessCliLauncher {
    fn launch(&self, spec: &CliLaunchSpec) -> Result<CliLaunchOutcome> {
        if spec.program.as_os_str().is_empty() {
            return Err(Error::Invalid("CLI program path cannot be empty".into()));
        }
        if !spec.cwd.is_dir() {
            return Err(Error::NotFound(format!(
                "CLI working directory does not exist: {}",
                spec.cwd.display()
            )));
        }

        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        if spec.stdin_data.is_some() {
            command.stdin(Stdio::piped());
        } else {
            command.stdin(Stdio::null());
        }

        for key in &spec.strip_env {
            command.env_remove(key);
        }
        for (key, value) in &spec.env {
            command.env(key, value);
        }

        let mut child = command.spawn()?;
        if let Some(bytes) = &spec.stdin_data {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(bytes)?;
            }
        }
        let output = child.wait_with_output()?;
        Ok(CliLaunchOutcome {
            program: spec.program.clone(),
            cwd: spec.cwd.clone(),
            exit_code: output.status.code(),
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Create folders, Git repositories, `.knobler/` harness files and register the project with zero owner commands.
pub fn bootstrap_project(
    store: &mut Store,
    spec: &ProjectBootstrapSpec,
    op_id: &str,
    at: &str,
) -> Result<BootstrapResult> {
    validate_identifier(&spec.project_id, "project_id")?;
    if spec.name.trim().is_empty() {
        return Err(Error::Invalid("project name cannot be empty".into()));
    }
    if spec.repos.is_empty() {
        return Err(Error::Invalid(
            "bootstrap requires at least one repository".into(),
        ));
    }

    let mut created_dirs = Vec::new();
    let mut created_files = Vec::new();
    let mut initialized_repos = Vec::new();

    if !spec.workspace_root.exists() {
        fs::create_dir_all(&spec.workspace_root)?;
        created_dirs.push(fs::canonicalize(&spec.workspace_root)?);
    }
    let workspace_root = fs::canonicalize(&spec.workspace_root)?;

    let harness_dir = workspace_root.join(".knobler");
    if !harness_dir.exists() {
        fs::create_dir_all(&harness_dir)?;
        created_dirs.push(harness_dir.clone());
    }
    for sub in HARNESS_SUBDIRS {
        let dir = harness_dir.join(sub);
        if !dir.exists() {
            fs::create_dir_all(&dir)?;
            created_dirs.push(dir);
        }
    }

    let mut members = Vec::with_capacity(spec.repos.len());
    for repo_spec in &spec.repos {
        match repo_spec {
            RepoSetupSpec::Existing {
                alias,
                path,
                default_branch,
            } => {
                validate_identifier(alias, "repo alias")?;
                let snapshot = git::inspect_repo(path)?;
                let branch = default_branch
                    .clone()
                    .or(snapshot.head_branch)
                    .unwrap_or_else(|| "main".into());
                members.push(RepoMember {
                    alias: alias.clone(),
                    path: snapshot.path,
                    default_branch: branch,
                });
            }
            RepoSetupSpec::CreateNew {
                alias,
                relative_dir,
                default_branch,
                initial_commit_message,
                readme_content,
            } => {
                validate_identifier(alias, "repo alias")?;
                validate_relative_subpath(relative_dir)?;
                let repo_dir = workspace_root.join(relative_dir);
                let existed = repo_dir.exists();
                let canonical_repo = if repo_dir.join(".git").exists() {
                    fs::canonicalize(&repo_dir)?
                } else {
                    let initialized = git::init_repo(&repo_dir, default_branch)?;
                    if !existed {
                        created_dirs.push(initialized.clone());
                    }
                    initialized_repos.push(initialized.clone());
                    initialized
                };

                let readme_path = canonical_repo.join("README.md");
                if !readme_path.exists() {
                    let body = readme_content.clone().unwrap_or_else(|| {
                        format!(
                            "# {} ({})\n\nנוצר אוטומטית על ידי KNOBLER ללא פקודות טרמינל.\n",
                            spec.name, alias
                        )
                    });
                    write_atomic(&readme_path, body.as_bytes())?;
                    created_files.push(readme_path);
                }

                let snapshot = git::inspect_repo(&canonical_repo)?;
                if snapshot.head_commit.is_none() {
                    let msg = if initial_commit_message.trim().is_empty() {
                        "chore: initial KNOBLER bootstrap commit"
                    } else {
                        initial_commit_message.as_str()
                    };
                    git::commit_all(&canonical_repo, msg, &spec.author)?;
                }

                members.push(RepoMember {
                    alias: alias.clone(),
                    path: canonical_repo,
                    default_branch: default_branch.clone(),
                });
            }
        }
    }

    // Write default harness files non-destructively (preserve existing owner customizations).
    let agents_path = harness_dir.join("AGENTS.md");
    if !agents_path.exists() {
        let content = spec
            .harness
            .agents_md
            .clone()
            .unwrap_or_else(|| default_agents_md(&spec.name, &spec.project_id));
        write_atomic(&agents_path, content.as_bytes())?;
        created_files.push(agents_path);
    }

    let policy_path = harness_dir.join("policies").join("default.yaml");
    if !policy_path.exists() {
        let content = spec
            .harness
            .default_policy_yaml
            .clone()
            .unwrap_or_else(default_policy_yaml);
        write_atomic(&policy_path, content.as_bytes())?;
        created_files.push(policy_path);
    }

    let project = MultiRepoProject::new(
        spec.project_id.clone(),
        spec.name.clone(),
        workspace_root,
        members,
    )?;

    let manifest_path = harness_dir.join("project.json");
    let manifest_bytes = project.encode()?;
    write_atomic(&manifest_path, &manifest_bytes)?;
    created_files.push(manifest_path);

    let registered = multirepo::register_project(store, project, op_id, at)?;

    Ok(BootstrapResult {
        project: registered,
        harness_dir,
        created_dirs,
        created_files,
        initialized_repos,
    })
}

fn validate_relative_subpath(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() || path.is_absolute() {
        return Err(Error::Invalid(format!(
            "repository path must be a non-empty relative path: {}",
            path.display()
        )));
    }
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(Error::Invalid(format!(
                "repository relative path cannot contain traversal components: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn default_agents_md(project_name: &str, project_id: &str) -> String {
    format!(
        "# {project_name} (`{project_id}`)\n\n\
         Project harness initialized automatically by KNOBLER.\n\n\
         - Runtime spend limit: USD 0.\n\
         - Only the gate runner may mark steps DONE.\n\
         - Architecture decisions live in `.knobler/decisions/ADR-*.md`.\n"
    )
}

fn default_policy_yaml() -> String {
    "version: 1\nbudget_usd: 0\nrequire_owner_approval: true\ngate_only_done: true\n".into()
}

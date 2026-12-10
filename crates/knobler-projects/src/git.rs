//! Safe, non-interactive Git inspection and worktree/merge operations.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Error, Result};

/// Identity passed to Git for KNOBLER-created bootstrap commits and coordinated merges.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitAuthor {
    pub name: String,
    pub email: String,
}

impl Default for GitAuthor {
    fn default() -> Self {
        Self {
            name: "KNOBLER".into(),
            email: "knobler@local".into(),
        }
    }
}

/// Metadata for a local Git branch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BranchInfo {
    pub name: String,
    pub commit: String,
    pub upstream: Option<String>,
    pub is_head: bool,
}

/// Metadata for a Git worktree reported by `git worktree list --porcelain`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
}

/// Complete read-only inspection snapshot of a Git repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitRepoSnapshot {
    pub path: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    pub is_linked_worktree: bool,
    pub remotes: BTreeMap<String, String>,
    pub normalized_remotes: BTreeSet<String>,
    pub root_commits: BTreeSet<String>,
    pub head_branch: Option<String>,
    pub head_commit: Option<String>,
    pub branches: Vec<BranchInfo>,
    pub worktrees: Vec<WorktreeInfo>,
    pub dirty: bool,
}

/// Summary of committed changes in a worktree relative to a base commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GitDiffSummary {
    pub changed_files: Vec<String>,
    pub commits_ahead: u64,
    pub diff_text: String,
    pub clean_working_tree: bool,
}

fn git_cmd(cwd: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["--no-optional-locks", "--no-replace-objects"])
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    cmd
}

pub(crate) fn run_git(cwd: &Path, args: &[&str]) -> Result<String> {
    let output = git_cmd(cwd).args(args).output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        Err(Error::Git {
            command: format!("git {}", args.join(" ")),
            detail,
        })
    }
}

fn run_git_optional(cwd: &Path, args: &[&str]) -> Result<Option<String>> {
    let output = git_cmd(cwd).args(args).output()?;
    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(text))
        }
    } else {
        Ok(None)
    }
}

fn resolve_git_path(repo_root: &Path, raw: &str) -> PathBuf {
    let candidate = Path::new(raw.trim());
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        repo_root.join(candidate)
    };
    fs::canonicalize(&joined).unwrap_or(joined)
}

/// Canonicalize a Git remote URL for duplicate detection without keeping credentials.
pub fn normalize_remote_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if let Some(rest) = trimmed.strip_prefix("file://") {
        return normalize_local_remote(rest);
    }

    if let Some((scheme, rest)) = split_scheme(trimmed) {
        let scheme_lower = scheme.to_ascii_lowercase();
        if matches!(
            scheme_lower.as_str(),
            "http" | "https" | "ssh" | "git" | "git+ssh"
        ) {
            return normalize_network_remote(&scheme_lower, rest);
        }
    }

    // SCP-style remote: `[user@]host:path` (colon before any slash, not a Windows drive letter).
    if let Some((left, right)) = trimmed.split_once(':') {
        let looks_like_scp =
            !left.is_empty() && !left.contains('/') && !left.contains('\\') && left.len() > 1;
        if looks_like_scp {
            let host = strip_userinfo(left).to_ascii_lowercase();
            let path = normalize_remote_path(right);
            return format!("{host}/{path}");
        }
    }

    normalize_local_remote(trimmed)
}

fn split_scheme(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.is_empty()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        Some((scheme, rest))
    } else {
        None
    }
}

fn strip_userinfo(authority: &str) -> &str {
    match authority.rsplit_once('@') {
        Some((_, host)) => host,
        None => authority,
    }
}

fn normalize_network_remote(scheme: &str, rest: &str) -> String {
    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx + 1..]),
        None => (rest, ""),
    };
    let host_port = strip_userinfo(authority).to_ascii_lowercase();
    let host = strip_default_port(scheme, &host_port);
    let path = normalize_remote_path(path_part);
    if path.is_empty() {
        host.to_owned()
    } else {
        format!("{host}/{path}")
    }
}

fn strip_default_port<'a>(scheme: &str, host_port: &'a str) -> &'a str {
    let default_port = match scheme {
        "http" => Some(":80"),
        "https" => Some(":443"),
        "ssh" | "git+ssh" => Some(":22"),
        "git" => Some(":9418"),
        _ => None,
    };
    if let Some(suffix) = default_port {
        if let Some(stripped) = host_port.strip_suffix(suffix) {
            return stripped;
        }
    }
    host_port
}

fn normalize_remote_path(path: &str) -> String {
    let trimmed = path.trim().trim_matches('/');
    let without_git = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    without_git.trim_end_matches('/').to_owned()
}

fn normalize_local_remote(raw: &str) -> String {
    let cleaned = raw.trim().trim_end_matches('/');
    let path = Path::new(cleaned);
    let resolved = if path.exists() {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        let with_git = PathBuf::from(format!("{cleaned}.git"));
        if with_git.exists() {
            fs::canonicalize(&with_git).unwrap_or(with_git)
        } else {
            path.to_path_buf()
        }
    };
    let text = resolved.to_string_lossy();
    let trimmed = text.trim_end_matches('/');
    let without_git = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    format!("local:{without_git}")
}

/// Inspect a Git repository or linked worktree in read-only mode.
pub fn inspect_repo(repo_root: &Path) -> Result<GitRepoSnapshot> {
    let canonical_root = fs::canonicalize(repo_root)?;
    let raw_git_dir = run_git(&canonical_root, &["rev-parse", "--git-dir"])?;
    let raw_common_dir = run_git(&canonical_root, &["rev-parse", "--git-common-dir"])?;
    let git_dir = resolve_git_path(&canonical_root, &raw_git_dir);
    let common_dir = resolve_git_path(&canonical_root, &raw_common_dir);
    let is_linked_worktree = git_dir != common_dir;

    let remote_names = run_git(&canonical_root, &["remote"])?;
    let mut remotes = BTreeMap::new();
    let mut normalized_remotes = BTreeSet::new();
    for name in remote_names.lines().map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(url) = run_git_optional(&canonical_root, &["remote", "get-url", "--", name])? {
            let normalized = normalize_remote_url(&url);
            if !normalized.is_empty() {
                normalized_remotes.insert(normalized);
            }
            remotes.insert(name.to_owned(), url);
        }
    }

    let root_commits_out = run_git(&canonical_root, &["rev-list", "--max-parents=0", "--all"])?;
    let root_commits: BTreeSet<String> = root_commits_out
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();

    let head_branch = run_git_optional(&canonical_root, &["symbolic-ref", "--short", "-q", "HEAD"])?;
    let head_commit = run_git_optional(&canonical_root, &["rev-parse", "--verify", "-q", "HEAD"])?;
    let branches = list_branches(&canonical_root)?;
    let worktrees = list_worktrees(&canonical_root)?;
    let dirty = is_dirty(&canonical_root)?;

    Ok(GitRepoSnapshot {
        path: canonical_root,
        git_dir,
        common_dir,
        is_linked_worktree,
        remotes,
        normalized_remotes,
        root_commits,
        head_branch,
        head_commit,
        branches,
        worktrees,
        dirty,
    })
}

pub fn list_branches(repo_root: &Path) -> Result<Vec<BranchInfo>> {
    let out = run_git(
        repo_root,
        &[
            "for-each-ref",
            "--format=%(refname:short)%09%(objectname)%09%(upstream:short)%09%(HEAD)",
            "refs/heads",
        ],
    )?;
    let mut branches = Vec::new();
    for line in out.lines().filter(|line| !line.is_empty()) {
        let mut parts = line.split('\t');
        let name = parts.next().unwrap_or("").to_owned();
        let commit = parts.next().unwrap_or("").to_owned();
        let upstream_raw = parts.next().unwrap_or("");
        let head_marker = parts.next().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        branches.push(BranchInfo {
            name,
            commit,
            upstream: if upstream_raw.is_empty() {
                None
            } else {
                Some(upstream_raw.to_owned())
            },
            is_head: head_marker.trim() == "*",
        });
    }
    Ok(branches)
}

pub fn list_worktrees(repo_root: &Path) -> Result<Vec<WorktreeInfo>> {
    let out = run_git(repo_root, &["worktree", "list", "--porcelain"])?;
    Ok(parse_worktree_porcelain(&out))
}

pub(crate) fn parse_worktree_porcelain(text: &str) -> Vec<WorktreeInfo> {
    let mut worktrees = Vec::new();
    let mut current: Option<WorktreeInfo> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            if let Some(item) = current.take() {
                worktrees.push(item);
            }
            continue;
        }
        if let Some(raw_path) = line.strip_prefix("worktree ") {
            if let Some(item) = current.take() {
                worktrees.push(item);
            }
            let path = PathBuf::from(raw_path);
            let canonical = fs::canonicalize(&path).unwrap_or(path);
            current = Some(WorktreeInfo {
                path: canonical,
                head: None,
                branch: None,
                detached: false,
                bare: false,
                locked: false,
                prunable: false,
            });
        } else if let Some(item) = current.as_mut() {
            if let Some(head) = line.strip_prefix("HEAD ") {
                item.head = Some(head.trim().to_owned());
            } else if let Some(branch_ref) = line.strip_prefix("branch ") {
                let short = branch_ref
                    .trim()
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch_ref.trim());
                item.branch = Some(short.to_owned());
            } else if line == "detached" {
                item.detached = true;
            } else if line == "bare" {
                item.bare = true;
            } else if line == "locked" || line.starts_with("locked ") {
                item.locked = true;
            } else if line == "prunable" || line.starts_with("prunable ") {
                item.prunable = true;
            }
        }
    }
    if let Some(item) = current {
        worktrees.push(item);
    }
    worktrees
}

pub fn is_dirty(repo_root: &Path) -> Result<bool> {
    let out = run_git(repo_root, &["status", "--porcelain"])?;
    Ok(!out.trim().is_empty())
}

pub fn init_repo(path: &Path, default_branch: &str) -> Result<PathBuf> {
    if default_branch.trim().is_empty() {
        return Err(Error::Invalid("default branch cannot be empty".into()));
    }
    fs::create_dir_all(path)?;
    run_git(path, &["init", "-b", default_branch])?;
    Ok(fs::canonicalize(path)?)
}

pub fn commit_all(repo_root: &Path, message: &str, author: &GitAuthor) -> Result<String> {
    run_git(repo_root, &["add", "-A"])?;
    let name_cfg = format!("user.name={}", author.name);
    let email_cfg = format!("user.email={}", author.email);
    run_git(
        repo_root,
        &[
            "-c",
            &name_cfg,
            "-c",
            &email_cfg,
            "commit",
            "-m",
            message,
        ],
    )?;
    rev_parse(repo_root, "HEAD")
}

pub fn rev_parse(repo_root: &Path, rev: &str) -> Result<String> {
    Ok(run_git(repo_root, &["rev-parse", "--verify", rev])?
        .trim()
        .to_owned())
}

pub fn branch_exists(repo_root: &Path, branch: &str) -> Result<bool> {
    let ref_name = format!("refs/heads/{branch}");
    let output = git_cmd(repo_root)
        .args(["show-ref", "--verify", "--quiet", &ref_name])
        .output()?;
    Ok(output.status.success())
}

pub fn current_branch(repo_root: &Path) -> Result<Option<String>> {
    run_git_optional(repo_root, &["symbolic-ref", "--short", "-q", "HEAD"])
}

pub fn checkout_branch(repo_root: &Path, branch: &str) -> Result<()> {
    run_git(repo_root, &["checkout", branch])?;
    Ok(())
}

pub fn add_worktree(
    repo_root: &Path,
    worktree_path: &Path,
    branch: &str,
    base_ref: &str,
) -> Result<PathBuf> {
    if let Some(parent) = worktree_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let path_str = crate::codec::path_to_string(worktree_path)?;
    if branch_exists(repo_root, branch)? {
        run_git(repo_root, &["worktree", "add", &path_str, branch])?;
    } else {
        run_git(
            repo_root,
            &["worktree", "add", "-b", branch, &path_str, base_ref],
        )?;
    }
    Ok(fs::canonicalize(worktree_path)?)
}

pub fn remove_worktree(repo_root: &Path, worktree_path: &Path, force: bool) -> Result<()> {
    let path_str = crate::codec::path_to_string(worktree_path)?;
    if force {
        run_git(repo_root, &["worktree", "remove", "--force", &path_str])?;
    } else {
        run_git(repo_root, &["worktree", "remove", &path_str])?;
    }
    Ok(())
}

pub fn merge_no_ff(
    repo_root: &Path,
    source_branch: &str,
    message: &str,
    author: &GitAuthor,
) -> Result<String> {
    let name_cfg = format!("user.name={}", author.name);
    let email_cfg = format!("user.email={}", author.email);
    run_git(
        repo_root,
        &[
            "-c",
            &name_cfg,
            "-c",
            &email_cfg,
            "merge",
            "--no-ff",
            "-m",
            message,
            source_branch,
        ],
    )?;
    rev_parse(repo_root, "HEAD")
}

pub fn abort_merge(repo_root: &Path) {
    let _ = run_git(repo_root, &["merge", "--abort"]);
}

pub fn reset_hard(repo_root: &Path, commit: &str) -> Result<()> {
    run_git(repo_root, &["reset", "--hard", commit])?;
    Ok(())
}

pub fn diff_against_base(worktree_path: &Path, base_commit: &str) -> Result<GitDiffSummary> {
    let range = format!("{base_commit}..HEAD");
    let files_out = run_git(worktree_path, &["diff", "--name-only", &range])?;
    let changed_files: Vec<String> = files_out
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let count_out = run_git(worktree_path, &["rev-list", "--count", &range])?;
    let commits_ahead = count_out
        .trim()
        .parse::<u64>()
        .map_err(|_| Error::Invalid(format!("unexpected rev-list count: {}", count_out.trim())))?;
    let diff_text = run_git(worktree_path, &["diff", &range])?;
    let clean_working_tree = !is_dirty(worktree_path)?;
    Ok(GitDiffSummary {
        changed_files,
        commits_ahead,
        diff_text,
        clean_working_tree,
    })
}

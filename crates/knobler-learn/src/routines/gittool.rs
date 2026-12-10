//! Git operations for a seeded checkout and routine worktrees.
//!
//! Worktrees are detached, so no branch is ever created or collides. Hooks are
//! disabled: a routine never runs a repository's hooks. The owner's global git
//! config is not modified.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::types::{RoutineError, validate_commit};

pub fn init_repo(repo: &Path) -> Result<(), RoutineError> {
    std::fs::create_dir_all(repo)?;
    run(repo, &["init", "-b", "main"])?;
    run(repo, &["config", "user.name", "KNOBLER"])?;
    run(repo, &["config", "user.email", "routines@knobler.local"])?;
    run(repo, &["config", "commit.gpgsign", "false"])?;
    Ok(())
}

pub fn commit_all(repo: &Path, message: &str) -> Result<String, RoutineError> {
    run(repo, &["add", "-A"])?;
    run(repo, &["commit", "--no-verify", "-m", message])?;
    head(repo)
}

pub fn head(repo: &Path) -> Result<String, RoutineError> {
    let sha = run(repo, &["rev-parse", "HEAD"])?;
    validate_commit(&sha)?;
    Ok(sha)
}

/// Check out `commit` in a new directory `<work_root>/<prefix>-<n>`.
pub fn fresh_worktree(
    repo: &Path,
    work_root: &Path,
    prefix: &str,
    commit: &str,
) -> Result<PathBuf, RoutineError> {
    validate_commit(commit)?;
    let work_root = ensure_work_root_outside(repo, work_root)?;
    let mut last = None;
    let mut attempts = 0;
    for number in 1..10_000u32 {
        let dest = work_root.join(format!("{prefix}-{number}"));
        // A rejected candidate leaves its gate log; that name stays taken.
        if dest.exists()
            || work_root
                .join(format!("{prefix}-{number}.gate.txt"))
                .exists()
        {
            continue;
        }
        let dest_str = utf8_path(&dest)?;
        match run(repo, &["worktree", "add", "--detach", &dest_str, commit]) {
            Ok(_) => {
                let got = head(&dest)?;
                if got != commit {
                    return Err(RoutineError::Git(format!(
                        "worktree HEAD {got} != linked commit {commit}"
                    )));
                }
                return Ok(dest);
            }
            // A deleted but still registered path is skipped, not pruned.
            Err(error) => last = Some(error),
        }
        attempts += 1;
        if attempts == 8 {
            break;
        }
    }
    Err(last.unwrap_or_else(|| RoutineError::Git("no free worktree path".into())))
}

/// Remove a worktree this module created and no proposal refers to.
pub fn discard_worktree(repo: &Path, worktree: &Path) -> Result<(), RoutineError> {
    let path = utf8_path(worktree)?;
    run(repo, &["worktree", "remove", "--force", &path])?;
    Ok(())
}

/// Stage everything in a routine worktree and return the patch against `base`.
pub fn staged_patch(worktree: &Path, base: &str) -> Result<(Vec<String>, String), RoutineError> {
    validate_commit(base)?;
    run(worktree, &["add", "-A"])?;
    let names = run(
        worktree,
        &["diff", "--cached", "--no-renames", "--name-only", base],
    )?;
    let patch = run_raw(
        worktree,
        &[
            "diff",
            "--cached",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--binary",
            base,
        ],
    )?;
    Ok((names.lines().map(str::to_owned).collect(), patch))
}

/// Reject a work root that contains the repo or sits inside it.
pub fn ensure_work_root_outside(repo: &Path, work_root: &Path) -> Result<PathBuf, RoutineError> {
    std::fs::create_dir_all(work_root)?;
    let repo = repo.canonicalize()?;
    let work_root = work_root.canonicalize()?;
    if work_root.starts_with(&repo) || repo.starts_with(&work_root) {
        return Err(RoutineError::Validation(
            "work root must sit beside the repository, not inside it",
        ));
    }
    Ok(work_root)
}

fn run(cwd: &Path, args: &[&str]) -> Result<String, RoutineError> {
    Ok(run_raw(cwd, args)?.trim().to_string())
}

fn run_raw(cwd: &Path, args: &[&str]) -> Result<String, RoutineError> {
    let output = git_command()
        .args(["-c", "user.name=KNOBLER"])
        .args(["-c", "user.email=routines@knobler.local"])
        .args(["-c", "commit.gpgsign=false"])
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(args)
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let clipped: String = stderr.trim().chars().take(400).collect();
    Err(RoutineError::Git(format!(
        "git {} failed ({}): {clipped}",
        args.join(" "),
        output.status
    )))
}

/// Git with no owner config and no environment that redirects the repository.
fn git_command() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_NAMESPACE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES");
    command
}

fn utf8_path(path: &Path) -> Result<String, RoutineError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or(RoutineError::Validation("path is not valid UTF-8"))
}

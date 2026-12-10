//! Evaluate one decision-changing fetch in a git worktree that is not the
//! product repository. The candidate files stay in that worktree.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use super::types::{IntelError, is_safe_id, sha256_hex};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Evaluation {
    pub worktree: PathBuf,
    pub base_commit: String,
    pub evidence_sha256: String,
}

pub fn evaluate(
    root: &Path,
    change_id: &str,
    files: &[(&str, &[u8])],
) -> Result<Evaluation, IntelError> {
    if !is_safe_id(change_id) {
        return Err(IntelError::Validation("path"));
    }
    let base = root.join("evaluations").join(change_id);
    let tree = base.join("tree");
    let report = tree.join("evidence").join("report.json");
    if report.is_file() {
        return load_existing(&tree, &report);
    }
    if base.exists() {
        fs::remove_dir_all(&base)?;
    }
    let created = (|| -> Result<Evaluation, IntelError> {
        fs::create_dir_all(&base)?;
        let repo = base.join("repo");
        fs::create_dir_all(&repo)?;
        git(&repo, &["init", "-b", "main"])?;
        fs::write(repo.join("README"), b"knobler intel evaluation baseline\n")?;
        git(&repo, &["add", "README"])?;
        git(
            &repo,
            &[
                "-c",
                "user.name=knobler-intel",
                "-c",
                "user.email=intel@knobler.local",
                "commit",
                "-m",
                "baseline",
            ],
        )?;
        let tree_arg = tree
            .to_str()
            .ok_or(IntelError::Validation("path"))?
            .to_string();
        git(&repo, &["worktree", "add", "--detach", &tree_arg])?;
        for (rel, bytes) in files {
            write_inside(&tree, rel, bytes)?;
        }
        let commit = git(&tree, &["rev-parse", "HEAD"])?;
        let inside = git(&tree, &["rev-parse", "--is-inside-work-tree"])?;
        if inside != "true" || commit.len() < 7 {
            return Err(IntelError::Worktree {
                detail: "worktree did not attach".into(),
            });
        }
        let common = git(&tree, &["rev-parse", "--git-common-dir"])?;
        let common_path = resolve_git_path(&tree, &common)?;
        let repo_git = fs::canonicalize(repo.join(".git"))?;
        if common_path != repo_git {
            return Err(IntelError::Worktree {
                detail: "worktree is not isolated from its parent repo".into(),
            });
        }
        fs::write(
            tree.join("evidence").join("base_commit.txt"),
            format!("{commit}\n"),
        )?;
        if !report.is_file() {
            return Err(IntelError::Validation("path"));
        }
        let bytes = fs::read(&report)?;
        Ok(Evaluation {
            worktree: fs::canonicalize(&tree)?,
            base_commit: commit,
            evidence_sha256: sha256_hex(&bytes),
        })
    })();
    if created.is_err() {
        let _ = fs::remove_dir_all(&base);
    }
    created
}

fn load_existing(tree: &Path, report: &Path) -> Result<Evaluation, IntelError> {
    let bytes = fs::read(report)?;
    let commit = fs::read_to_string(tree.join("evidence").join("base_commit.txt"))
        .unwrap_or_default()
        .trim()
        .to_string();
    Ok(Evaluation {
        worktree: fs::canonicalize(tree)?,
        base_commit: commit,
        evidence_sha256: sha256_hex(&bytes),
    })
}

fn resolve_git_path(tree: &Path, value: &str) -> Result<PathBuf, IntelError> {
    let path = Path::new(value);
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        tree.join(path)
    };
    fs::canonicalize(&joined).map_err(|error| IntelError::Worktree {
        detail: error.to_string(),
    })
}

fn write_inside(root: &Path, rel: &str, bytes: &[u8]) -> Result<(), IntelError> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\0') {
        return Err(IntelError::Validation("path"));
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(IntelError::Validation("path"));
    }
    let path = root.join(rel_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn git(cwd: &Path, args: &[&str]) -> Result<String, IntelError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_AUTHOR_NAME", "knobler-intel")
        .env("GIT_AUTHOR_EMAIL", "intel@knobler.local")
        .env("GIT_COMMITTER_NAME", "knobler-intel")
        .env("GIT_COMMITTER_EMAIL", "intel@knobler.local")
        .output()
        .map_err(|error| IntelError::Worktree {
            detail: error.to_string(),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail: String = stderr.chars().take(400).collect();
        return Err(IntelError::Worktree { detail });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

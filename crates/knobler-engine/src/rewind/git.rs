//! Git operations behind snapshots, rewind and fork. All of them shell out to the system
//! `git`; none rewrites the worktree's `HEAD`, branch or real index except `restore`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, PartialEq, Eq)]
pub struct GitError(pub String);

impl std::fmt::Display for GitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "git: {}", self.0)
    }
}

impl std::error::Error for GitError {}

fn git(dir: &Path, args: &[&str], index: Option<&Path>) -> Result<String, GitError> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(dir)
        .args(["-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false"])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_AUTHOR_NAME", "knobler")
        .env("GIT_AUTHOR_EMAIL", "knobler@localhost")
        .env("GIT_COMMITTER_NAME", "knobler")
        .env("GIT_COMMITTER_EMAIL", "knobler@localhost");
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let output = command.output().map_err(|e| GitError(format!("cannot run git: {e}")))?;
    if !output.status.success() {
        return Err(GitError(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim_end_matches('\n').to_string())
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A throwaway copy of the worktree's index, removed on drop.
struct TempIndex(PathBuf);

impl TempIndex {
    fn new(worktree: &Path) -> Result<Self, GitError> {
        // Locate the index without a `git` subprocess where the layout is the standard one
        // (`git init` main worktree or the linked worktrees `add_worktree` creates), falling
        // back to `rev-parse` for anything unusual. A wrong guess only means the copy is
        // skipped and `add -A` rehashes from scratch: slower, never wrong.
        let real = index_path(worktree).or_else(|| {
            git(worktree, &["rev-parse", "--path-format=absolute", "--git-path", "index"], None)
                .ok()
                .map(PathBuf::from)
        });
        let Some(real) = real else {
            return Err(GitError("cannot locate the worktree index".into()));
        };
        let tmp = real.with_file_name(format!(
            "index.knobler-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        // Copying keeps the stat cache, so `add -A` only rehashes changed files.
        if real.exists() {
            std::fs::copy(&real, &tmp).map_err(|e| GitError(format!("copy index: {e}")))?;
        }
        Ok(Self(tmp))
    }
}

/// `<worktree>/.git/index` for a main worktree, or `<gitdir>/index` for a linked worktree
/// whose `<worktree>/.git` is a file of the form `gitdir: <absolute path>`.
fn index_path(worktree: &Path) -> Option<PathBuf> {
    let dotgit = worktree.join(".git");
    if dotgit.is_dir() {
        return Some(dotgit.join("index"));
    }
    let contents = std::fs::read_to_string(&dotgit).ok()?;
    let gitdir = contents.trim().strip_prefix("gitdir:")?.trim();
    let gitdir = Path::new(gitdir);
    let gitdir = if gitdir.is_absolute() { gitdir.to_path_buf() } else { worktree.join(gitdir) };
    Some(gitdir.join("index"))
}

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Tree hash of everything in the worktree that git does not ignore, computed from the
/// files on disk through a temporary index. The worktree, its `HEAD` and its index are
/// not modified.
pub fn tree_of(worktree: &Path) -> Result<String, GitError> {
    let index = TempIndex::new(worktree)?;
    git(worktree, &["add", "-A", "--", ":/"], Some(&index.0))?;
    git(worktree, &["write-tree"], Some(&index.0))
}

/// The tree a commit points at.
pub fn commit_tree(repo: &Path, commit: &str) -> Result<String, GitError> {
    git(repo, &["rev-parse", "--verify", &format!("{commit}^{{tree}}")], None)
}

/// Commits the worktree's current content under a hidden ref (created, never moved).
/// Returns `(tree, commit)`; the tree is computed here from the files on disk.
///
/// The snapshot commit is deliberately parentless: it only has to be reachable from the
/// hidden ref (`refs/knobler/...`), which keeps it alive against `git gc`, so the extra
/// `HEAD` resolution is not needed. Duplicate refs are refused atomically by `update-ref`'s
/// empty old value, so there is no separate existence probe either. This keeps a snapshot to
/// four `git` invocations: `add -A`, `write-tree`, `commit-tree`, `update-ref`.
pub fn snapshot(worktree: &Path, ref_name: &str, message: &str) -> Result<(String, String), GitError> {
    if !ref_name.starts_with("refs/knobler/") {
        return Err(GitError(format!("snapshot ref outside refs/knobler/: {ref_name}")));
    }
    let tree = tree_of(worktree)?;
    let commit = git(worktree, &["commit-tree", tree.as_str(), "-m", message], None)?;
    // An empty old value makes update-ref refuse to overwrite an existing ref.
    git(worktree, &["update-ref", ref_name, &commit, ""], None)?;
    Ok((tree, commit))
}

/// Makes the worktree's tracked and untracked content equal to `commit`'s tree. Callers
/// preserve the previous state first; files git ignores are left alone.
pub fn restore(worktree: &Path, commit: &str) -> Result<(), GitError> {
    git(worktree, &["read-tree", "--reset", "-u", commit], None)?;
    git(worktree, &["clean", "-fdq", "--", ":/"], None)?;
    Ok(())
}

/// Creates a new worktree on a new branch at `commit`.
pub fn add_worktree(repo: &Path, path: &Path, branch: &str, commit: &str) -> Result<(), GitError> {
    let path = path.to_string_lossy();
    git(repo, &["worktree", "add", "-q", "-b", branch, &path, commit], None).map(|_| ())
}

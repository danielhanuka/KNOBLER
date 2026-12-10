use std::{
    io,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) fn check(root: &Path, base: &str, allowed: &[PathBuf]) -> io::Result<String> {
    if !matches!(base.len(), 40 | 64) || !base.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(io::Error::other("expected full base commit ID"));
    }
    if allowed.iter().any(|path| !relative(path)) {
        return Err(io::Error::other("invalid scope path"));
    }
    if git(root, &["rev-parse", "--show-prefix"])? != b"\n" {
        return Err(io::Error::other("expected checkout root"));
    }
    if git(root, &["cat-file", "-t", base])? != b"commit\n" {
        return Err(io::Error::other("expected base commit"));
    }
    // Verify committed, staged, unstaged and untracked changes separately.
    // Opposing changes can cancel out in a single base-to-worktree diff.
    for args in [
        vec![
            "diff",
            "--name-only",
            "--no-renames",
            "-z",
            base,
            "HEAD",
            "--",
        ],
        vec![
            "diff",
            "--name-only",
            "--no-renames",
            "--cached",
            "-z",
            "HEAD",
            "--",
        ],
        vec!["diff", "--name-only", "--no-renames", "-z", "--"],
        vec!["ls-files", "--others", "--exclude-standard", "-z", "--"],
    ] {
        let bytes = git(root, &args)?;
        for raw_path in bytes
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
        {
            let path = Path::new(
                std::str::from_utf8(raw_path)
                    .map_err(|_| io::Error::other("non-UTF-8 diff path"))?,
            );
            if !relative(path) || !allowed.iter().any(|prefix| path.starts_with(prefix)) {
                return Err(io::Error::other("change outside allowed paths"));
            }
        }
    }
    Ok("all changes in scope".into())
}

fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn git(root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let result = Command::new("git")
        .args(["--no-optional-locks", "--no-replace-objects"])
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    if result.status.success() {
        Ok(result.stdout)
    } else {
        Err(io::Error::other(format!(
            "git scope check failed ({})",
            result.status
        )))
    }
}

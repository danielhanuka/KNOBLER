//! Git status, hunks and staging through the system `git` binary.

use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use crate::{Error, Result, confine};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub path: String,
    /// Index column of porcelain v1 (`M`, `A`, `D`, `R`, `?` ...).
    pub staged: char,
    /// Worktree column.
    pub unstaged: char,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub header: String,
    /// Header line plus body, ready to apply.
    pub text: String,
}

fn run(root: &Path, args: &[&str], stdin: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=off", "-c", "color.ui=never"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Unavailable(format!("git unavailable: {e}")))?;
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(data)?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(Error::Unavailable(format!(
            "git {} failed: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

pub fn status(root: &Path) -> Result<Vec<Status>> {
    let out = run(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        None,
    )?;
    let text = String::from_utf8_lossy(&out);
    let mut parts = text.split('\0').filter(|p| !p.is_empty());
    let mut list = Vec::new();
    while let Some(entry) = parts.next() {
        let mut chars = entry.chars();
        let (Some(x), Some(y)) = (chars.next(), chars.next()) else {
            continue;
        };
        let path = entry.get(3..).unwrap_or("").to_owned();
        if x == 'R' || x == 'C' {
            parts.next(); // original path
        }
        list.push(Status {
            path,
            staged: x,
            unstaged: y,
        });
    }
    Ok(list)
}

/// Splits a unified diff of one file into its header and hunks.
pub fn parse_diff(diff: &str) -> (String, Vec<Hunk>) {
    let mut header = String::new();
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in diff.split_inclusive('\n') {
        if line.starts_with("@@") {
            hunks.push(Hunk {
                header: line.trim_end().to_owned(),
                text: line.to_owned(),
            });
        } else if let Some(last) = hunks.last_mut() {
            last.text.push_str(line);
        } else {
            header.push_str(line);
        }
    }
    (header, hunks)
}

fn file_diff(root: &Path, path: &str, staged: bool) -> Result<String> {
    confine(root, path)?;
    let mut args = vec!["diff", "--no-ext-diff", "--no-color", "-U3"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--", path]);
    Ok(String::from_utf8_lossy(&run(root, &args, None)?).into_owned())
}

pub fn hunks(root: &Path, path: &str, staged: bool) -> Result<Vec<Hunk>> {
    Ok(parse_diff(&file_diff(root, path, staged)?).1)
}

/// Stages exactly hunk `index` (0-based) of the unstaged diff of `path`.
pub fn stage_hunk(root: &Path, path: &str, index: usize) -> Result<()> {
    let diff = file_diff(root, path, false)?;
    let (header, hunks) = parse_diff(&diff);
    let hunk = hunks
        .get(index)
        .ok_or_else(|| Error::NotFound("hunk not found; refresh the diff".into()))?;
    let patch = format!("{header}{}", hunk.text);
    run(
        root,
        &["apply", "--cached", "--recount", "--unidiff-zero", "-"],
        Some(patch.as_bytes()),
    )?;
    Ok(())
}

pub fn stage(root: &Path, path: &str) -> Result<()> {
    confine(root, path)?;
    run(root, &["add", "--", path], None).map(|_| ())
}

pub fn unstage(root: &Path, path: &str) -> Result<()> {
    confine(root, path)?;
    let has_head = run(root, &["rev-parse", "--verify", "-q", "HEAD"], None).is_ok();
    if has_head {
        run(root, &["reset", "-q", "HEAD", "--", path], None).map(|_| ())
    } else {
        run(root, &["rm", "-q", "--cached", "--", path], None).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "{args:?}");
    }

    #[test]
    fn stages_one_hunk_of_two() {
        let dir = std::env::temp_dir().join(format!("kw-git-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        let base: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        fs::write(dir.join("f.txt"), &base).unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", "init"]);
        let edited = base
            .replace("line 2\n", "LINE 2\n")
            .replace("line 28\n", "LINE 28\n");
        fs::write(dir.join("f.txt"), edited).unwrap();
        fs::write(dir.join("new.txt"), "x").unwrap();
        let st = status(&dir).unwrap();
        assert!(st.contains(&Status {
            path: "f.txt".into(),
            staged: ' ',
            unstaged: 'M'
        }));
        assert!(st.contains(&Status {
            path: "new.txt".into(),
            staged: '?',
            unstaged: '?'
        }));
        assert_eq!(hunks(&dir, "f.txt", false).unwrap().len(), 2);
        stage_hunk(&dir, "f.txt", 1).unwrap();
        let staged = hunks(&dir, "f.txt", true).unwrap();
        assert_eq!(staged.len(), 1);
        assert!(staged[0].text.contains("+LINE 28"));
        assert_eq!(hunks(&dir, "f.txt", false).unwrap().len(), 1);
        unstage(&dir, "f.txt").unwrap();
        assert_eq!(hunks(&dir, "f.txt", false).unwrap().len(), 2);
        assert!(stage_hunk(&dir, "f.txt", 9).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

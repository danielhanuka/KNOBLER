//! A specialist worktree whose writes cannot leave the scoped grant or the directory root.
//!
//! The OS sandbox (T27) confines the process. This layer is the grant the manager attaches
//! to one step: a separate directory, and writes only on paths the step was given.

use std::fs;
use std::path::{Path, PathBuf};

use crate::plan::{grant_covers, is_rel_path};
use crate::tree::FileTree;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfineError {
    OutsideGrant { path: String },
    EscapesRoot { path: String },
    Missing { path: String },
    Io(String),
}

impl ConfineError {
    pub fn hebrew(&self) -> String {
        match self {
            ConfineError::OutsideGrant { path } => {
                format!("הכתיבה אל \"{path}\" נחסמה: הנתיב מחוץ להרשאת הצעד.")
            }
            ConfineError::EscapesRoot { path } => {
                format!("הכתיבה אל \"{path}\" נחסמה: הנתיב יוצא משורש סביבת העבודה.")
            }
            ConfineError::Missing { path } => format!("הקובץ \"{path}\" אינו בסביבת העבודה."),
            ConfineError::Io(msg) => format!("פעולת קבצים נכשלה: {msg}"),
        }
    }
}

pub struct Worktree {
    root: PathBuf,
    grant: Vec<String>,
    files: FileTree,
}

impl Worktree {
    pub fn create(root: PathBuf, grant: Vec<String>) -> Result<Self, ConfineError> {
        fs::create_dir_all(&root).map_err(io)?;
        Ok(Self {
            root,
            grant,
            files: FileTree::new(),
        })
    }

    /// Load the integration snapshot. Seeded files may sit outside the write grant; they are readable.
    pub fn seed(&mut self, files: &FileTree) -> Result<(), ConfineError> {
        for (rel, content) in files {
            self.put(rel, content)?;
        }
        Ok(())
    }

    pub fn adopt(root: PathBuf, grant: Vec<String>, files: FileTree) -> Result<Self, ConfineError> {
        if !root.is_dir() {
            return Err(ConfineError::Io(format!(
                "{} is not a worktree",
                root.display()
            )));
        }
        Ok(Self { root, grant, files })
    }

    pub fn write(&mut self, rel: &str, content: &str) -> Result<(), ConfineError> {
        if !is_rel_path(rel) {
            return Err(ConfineError::EscapesRoot {
                path: rel.to_string(),
            });
        }
        if !self.grant.iter().any(|grant| grant_covers(grant, rel)) {
            return Err(ConfineError::OutsideGrant {
                path: rel.to_string(),
            });
        }
        self.put(rel, content)
    }

    pub fn read(&self, rel: &str) -> Result<&str, ConfineError> {
        if !is_rel_path(rel) {
            return Err(ConfineError::EscapesRoot {
                path: rel.to_string(),
            });
        }
        self.files
            .get(rel)
            .map(String::as_str)
            .ok_or_else(|| ConfineError::Missing {
                path: rel.to_string(),
            })
    }

    pub fn files(&self) -> &FileTree {
        &self.files
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn grant(&self) -> &[String] {
        &self.grant
    }

    fn put(&mut self, rel: &str, content: &str) -> Result<(), ConfineError> {
        let path = resolve(&self.root, rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        fs::write(&path, content.as_bytes()).map_err(io)?;
        self.files.insert(rel.to_string(), content.to_string());
        Ok(())
    }
}

pub fn materialize(dir: &Path, files: &FileTree) -> Result<(), ConfineError> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(io)?;
    }
    fs::create_dir_all(dir).map_err(io)?;
    for (rel, content) in files {
        let path = resolve(dir, rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        fs::write(&path, content.as_bytes()).map_err(io)?;
    }
    Ok(())
}

/// Join `rel` onto `root`. Reject absolute paths, `..`, and any symlink on the way.
fn resolve(root: &Path, rel: &str) -> Result<PathBuf, ConfineError> {
    if !is_rel_path(rel) {
        return Err(ConfineError::EscapesRoot {
            path: rel.to_string(),
        });
    }
    let mut cur = root.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for (index, part) in parts.iter().enumerate() {
        cur.push(part);
        if cur.exists() {
            let meta = fs::symlink_metadata(&cur).map_err(io)?;
            if meta.file_type().is_symlink() {
                return Err(ConfineError::EscapesRoot {
                    path: rel.to_string(),
                });
            }
            let last = index + 1 == parts.len();
            if !last && !meta.is_dir() {
                return Err(ConfineError::EscapesRoot {
                    path: rel.to_string(),
                });
            }
        }
    }
    Ok(cur)
}

fn io(error: std::io::Error) -> ConfineError {
    ConfineError::Io(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("knobler-t15-confine-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_stay_inside_the_grant_and_the_root() {
        let root = scratch("grant");
        let mut wt = Worktree::create(root.join("wt-a"), vec!["work/note".into()]).unwrap();
        wt.seed(&{
            let mut t = FileTree::new();
            t.insert("work/api".into(), "v1".into());
            t
        })
        .unwrap();
        assert_eq!(wt.read("work/api").unwrap(), "v1");
        assert!(matches!(
            wt.write("work/api", "v2"),
            Err(ConfineError::OutsideGrant { .. })
        ));
        assert!(matches!(
            wt.write("../outside", "x"),
            Err(ConfineError::EscapesRoot { .. })
        ));
        assert!(matches!(
            wt.write("/etc/passwd", "x"),
            Err(ConfineError::EscapesRoot { .. })
        ));
        wt.write("work/note", "ok").unwrap();
        assert_eq!(wt.read("work/note").unwrap(), "ok");

        let link = wt.root().join("work").join("link");
        fs::create_dir_all(wt.root().join("work")).unwrap();
        std::os::unix::fs::symlink("/tmp", &link).unwrap();
        let mut linked = Worktree::adopt(
            wt.root().to_path_buf(),
            vec!["work/link/secret".into()],
            wt.files().clone(),
        )
        .unwrap();
        assert!(matches!(
            linked.write("work/link/secret", "no"),
            Err(ConfineError::EscapesRoot { .. })
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn two_worktrees_do_not_share_writes() {
        let root = scratch("pair");
        let mut a = Worktree::create(root.join("wt-a"), vec!["work/a".into()]).unwrap();
        let b = Worktree::create(root.join("wt-b"), vec!["work/b".into()]).unwrap();
        a.write("work/a", "only-a").unwrap();
        assert!(b.read("work/a").is_err());
        assert_ne!(a.root(), b.root());
        let _ = fs::remove_dir_all(&root);
    }
}

//! Disposable-project exercises. A sandbox is a fresh directory under a caller-supplied
//! root; every path is relative and validated, so a real project can never be touched.
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug)]
pub enum ExerciseError {
    LearningOff,
    /// Path escapes the sandbox (absolute, `..`, or through a symlink).
    Escape(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for ExerciseError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl std::fmt::Display for ExerciseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LearningOff => write!(
                f,
                "מצב הלמידה כבוי ולכן התרגול לא הופעל. נתוני ההתקדמות נשמרו. הפעילו את מצב הלמידה כדי להריץ תרגול."
            ),
            Self::Escape(p) => write!(
                f,
                "הנתיב \u{2068}{p}\u{2069} חורג מפרויקט התרגול ולכן הפעולה נחסמה. הפרויקטים האמיתיים נשמרו ללא שינוי. השתמשו בנתיב יחסי בתוך סביבת התרגול."
            ),
            Self::Io(e) => write!(
                f,
                "אירעה שגיאת קלט/פלט (\u{2068}{e}\u{2069}) במהלך התרגול. הפרויקטים האמיתיים לא הושפעו. בדקו הרשאות ונסו שוב."
            ),
        }
    }
}

impl std::error::Error for ExerciseError {}

#[derive(Debug)]
pub struct Sandbox {
    dir: PathBuf,
    destroyed: bool,
}

const MARKER: &str = ".knobler-academy-sandbox";

fn is_inside_git_repo(path: &Path) -> bool {
    path.ancestors()
        .any(|a| fs::symlink_metadata(a.join(".git")).is_ok())
}

fn is_our_sandbox(dir: &Path) -> bool {
    fs::symlink_metadata(dir)
        .map(|m| m.is_dir())
        .unwrap_or(false)
        && fs::symlink_metadata(dir.join(MARKER))
            .map(|m| m.is_file())
            .unwrap_or(false)
}

/// Resolve the deepest existing ancestor of `root` without creating any directories,
/// refusing `..` traversal through nonexistent components or broken symlinks.
fn prepare_root_path(root: &Path) -> Result<(PathBuf, PathBuf), ExerciseError> {
    if root.as_os_str().is_empty() {
        return Err(ExerciseError::Escape(String::new()));
    }
    let mut cur = if root.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir()?
    };
    let mut existing_prefix = cur.clone();
    let mut still_exists = true;

    for comp in root.components() {
        match comp {
            Component::Prefix(p) => {
                cur.push(p.as_os_str());
                if still_exists {
                    existing_prefix = cur.clone();
                }
            }
            Component::RootDir => {
                cur.push(comp.as_os_str());
                if still_exists {
                    existing_prefix = cur.clone();
                }
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if !still_exists {
                    return Err(ExerciseError::Escape(root.display().to_string()));
                }
                cur.push(comp.as_os_str());
                match fs::symlink_metadata(&cur) {
                    Ok(_) => {
                        cur = cur.canonicalize()?;
                        existing_prefix = cur.clone();
                    }
                    Err(_) => return Err(ExerciseError::Escape(root.display().to_string())),
                }
            }
            Component::Normal(seg) => {
                cur.push(seg);
                if still_exists {
                    match fs::symlink_metadata(&cur) {
                        Ok(meta) => {
                            if meta.file_type().is_symlink() {
                                cur = cur.canonicalize().map_err(|_| {
                                    ExerciseError::Escape(root.display().to_string())
                                })?;
                            } else {
                                cur = cur.canonicalize()?;
                            }
                            existing_prefix = cur.clone();
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            still_exists = false;
                        }
                        Err(e) => return Err(ExerciseError::Io(e)),
                    }
                }
            }
        }
    }

    let canon_prefix = existing_prefix.canonicalize()?;
    Ok((canon_prefix, cur))
}

impl Sandbox {
    /// Creates `<root>/academy-<name>`; refuses a root that is inside a git work tree,
    /// since that would be (part of) a real project. Never creates directories inside a repo.
    pub fn create(root: &Path, name: &str) -> Result<Self, ExerciseError> {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(ExerciseError::Escape(name.to_string()));
        }
        let (canon_prefix, target_root) = prepare_root_path(root)?;
        if is_inside_git_repo(&canon_prefix) {
            return Err(ExerciseError::Escape(root.display().to_string()));
        }
        fs::create_dir_all(&target_root)?;
        let root = target_root.canonicalize()?;
        if is_inside_git_repo(&root) {
            return Err(ExerciseError::Escape(root.display().to_string()));
        }
        let dir = root.join(format!("academy-{name}"));
        if fs::symlink_metadata(&dir).is_ok() {
            // Only a previous sandbox of ours (real directory carrying the marker) is replaced;
            // anything else is the owner's data and is never touched.
            if !is_our_sandbox(&dir) {
                return Err(ExerciseError::Escape(dir.display().to_string()));
            }
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir(&dir)?;
        fs::write(dir.join(MARKER), "disposable")?;
        Ok(Self {
            dir,
            destroyed: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    fn resolve(&self, rel: &str) -> Result<PathBuf, ExerciseError> {
        let p = Path::new(rel);
        let mut comps = p.components();
        let first = match comps.next() {
            Some(Component::Normal(seg)) => seg,
            _ => return Err(ExerciseError::Escape(rel.to_string())),
        };
        if first == MARKER {
            return Err(ExerciseError::Escape(rel.to_string()));
        }
        if comps.any(|c| !matches!(c, Component::Normal(_))) {
            return Err(ExerciseError::Escape(rel.to_string()));
        }
        let full = self.dir.join(p);
        // Reject symlinked components that already exist.
        let mut cur = self.dir.clone();
        for c in p.components() {
            cur.push(c);
            if fs::symlink_metadata(&cur).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(ExerciseError::Escape(rel.to_string()));
            }
        }
        Ok(full)
    }

    pub fn write(&self, rel: &str, content: &str) -> Result<(), ExerciseError> {
        let full = self.resolve(rel)?;
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(full, content)?;
        Ok(())
    }

    pub fn read(&self, rel: &str) -> Result<String, ExerciseError> {
        Ok(fs::read_to_string(self.resolve(rel)?)?)
    }

    pub fn destroy(mut self) -> Result<(), ExerciseError> {
        self.destroyed = true;
        if is_our_sandbox(&self.dir) {
            fs::remove_dir_all(&self.dir)?;
        }
        Ok(())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if !self.destroyed && is_our_sandbox(&self.dir) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

/// An exercise: the owner's answer is files in the sandbox; success is a file containing text.
#[derive(Debug, Clone)]
pub struct Exercise {
    pub id: String,
    pub concept: String,
    pub prompt_he: String,
    pub expect_file: String,
    pub expect_contains: String,
}

impl Exercise {
    pub fn check(&self, sb: &Sandbox) -> Result<bool, ExerciseError> {
        match sb.read(&self.expect_file) {
            Ok(s) => Ok(s.contains(&self.expect_contains)),
            Err(ExerciseError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// Starter exercises, one per core concept area.
pub fn builtin() -> Vec<Exercise> {
    vec![
        Exercise {
            id: "git-readme".into(),
            concept: "git".into(),
            prompt_he: "צרו קובץ \u{2068}README.md\u{2069} שמכיל את המילה \u{2068}commit\u{2069}"
                .into(),
            expect_file: "README.md".into(),
            expect_contains: "commit".into(),
        },
        Exercise {
            id: "shell-exit-code".into(),
            concept: "shell".into(),
            prompt_he: "כתבו בקובץ \u{2068}notes.txt\u{2069} מה מציין קוד היציאה \u{2068}0\u{2069}"
                .into(),
            expect_file: "notes.txt".into(),
            expect_contains: "0".into(),
        },
        Exercise {
            id: "testing-assert".into(),
            concept: "testing".into(),
            prompt_he:
                "צרו קובץ \u{2068}test_plan.txt\u{2069} הכולל בדיקה עם \u{2068}assert\u{2069}"
                    .into(),
            expect_file: "test_plan.txt".into(),
            expect_contains: "assert".into(),
        },
        Exercise {
            id: "build-cargo".into(),
            concept: "build".into(),
            prompt_he:
                "כתבו בקובץ \u{2068}build.txt\u{2069} את פקודת הבנייה \u{2068}cargo build\u{2069}"
                    .into(),
            expect_file: "build.txt".into(),
            expect_contains: "cargo build".into(),
        },
        Exercise {
            id: "review-verdict".into(),
            concept: "review".into(),
            prompt_he:
                "כתבו קובץ \u{2068}REVIEW.txt\u{2069} המכיל שורת פסק \u{2068}VERDICT:\u{2069}"
                    .into(),
            expect_file: "REVIEW.txt".into(),
            expect_contains: "VERDICT:".into(),
        },
        Exercise {
            id: "security-policy".into(),
            concept: "security".into(),
            prompt_he: "צרו קובץ \u{2068}policy.txt\u{2069} הכולל את המילה \u{2068}sandbox\u{2069}"
                .into(),
            expect_file: "policy.txt".into(),
            expect_contains: "sandbox".into(),
        },
        Exercise {
            id: "knobler-gate".into(),
            concept: "knobler".into(),
            prompt_he:
                "כתבו בקובץ \u{2068}gate.txt\u{2069} מי קובע שהמשימה הושלמה (\u{2068}gate\u{2069})"
                    .into(),
            expect_file: "gate.txt".into(),
            expect_contains: "gate".into(),
        },
    ]
}

//! Daemon workspace services: PTYs with scrollback, file tree and watch, project
//! search, Git status/staging and a language-server broker. All state lives in the
//! daemon; clients send commands and render results. Every path a caller names is
//! relative to the project root and is confined to it (`..`, absolute paths and
//! symlink escapes are refused).

pub mod files;
pub mod git;
pub mod lsp;
pub mod pty;
pub mod search;

use std::{
    fmt, fs, io,
    path::{Component, Path, PathBuf},
};

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-workspace";

#[derive(Debug)]
pub enum Error {
    /// The request is malformed or names something outside the project.
    Invalid(String),
    /// Nothing with that identifier exists.
    NotFound(String),
    /// A host tool or process failed.
    Unavailable(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid(m) | Error::NotFound(m) | Error::Unavailable(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Error::NotFound(error.to_string()),
            _ => Error::Unavailable(error.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Refusal: the caller named an absolute path or one with a NUL byte.
pub const ERR_NOT_RELATIVE: &str = "הנתיב אינו יחסי לתיקיית הפרויקט. \
     שום קובץ לא נקרא ולא נכתב. \
     בוחרים קובץ מתוך הסייר.";
/// Refusal: `..` in the caller's path would leave the project root.
pub const ERR_ESCAPES: &str = "הנתיב יוצא מתיקיית הפרויקט. \
     שום קובץ לא נקרא ולא נכתב מחוץ לפרויקט. \
     בוחרים קובץ שנמצא בתוך תיקיית הפרויקט.";
/// Refusal: a symbolic link on the path points outside the root, existing or not.
pub const ERR_SYMLINK_ESCAPES: &str = "קישור סמלי (symlink) בנתיב מוביל אל מחוץ לתיקיית הפרויקט. \
     שום קובץ לא נקרא ולא נכתב מחוץ לפרויקט. \
     בוחרים קובץ שנמצא בתוך תיקיית הפרויקט.";
/// Refusal: symbolic links on the path form a loop or a chain that is too long.
pub const ERR_SYMLINK_LOOP: &str = "שרשרת הקישורים הסמליים (symlinks) בנתיב מעגלית או ארוכה מדי. \
     שום קובץ לא נקרא ולא נכתב. \
     מתקנים את הקישור או בוחרים קובץ אחר.";

/// Most symbolic links followed while resolving one path (the kernel's own
/// `MAXSYMLINKS` on macOS and Linux).
const MAX_SYMLINK_HOPS: usize = 40;

/// Resolves `rel` under `root`, refusing anything that could leave the root.
///
/// The path is walked one component at a time from the canonical root, the way
/// the kernel would walk it. Each component is examined with `symlink_metadata`;
/// a symbolic link is expanded with `read_link` and its target is walked in turn,
/// so a link is judged by where it points whether that target exists or not
/// (a dangling link, a chain of links, a linked parent directory). The walk
/// never steps above the canonical root, and an absolute link target must lie
/// under the root. Missing components are kept as written: the result is the
/// physical path a later create or write would reach, with no symbolic link
/// left in it at the time of the check (a link swapped in afterwards is outside
/// what a path check can prevent).
pub fn confine(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel_path = Path::new(rel);
    if rel.contains('\0') || rel_path.is_absolute() {
        return Err(Error::Invalid(ERR_NOT_RELATIVE.into()));
    }
    let mut pending: Vec<PathBuf> = Vec::new();
    for part in rel_path.components() {
        match part {
            Component::Normal(name) => pending.push(PathBuf::from(name)),
            Component::CurDir => {}
            _ => return Err(Error::Invalid(ERR_ESCAPES.into())),
        }
    }
    pending.reverse();

    let canonical_root = root.canonicalize()?;
    // Invariant: `resolved` is under `canonical_root` and none of its components
    // was a symbolic link when examined (missing ones did not exist yet).
    let mut resolved = canonical_root.clone();
    let mut hops = 0usize;
    while let Some(part) = pending.pop() {
        match part.components().next() {
            Some(Component::Normal(_)) => {}
            Some(Component::CurDir) | None => continue,
            Some(Component::ParentDir) => {
                // Only a link target can carry `..`; it may not climb above the root.
                if resolved == canonical_root || !resolved.pop() {
                    return Err(Error::Invalid(ERR_SYMLINK_ESCAPES.into()));
                }
                continue;
            }
            Some(Component::RootDir | Component::Prefix(_)) => {
                return Err(Error::Invalid(ERR_SYMLINK_ESCAPES.into()));
            }
        }
        let next = resolved.join(&part);
        // Every component is examined, even after a missing one: a link target
        // such as `gone/../x` comes back to existing ground where `x` may be a link.
        // Missing, not a directory, permission denied: not a link; a later
        // operation fails on its own and nothing here can leave the root.
        let is_link = fs::symlink_metadata(&next).is_ok_and(|meta| meta.file_type().is_symlink());
        if !is_link {
            resolved = next;
            continue;
        }
        hops += 1;
        if hops > MAX_SYMLINK_HOPS {
            return Err(Error::Invalid(ERR_SYMLINK_LOOP.into()));
        }
        let target = fs::read_link(&next)?;
        let relative_target = if target.is_absolute() {
            // An absolute target restarts the walk from the root it names.
            let inside = target
                .strip_prefix(&canonical_root)
                .or_else(|_| target.strip_prefix(root))
                .map_err(|_| Error::Invalid(ERR_SYMLINK_ESCAPES.into()))?
                .to_path_buf();
            resolved = canonical_root.clone();
            inside
        } else {
            target
        };
        let mut parts: Vec<PathBuf> = Vec::new();
        for component in relative_target.components() {
            match component {
                Component::Normal(name) => parts.push(PathBuf::from(name)),
                Component::ParentDir => parts.push(PathBuf::from("..")),
                Component::CurDir => {}
                Component::RootDir | Component::Prefix(_) => {
                    return Err(Error::Invalid(ERR_SYMLINK_ESCAPES.into()));
                }
            }
        }
        pending.extend(parts.into_iter().rev());
    }
    if !resolved.starts_with(&canonical_root) {
        return Err(Error::Invalid(ERR_ESCAPES.into()));
    }
    Ok(resolved)
}

/// Relative display path of `path` under `root`, with `/` separators.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    path.strip_prefix(&root)
        .ok()
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
}

/// Directories that are never walked by search or watch.
pub fn skipped_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "target" | "node_modules" | ".build" | ".DS_Store"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skeleton_links() {
        assert_eq!(NAME, "knobler-workspace");
    }

    #[test]
    fn confine_refuses_escapes() {
        let dir = std::env::temp_dir().join(format!("kw-confine-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("kw-outside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
        assert!(confine(&dir, "a/b.txt").is_ok());
        assert!(confine(&dir, "../x").is_err());
        assert!(confine(&dir, "/etc/passwd").is_err());
        assert!(confine(&dir, "link/x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    // T104 (T93 finding NEW-1): symlinks whose target leaves the root, existing or not.

    use std::{fs, os::unix::fs::symlink};

    /// A fresh `base/` holding `base/root/` (the project); `base/<x>` is `../<x>` from the root.
    struct Sandbox {
        base: PathBuf,
        root: PathBuf,
    }

    impl Sandbox {
        fn new(name: &str) -> Self {
            let base = std::env::temp_dir().join(format!("kw-t104-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            let root = base.join("root");
            fs::create_dir_all(&root).unwrap();
            Sandbox { base, root }
        }

        fn link(&self, rel: &str, target: impl AsRef<Path>) {
            let at = self.root.join(rel);
            if let Some(parent) = at.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            symlink(target, at).unwrap();
        }

        /// Nothing at all (not even a dangling link) exists at `base/<rel>`.
        fn absent_outside(&self, rel: &str) -> bool {
            fs::symlink_metadata(self.base.join(rel)).is_err()
        }

        /// Names directly inside `base/<rel>`, sorted.
        fn listing(&self, rel: &str) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(self.base.join(rel))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    /// What a caller does with a confined path: create the parents, then write.
    fn write_through(root: &Path, rel: &str) -> Result<PathBuf> {
        let path = confine(root, rel)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, b"payload")?;
        Ok(path)
    }

    fn assert_hebrew_refusal(result: Result<PathBuf>, what: &str) {
        match result {
            Err(Error::Invalid(message)) => {
                assert!(
                    message
                        .chars()
                        .any(|c| ('\u{05D0}'..='\u{05EA}').contains(&c)),
                    "{what}: refusal is not Hebrew: {message}"
                );
                assert!(
                    message.contains("שום קובץ לא נקרא ולא נכתב"),
                    "{what}: refusal does not say what was preserved: {message}"
                );
            }
            other => panic!("{what}: expected a Hebrew refusal, got {other:?}"),
        }
    }

    #[test]
    fn dangling_symlink_to_outside_is_refused() {
        let sb = Sandbox::new("dangling");
        sb.link("link", "../outside");
        sb.link("deep/link", "../../outside-deep");
        let absolute = sb.base.join("outside-abs");
        sb.link("abs", &absolute);
        for rel in [
            "link",
            "link/x.txt",
            "link/a/b.txt",
            "deep/link",
            "abs",
            "abs/x.txt",
        ] {
            assert_hebrew_refusal(write_through(&sb.root, rel), rel);
        }
        assert!(
            sb.absent_outside("outside"),
            "a file was created at ../outside"
        );
        assert!(sb.absent_outside("outside-deep"));
        assert!(sb.absent_outside("outside-abs"));
        assert_eq!(
            sb.listing(""),
            vec!["root"],
            "nothing may appear beside the root"
        );
    }

    #[test]
    fn symlink_chain_leaving_the_root_is_refused() {
        let sb = Sandbox::new("chain");
        // a -> b -> c -> ../outside-chain (dangling at the end of the chain)
        sb.link("a", "b");
        sb.link("b", "c");
        sb.link("c", "../outside-chain");
        // d -> e -> ../outdir (an existing directory outside)
        fs::create_dir_all(sb.base.join("outdir")).unwrap();
        sb.link("d", "e");
        sb.link("e", "../outdir");
        // A target that climbs out through another (in-root) link.
        fs::create_dir_all(sb.root.join("sub")).unwrap();
        sb.link("up", "sub/../..");
        sb.link("hop", "sub");
        sb.link("sub/out", "../../outside-hop");
        // A target that passes a missing directory and comes back to an escaping link.
        sb.link("out", "../outside-trick");
        sb.link("trick", "gone/../out");
        for rel in [
            "a",
            "a/new.txt",
            "b",
            "c",
            "d/new.txt",
            "e/new.txt",
            "up/x",
            "hop/out",
            "hop/out/x",
            "trick",
            "trick/x",
        ] {
            assert_hebrew_refusal(write_through(&sb.root, rel), rel);
        }
        // A loop is refused too, rather than followed forever.
        sb.link("l1", "l2");
        sb.link("l2", "l1");
        assert_hebrew_refusal(write_through(&sb.root, "l1"), "loop");
        assert!(sb.absent_outside("outside-chain"));
        assert!(sb.absent_outside("outside-hop"));
        assert!(sb.absent_outside("outside-trick"));
        assert!(sb.absent_outside("x"));
        assert!(
            sb.listing("outdir").is_empty(),
            "a file landed in ../outdir"
        );
        assert_eq!(sb.listing(""), vec!["outdir", "root"]);
    }

    #[test]
    fn symlinked_parent_directory_is_refused() {
        let sb = Sandbox::new("parent");
        fs::create_dir_all(sb.base.join("outdir")).unwrap();
        sb.link("parent", "../outdir");
        sb.link("ghost", "../nowhere/deep");
        sb.link("real/inner", "../../outdir");
        for rel in [
            "parent/new.txt",
            "parent/deep/new.txt",
            "ghost/new.txt",
            "ghost/a/b/new.txt",
            "real/inner/new.txt",
        ] {
            assert_hebrew_refusal(write_through(&sb.root, rel), rel);
        }
        assert!(
            sb.listing("outdir").is_empty(),
            "a file landed in ../outdir"
        );
        assert!(sb.absent_outside("nowhere"), "../nowhere was created");
        assert_eq!(sb.listing(""), vec!["outdir", "root"]);
    }

    #[test]
    fn links_that_stay_inside_still_resolve() {
        let sb = Sandbox::new("inside");
        fs::create_dir_all(sb.root.join("sub")).unwrap();
        let real_root = sb.root.canonicalize().unwrap();
        sb.link("alias", "sub");
        sb.link("later", "sub/later.txt");
        sb.link("abs", real_root.join("sub"));
        sb.link("sub/back", "../made");
        sb.link("self", ".");
        let cases = [
            ("plain/new.txt", "plain/new.txt"),
            ("alias/new.txt", "sub/new.txt"),
            ("later", "sub/later.txt"),
            ("abs/abs.txt", "sub/abs.txt"),
            ("sub/back/x.txt", "made/x.txt"),
            ("self/self/top.txt", "top.txt"),
        ];
        for (rel, lands) in cases {
            let path = write_through(&sb.root, rel).unwrap_or_else(|e| panic!("{rel}: {e}"));
            assert_eq!(path, real_root.join(lands), "{rel}");
            assert_eq!(fs::read(real_root.join(lands)).unwrap(), b"payload");
        }
        assert_eq!(confine(&sb.root, "").unwrap(), real_root);
        assert_eq!(confine(&sb.root, "./alias").unwrap(), real_root.join("sub"));
        assert_eq!(sb.listing(""), vec!["root"]);
    }

    #[test]
    fn lexical_escapes_are_refused_in_hebrew() {
        let sb = Sandbox::new("lexical");
        for rel in ["../x", "a/../../x", "/etc/passwd", "a\0b"] {
            assert_hebrew_refusal(confine(&sb.root, rel), rel);
        }
    }
}

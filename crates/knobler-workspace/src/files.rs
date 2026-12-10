//! File tree listing and a polling watcher.

use std::{collections::BTreeMap, fs, path::Path, time::UNIX_EPOCH};

use crate::{Error, Result, confine, skipped_dir};

pub const TREE_LIMIT: usize = 5000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

/// Lists one directory; directories first, then names in byte order.
pub fn tree(root: &Path, rel: &str) -> Result<Vec<Entry>> {
    let dir = confine(root, rel)?;
    if !dir.is_dir() {
        return Err(Error::Invalid("not a directory".into()));
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let meta = item.metadata()?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name == ".git" {
            continue;
        }
        entries.push(Entry {
            name,
            dir: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
        });
        if entries.len() >= TREE_LIMIT {
            break;
        }
    }
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.cmp(&b.name)));
    Ok(entries)
}

type Stamp = (u128, u64, bool);

/// Snapshot-diff watcher: each `poll` returns what changed since the last one.
#[derive(Default)]
pub struct Watcher {
    last: Option<BTreeMap<String, Stamp>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub created: Vec<String>,
    pub modified: Vec<String>,
    pub removed: Vec<String>,
    /// True on the first poll, which only records the baseline.
    pub baseline: bool,
}

fn scan(root: &Path, dir: &Path, out: &mut BTreeMap<String, Stamp>, budget: &mut usize) {
    let Ok(read) = fs::read_dir(dir) else { return };
    for item in read.flatten() {
        if *budget == 0 {
            return;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let Ok(meta) = fs::symlink_metadata(item.path()) else {
            continue;
        };
        let rel = item
            .path()
            .strip_prefix(root)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| name.clone());
        if meta.is_dir() {
            if skipped_dir(&name) {
                continue;
            }
            *budget -= 1;
            out.insert(rel, (0, 0, true));
            scan(root, &item.path(), out, budget);
        } else {
            *budget -= 1;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            out.insert(rel, (mtime, meta.len(), false));
        }
    }
}

impl Watcher {
    pub fn poll(&mut self, root: &Path) -> Changes {
        let mut now = BTreeMap::new();
        let mut budget = 200_000;
        scan(root, root, &mut now, &mut budget);
        let mut changes = Changes::default();
        match &self.last {
            None => changes.baseline = true,
            Some(old) => {
                for (path, stamp) in &now {
                    match old.get(path) {
                        None => changes.created.push(path.clone()),
                        Some(before) if before != stamp && !stamp.2 => {
                            changes.modified.push(path.clone())
                        }
                        _ => {}
                    }
                }
                changes.removed = old
                    .keys()
                    .filter(|p| !now.contains_key(*p))
                    .cloned()
                    .collect();
            }
        }
        self.last = Some(now);
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_and_watch_report_changes() {
        let dir = std::env::temp_dir().join(format!("kw-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("a.txt"), "1").unwrap();
        let list = tree(&dir, "").unwrap();
        assert_eq!(list[0].name, "src");
        assert_eq!(list[1].name, "a.txt");
        let mut watcher = Watcher::default();
        assert!(watcher.poll(&dir).baseline);
        fs::write(dir.join("b.txt"), "2").unwrap();
        fs::write(dir.join("a.txt"), "changed!").unwrap();
        let changes = watcher.poll(&dir);
        assert_eq!(changes.created, vec!["b.txt"]);
        assert_eq!(changes.modified, vec!["a.txt"]);
        fs::remove_file(dir.join("b.txt")).unwrap();
        assert_eq!(watcher.poll(&dir).removed, vec!["b.txt"]);
        let _ = fs::remove_dir_all(&dir);
    }
}

//! File snapshots and the diff the merge queue rebases onto the integration branch.
//!
//! This is the branch the queue updates. Git refs stay with the engine; the supervisor
//! sandbox denies `.git` writes from a task session.

use std::collections::BTreeMap;

/// Repository-relative path to UTF-8 contents. Absence means the file is not in the tree.
pub type FileTree = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffOp {
    Write(String),
    Delete,
}

/// Changes that turn `base` into `current`, in path order.
pub fn changes(base: &FileTree, current: &FileTree) -> BTreeMap<String, DiffOp> {
    let mut diff = BTreeMap::new();
    for (path, content) in current {
        if base.get(path) != Some(content) {
            diff.insert(path.clone(), DiffOp::Write(content.clone()));
        }
    }
    for path in base.keys() {
        if !current.contains_key(path) {
            diff.insert(path.clone(), DiffOp::Delete);
        }
    }
    diff
}

pub fn apply(base: &FileTree, diff: &BTreeMap<String, DiffOp>) -> FileTree {
    let mut out = base.clone();
    for (path, op) in diff {
        match op {
            DiffOp::Write(content) => {
                out.insert(path.clone(), content.clone());
            }
            DiffOp::Delete => {
                out.remove(path);
            }
        }
    }
    out
}

/// Paths both sides changed since `started_from`. Identical results are not a conflict.
pub fn conflicts(
    started_from: &FileTree,
    integration: &FileTree,
    diff: &BTreeMap<String, DiffOp>,
) -> Vec<String> {
    let mut found = vec![];
    for (path, op) in diff {
        let then = started_from.get(path);
        let now = integration.get(path);
        if then == now {
            continue;
        }
        let produced = match op {
            DiffOp::Write(content) => Some(content.as_str()),
            DiffOp::Delete => None,
        };
        if produced != now.map(String::as_str) {
            found.push(path.clone());
        }
    }
    found
}

/// Unified diff. No changes is an explicit empty document, so a handoff still carries a diff.
pub fn unified_diff(base: &FileTree, current: &FileTree) -> String {
    let ops = changes(base, current);
    if ops.is_empty() {
        return "diff --knobler/empty\n".to_string();
    }
    let mut out = String::new();
    for (path, op) in &ops {
        out.push_str(&format!("diff --git a/{path} b/{path}\n"));
        match op {
            DiffOp::Write(now) => {
                let old = base.get(path).map(String::as_str).unwrap_or("");
                if base.contains_key(path) {
                    out.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
                    push_hunk(&mut out, old, now);
                } else {
                    out.push_str(&format!(
                        "new file mode 100644\n--- /dev/null\n+++ b/{path}\n"
                    ));
                    push_hunk(&mut out, "", now);
                }
            }
            DiffOp::Delete => {
                let old = base.get(path).map(String::as_str).unwrap_or("");
                out.push_str(&format!(
                    "deleted file mode 100644\n--- a/{path}\n+++ /dev/null\n"
                ));
                push_hunk(&mut out, old, "");
            }
        }
    }
    out
}

fn push_hunk(out: &mut String, old: &str, new: &str) {
    let old_lines = split_lines(old);
    let new_lines = split_lines(new);
    let old_n = old_lines.len();
    let new_n = new_lines.len();
    let old_start = if old_n == 0 { 0 } else { 1 };
    let new_start = if new_n == 0 { 0 } else { 1 };
    out.push_str(&format!(
        "@@ -{old_start},{old_n} +{new_start},{new_n} @@\n"
    ));
    for line in old_lines {
        out.push('-');
        out.push_str(line);
        out.push('\n');
    }
    for line in new_lines {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return vec![];
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_shows_a_changed_line() {
        let mut base = FileTree::new();
        base.insert("work/api".into(), "v1\n".into());
        let mut next = base.clone();
        next.insert("work/api".into(), "v2\n".into());
        next.insert("work/caller_a".into(), "v2\n".into());
        let text = unified_diff(&base, &next);
        assert!(text.contains("diff --git a/work/api b/work/api"));
        assert!(text.contains("-v1"));
        assert!(text.contains("+v2"));
        assert!(text.contains("+++ b/work/caller_a"));
        let back = apply(&base, &changes(&base, &next));
        assert_eq!(back, next);
    }

    #[test]
    fn same_resulting_bytes_are_not_a_conflict() {
        let mut start = FileTree::new();
        start.insert("work/api".into(), "v1".into());
        let mut integration = start.clone();
        integration.insert("work/api".into(), "v2".into());
        let mut diff = BTreeMap::new();
        diff.insert("work/api".into(), DiffOp::Write("v2".into()));
        assert!(conflicts(&start, &integration, &diff).is_empty());
        diff.insert("work/api".into(), DiffOp::Write("v3".into()));
        assert_eq!(conflicts(&start, &integration, &diff), vec!["work/api"]);
    }
}

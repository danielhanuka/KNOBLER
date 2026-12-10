//! Repository discovery under configured roots and duplicate clone detection (PRJ-01).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use knobler_proto::json::{Object, Value};
use knobler_store::{Change, EntityType, Store};

use crate::codec::{encode_path, encode_string_map, encode_string_set, encode_string_vec, to_json_bytes};
use crate::git::{self, BranchInfo, WorktreeInfo};
use crate::{Result, derive_id};

const DEFAULT_IGNORE_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".build",
    ".swiftpm",
    "DerivedData",
    ".venv",
    "__pycache__",
];

/// Configuration for scanning configured workspace roots.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveryConfig {
    pub roots: Vec<PathBuf>,
    pub max_depth: usize,
    pub ignore_dirs: BTreeSet<String>,
}

impl DiscoveryConfig {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            max_depth: 6,
            ignore_dirs: DEFAULT_IGNORE_DIRS.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

/// One discovered primary Git repository with tracked branches and worktrees.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveredRepo {
    pub repo_id: String,
    pub name: String,
    pub path: PathBuf,
    pub common_dir: PathBuf,
    pub remotes: BTreeMap<String, String>,
    pub normalized_remotes: BTreeSet<String>,
    pub root_commits: BTreeSet<String>,
    pub head_branch: Option<String>,
    pub head_commit: Option<String>,
    pub branches: Vec<BranchInfo>,
    pub worktrees: Vec<WorktreeInfo>,
    pub dirty: bool,
}

/// Independent clones that share a normalized remote URL or root commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DuplicateGroup {
    pub group_id: String,
    pub repos: Vec<PathBuf>,
    pub matched_remotes: Vec<String>,
    pub matched_root_commits: Vec<String>,
}

impl DuplicateGroup {
    /// Hebrew-first summary of the duplicate clone group for owner display.
    pub fn summary_he(&self) -> String {
        let paths: Vec<String> = self
            .repos
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        let reason = match (
            !self.matched_remotes.is_empty(),
            !self.matched_root_commits.is_empty(),
        ) {
            (true, true) => "כתובת שרת (remote) וקומיט שורש זהים",
            (true, false) => "כתובת שרת (remote) זהה",
            (false, true) => "קומיט שורש זהה",
            (false, false) => "זהות מאגר משותפת",
        };
        format!(
            "זוהו {} שכפולים כפולים ({}): {}",
            self.repos.len(),
            reason,
            paths.join(", ")
        )
    }
}

/// Path skipped during discovery (e.g. missing root or permission denied).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkippedPath {
    pub path: PathBuf,
    pub reason: String,
}

/// Complete output of repository discovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiscoveryReport {
    pub roots: Vec<PathBuf>,
    pub repos: Vec<DiscoveredRepo>,
    pub duplicates: Vec<DuplicateGroup>,
    pub skipped: Vec<SkippedPath>,
}

/// Discover repositories under configured roots and detect duplicate clones.
pub fn discover_repositories(config: &DiscoveryConfig) -> Result<DiscoveryReport> {
    let mut canonical_roots = Vec::new();
    let mut skipped = Vec::new();
    let mut seen_common_dirs: BTreeMap<PathBuf, DiscoveredRepo> = BTreeMap::new();

    for root in &config.roots {
        if !root.exists() {
            skipped.push(SkippedPath {
                path: root.clone(),
                reason: "configured root does not exist".into(),
            });
            continue;
        }
        let canonical = match fs::canonicalize(root) {
            Ok(path) => path,
            Err(error) => {
                skipped.push(SkippedPath {
                    path: root.clone(),
                    reason: error.to_string(),
                });
                continue;
            }
        };
        canonical_roots.push(canonical.clone());
        walk_dir(
            &canonical,
            0,
            config,
            &mut seen_common_dirs,
            &mut skipped,
        );
    }

    let mut repos: Vec<DiscoveredRepo> = seen_common_dirs.into_values().collect();
    repos.sort_by(|a, b| a.path.cmp(&b.path));
    let duplicates = detect_duplicates(&repos);

    Ok(DiscoveryReport {
        roots: canonical_roots,
        repos,
        duplicates,
        skipped,
    })
}

fn walk_dir(
    dir: &Path,
    depth: usize,
    config: &DiscoveryConfig,
    seen_common_dirs: &mut BTreeMap<PathBuf, DiscoveredRepo>,
    skipped: &mut Vec<SkippedPath>,
) {
    let git_marker = dir.join(".git");
    if git_marker.exists() {
        match git::inspect_repo(dir) {
            Ok(snapshot) => {
                // Linked worktrees share `common_dir` with their primary repo and are NOT duplicate clones.
                // Prefer recording the primary checkout path if encountered, otherwise resolve from worktrees list.
                let primary_path = if snapshot.is_linked_worktree {
                    snapshot
                        .worktrees
                        .first()
                        .map(|wt| wt.path.clone())
                        .unwrap_or_else(|| snapshot.path.clone())
                } else {
                    snapshot.path.clone()
                };

                let should_insert = match seen_common_dirs.get(&snapshot.common_dir) {
                    None => true,
                    Some(existing) => !snapshot.is_linked_worktree && existing.path != primary_path,
                };
                if should_insert {
                    let inspected = if snapshot.is_linked_worktree && primary_path != snapshot.path
                    {
                        git::inspect_repo(&primary_path).unwrap_or(snapshot)
                    } else {
                        snapshot
                    };
                    let name = inspected
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("repo")
                        .to_owned();
                    let repo_id = derive_id("repo", &inspected.path.to_string_lossy());
                    seen_common_dirs.insert(
                        inspected.common_dir.clone(),
                        DiscoveredRepo {
                            repo_id,
                            name,
                            path: inspected.path,
                            common_dir: inspected.common_dir,
                            remotes: inspected.remotes,
                            normalized_remotes: inspected.normalized_remotes,
                            root_commits: inspected.root_commits,
                            head_branch: inspected.head_branch,
                            head_commit: inspected.head_commit,
                            branches: inspected.branches,
                            worktrees: inspected.worktrees,
                            dirty: inspected.dirty,
                        },
                    );
                }
            }
            Err(error) => {
                skipped.push(SkippedPath {
                    path: dir.to_path_buf(),
                    reason: error.to_string(),
                });
            }
        }
        return;
    }

    if depth >= config.max_depth {
        return;
    }

    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            skipped.push(SkippedPath {
                path: dir.to_path_buf(),
                reason: error.to_string(),
            });
            return;
        }
    };

    let mut subdirs = Vec::new();
    for entry_res in entries {
        let entry = match entry_res {
            Ok(entry) => entry,
            Err(error) => {
                skipped.push(SkippedPath {
                    path: dir.to_path_buf(),
                    reason: error.to_string(),
                });
                continue;
            }
        };
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        // Never follow symlinks during discovery to avoid loops or escaping roots.
        if file_type.is_symlink() || !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if config.ignore_dirs.contains(name_str.as_ref()) {
            continue;
        }
        subdirs.push(entry.path());
    }

    subdirs.sort();
    for subdir in subdirs {
        walk_dir(&subdir, depth + 1, config, seen_common_dirs, skipped);
    }
}

/// Group independent clones sharing at least one normalized remote URL or root commit.
pub fn detect_duplicates(repos: &[DiscoveredRepo]) -> Vec<DuplicateGroup> {
    let n = repos.len();
    if n < 2 {
        return Vec::new();
    }

    let mut parent: Vec<usize> = (0..n).collect();

    fn find(parent: &mut [usize], mut idx: usize) -> usize {
        while parent[idx] != idx {
            parent[idx] = parent[parent[idx]];
            idx = parent[idx];
        }
        idx
    }

    fn union(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            if ra < rb {
                parent[rb] = ra;
            } else {
                parent[ra] = rb;
            }
        }
    }

    let mut by_remote: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut by_root: BTreeMap<&str, Vec<usize>> = BTreeMap::new();

    for (idx, repo) in repos.iter().enumerate() {
        for remote in &repo.normalized_remotes {
            by_remote.entry(remote.as_str()).or_default().push(idx);
        }
        for root_commit in &repo.root_commits {
            by_root.entry(root_commit.as_str()).or_default().push(idx);
        }
    }

    for indices in by_remote.values() {
        if indices.len() >= 2 {
            let first = indices[0];
            for &other in &indices[1..] {
                union(&mut parent, first, other);
            }
        }
    }
    for indices in by_root.values() {
        if indices.len() >= 2 {
            let first = indices[0];
            for &other in &indices[1..] {
                union(&mut parent, first, other);
            }
        }
    }

    let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for idx in 0..n {
        let root = find(&mut parent, idx);
        components.entry(root).or_default().push(idx);
    }

    let mut groups = Vec::new();
    for members in components.into_values() {
        if members.len() < 2 {
            continue;
        }
        let mut remote_counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut root_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for &idx in &members {
            for remote in &repos[idx].normalized_remotes {
                *remote_counts.entry(remote.as_str()).or_insert(0) += 1;
            }
            for root_commit in &repos[idx].root_commits {
                *root_counts.entry(root_commit.as_str()).or_insert(0) += 1;
            }
        }
        let matched_remotes: Vec<String> = remote_counts
            .into_iter()
            .filter(|(_, count)| *count >= 2)
            .map(|(remote, _)| remote.to_owned())
            .collect();
        let matched_root_commits: Vec<String> = root_counts
            .into_iter()
            .filter(|(_, count)| *count >= 2)
            .map(|(commit, _)| commit.to_owned())
            .collect();
        let mut paths: Vec<PathBuf> = members.iter().map(|&idx| repos[idx].path.clone()).collect();
        paths.sort();

        let seed = paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("|");
        groups.push(DuplicateGroup {
            group_id: derive_id("dup", &seed),
            repos: paths,
            matched_remotes,
            matched_root_commits,
        });
    }

    groups.sort_by(|a, b| a.repos.cmp(&b.repos));
    groups
}

/// Persist a discovery snapshot into the daemon journal.
pub(crate) fn record_discovery_snapshot(
    store: &mut Store,
    report: &DiscoveryReport,
    op_id: &str,
    at: &str,
) -> Result<()> {
    let current_rev = store
        .state("_discovery", EntityType::Project, "inventory")?
        .map_or(0, |event| event.rev);

    let mut root_obj = Object::new();
    let mut roots_val = Vec::with_capacity(report.roots.len());
    for root in &report.roots {
        roots_val.push(encode_path(root)?);
    }
    root_obj.insert("roots".into(), Value::Array(roots_val));

    let mut repos_val = Vec::with_capacity(report.repos.len());
    for repo in &report.repos {
        let mut repo_obj = Object::new();
        repo_obj.insert("repo_id".into(), Value::String(repo.repo_id.clone()));
        repo_obj.insert("name".into(), Value::String(repo.name.clone()));
        repo_obj.insert("path".into(), encode_path(&repo.path)?);
        repo_obj.insert("common_dir".into(), encode_path(&repo.common_dir)?);
        repo_obj.insert("remotes".into(), encode_string_map(&repo.remotes));
        repo_obj.insert(
            "normalized_remotes".into(),
            encode_string_set(&repo.normalized_remotes),
        );
        repo_obj.insert("root_commits".into(), encode_string_set(&repo.root_commits));
        repo_obj.insert(
            "head_branch".into(),
            match &repo.head_branch {
                Some(b) => Value::String(b.clone()),
                None => Value::Null,
            },
        );
        repo_obj.insert("dirty".into(), Value::Bool(repo.dirty));
        repo_obj.insert(
            "branch_count".into(),
            Value::Number(repo.branches.len().to_string()),
        );
        repo_obj.insert(
            "worktree_count".into(),
            Value::Number(repo.worktrees.len().to_string()),
        );
        repos_val.push(Value::Object(repo_obj));
    }
    root_obj.insert("repos".into(), Value::Array(repos_val));

    let mut dups_val = Vec::with_capacity(report.duplicates.len());
    for dup in &report.duplicates {
        let mut dup_obj = Object::new();
        dup_obj.insert("group_id".into(), Value::String(dup.group_id.clone()));
        let mut paths = Vec::with_capacity(dup.repos.len());
        for p in &dup.repos {
            paths.push(encode_path(p)?);
        }
        dup_obj.insert("repos".into(), Value::Array(paths));
        dup_obj.insert(
            "matched_remotes".into(),
            encode_string_vec(&dup.matched_remotes),
        );
        dup_obj.insert(
            "matched_root_commits".into(),
            encode_string_vec(&dup.matched_root_commits),
        );
        dups_val.push(Value::Object(dup_obj));
    }
    root_obj.insert("duplicates".into(), Value::Array(dups_val));

    let payload = to_json_bytes(root_obj);
    store.append(Change {
        project_id: "_discovery",
        entity_type: EntityType::Project,
        entity_id: "inventory",
        expected_rev: current_rev,
        kind: "project.discovery.completed",
        at,
        causation_op_id: op_id,
        complete_step: false,
        payload: &payload,
        search_text: None,
    })?;
    Ok(())
}

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::git::{self, GitAuthor};
use crate::{
    AdrDraft, AdrStatus, CliLaunchSpec, CoordinatedTaskPlan, CoordinatedTaskState,
    DiscoveryConfig, Error, HarnessInitSpec, ProcessCliLauncher, ProjectBootstrapSpec,
    ProjectIntelligence, RepoChangePlan, RepoSetupSpec, WorkflowDraft, WorkflowState,
    WorkflowStep,
};

const AT_1: &str = "2026-12-06T10:00:00Z";
const AT_2: &str = "2026-12-06T10:05:00Z";
const AT_3: &str = "2026-12-06T10:10:00Z";

fn author() -> GitAuthor {
    GitAuthor {
        name: "KNOBLER Test".into(),
        email: "test@knobler.local".into(),
    }
}

fn init_commit_repo(dir: &std::path::Path, file_name: &str, content: &str) -> PathBuf {
    let repo = git::init_repo(dir, "main").expect("init repo");
    fs::write(repo.join(file_name), content).expect("write seed file");
    git::commit_all(&repo, "initial commit", &author()).expect("initial commit");
    repo
}

#[test]
fn skeleton_links() {
    assert_eq!(crate::NAME, "knobler-projects");
}

#[test]
fn remote_url_normalization_unifies_ssh_https_and_strips_credentials() {
    let https = git::normalize_remote_url("https://user:supersecret@GitHub.com:443/Org/Repo.git");
    let scp = git::normalize_remote_url("git@github.com:Org/Repo.git");
    let ssh = git::normalize_remote_url("ssh://git@github.com:22/Org/Repo/");
    let plain = git::normalize_remote_url("https://github.com/Org/Repo");

    assert_eq!(https, "github.com/Org/Repo");
    assert_eq!(scp, https);
    assert_eq!(ssh, https);
    assert_eq!(plain, https);
    assert!(!https.contains("supersecret"));
}

#[test]
fn discover_detects_duplicate_clone_by_remote_and_root_commit_and_ignores_linked_worktrees() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let store_dir = tmp.path().join("store");
    let remotes_dir = tmp.path().join("remotes");
    let scan_root = tmp.path().join("workspaces");
    fs::create_dir_all(&remotes_dir).expect("create remotes dir");
    fs::create_dir_all(&scan_root).expect("create scan root");

    // Seed a source repo and create a bare origin outside the scan root.
    let seed = init_commit_repo(&remotes_dir.join("seed"), "hello.txt", "שלום\n");
    let bare_origin = remotes_dir.join("origin.git");
    git::run_git(
        &remotes_dir,
        &[
            "clone",
            "--bare",
            seed.to_str().expect("utf8"),
            bare_origin.to_str().expect("utf8"),
        ],
    )
    .expect("create bare origin");

    // Two independent clones of the same origin inside the configured scan root.
    let clone_a = scan_root.join("alpha-clone");
    let clone_b = scan_root.join("nested").join("beta-clone");
    fs::create_dir_all(clone_b.parent().expect("parent")).expect("create nested dir");
    git::run_git(
        &scan_root,
        &[
            "clone",
            bare_origin.to_str().expect("utf8"),
            clone_a.to_str().expect("utf8"),
        ],
    )
    .expect("clone a");
    git::run_git(
        &scan_root,
        &[
            "clone",
            bare_origin.to_str().expect("utf8"),
            clone_b.to_str().expect("utf8"),
        ],
    )
    .expect("clone b");

    // Add a linked worktree of clone_a inside the same scan root: must be tracked, NOT flagged as duplicate.
    let linked_wt = scan_root.join("alpha-wt");
    let linked_wt_canon =
        git::add_worktree(&clone_a, &linked_wt, "feature/worktree", "main").expect("add worktree");

    // Add an unrelated repository under the scan root.
    let unrelated = init_commit_repo(&scan_root.join("unrelated"), "notes.md", "independent\n");

    let mut pi = ProjectIntelligence::open(&store_dir).expect("open store");
    let config = DiscoveryConfig::new(vec![scan_root.clone()]);
    let report = pi.discover(&config, "op-discover-1", AT_1).expect("discover");

    assert_eq!(report.repos.len(), 3, "linked worktree must not be counted as a fourth repo");
    assert_eq!(report.duplicates.len(), 1);

    let clone_a_canon = fs::canonicalize(&clone_a).expect("canon a");
    let clone_b_canon = fs::canonicalize(&clone_b).expect("canon b");
    let dup = &report.duplicates[0];
    assert_eq!(dup.repos, vec![clone_a_canon.clone(), clone_b_canon.clone()]);
    assert!(!dup.matched_remotes.is_empty());
    assert!(!dup.matched_root_commits.is_empty());
    assert!(dup.summary_he().contains("שכפולים כפולים"));

    let repo_a = report
        .repos
        .iter()
        .find(|r| r.path == clone_a_canon)
        .expect("repo a discovered");
    assert!(
        repo_a.branches.iter().any(|b| b.name == "feature/worktree"),
        "branches must be tracked"
    );
    assert_eq!(repo_a.worktrees.len(), 2, "linked worktree must be tracked on owning repo");
    assert!(
        repo_a.worktrees.iter().any(|wt| wt.path == linked_wt_canon),
        "linked worktree path must appear in owning repo worktrees"
    );
    assert!(
        report.repos.iter().any(|r| r.path == unrelated),
        "unrelated repo must be discovered"
    );
    assert!(pi.store().audit_verify().expect("audit verify") >= 1);
}

#[test]
fn discover_detects_duplicate_clone_by_root_commit_without_remotes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let scan_root = tmp.path().join("roots");
    fs::create_dir_all(&scan_root).expect("create roots");

    let repo_a = init_commit_repo(&scan_root.join("repo-a"), "README.md", "root commit test\n");
    let repo_b = scan_root.join("repo-b");
    git::run_git(
        &scan_root,
        &[
            "clone",
            repo_a.to_str().expect("utf8"),
            repo_b.to_str().expect("utf8"),
        ],
    )
    .expect("clone b");
    git::run_git(&repo_b, &["remote", "remove", "origin"]).expect("remove origin");

    let report =
        crate::discovery::discover_repositories(&DiscoveryConfig::new(vec![scan_root])).expect("discover");
    assert_eq!(report.repos.len(), 2);
    assert_eq!(report.duplicates.len(), 1);
    assert!(report.duplicates[0].matched_remotes.is_empty());
    assert_eq!(report.duplicates[0].matched_root_commits.len(), 1);
}

#[test]
fn discover_detects_duplicate_unborn_repos_by_remote_only() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let scan_root = tmp.path().join("roots");
    fs::create_dir_all(&scan_root).expect("create roots");

    let repo_a = git::init_repo(&scan_root.join("unborn-a"), "main").expect("init a");
    let repo_b = git::init_repo(&scan_root.join("unborn-b"), "main").expect("init b");
    git::run_git(
        &repo_a,
        &["remote", "add", "origin", "https://github.com/knobler/sample.git"],
    )
    .expect("remote a");
    git::run_git(
        &repo_b,
        &["remote", "add", "origin", "git@github.com:knobler/sample"],
    )
    .expect("remote b");

    let report =
        crate::discovery::discover_repositories(&DiscoveryConfig::new(vec![scan_root])).expect("discover");
    assert_eq!(report.repos.len(), 2);
    assert_eq!(report.duplicates.len(), 1);
    assert_eq!(
        report.duplicates[0].matched_remotes,
        vec!["github.com/knobler/sample".to_owned()]
    );
    assert!(report.duplicates[0].matched_root_commits.is_empty());
}

#[test]
fn adr_log_persists_markdown_hebrew_search_and_supersedes_without_deleting_history() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let store_dir = tmp.path().join("store");
    let workspace = tmp.path().join("proj-adr");

    let mut pi = ProjectIntelligence::open(&store_dir)
        .expect("open")
        .with_author(author());
    pi.bootstrap_project(
        &ProjectBootstrapSpec {
            project_id: "proj-adr".into(),
            name: "פרויקט החלטות".into(),
            workspace_root: workspace.clone(),
            repos: vec![RepoSetupSpec::CreateNew {
                alias: "core".into(),
                relative_dir: PathBuf::from("core"),
                default_branch: "main".into(),
                initial_commit_message: "init".into(),
                readme_content: None,
            }],
            harness: HarnessInitSpec::default(),
            author: author(),
        },
        "op-boot-adr",
        AT_1,
    )
    .expect("bootstrap");

    let adr1 = pi
        .record_adr(
            "proj-adr",
            &AdrDraft {
                title: "בחירת מנוע חיפוש מקומי".into(),
                status: AdrStatus::Accepted,
                context: "נדרש חיפוש עברי מהיר ללא תלות בענן.".into(),
                decision: "להשתמש ב-SQLite FTS5 עם נרמול עברי.".into(),
                consequences: "עבודה לא מקוונת מלאה.".into(),
                related_repos: vec!["core".into()],
            },
            "op-adr-1",
            AT_1,
        )
        .expect("record adr 1");
    assert_eq!(adr1.number, 1);
    assert!(adr1.file_path.exists());
    let md1 = fs::read_to_string(&adr1.file_path).expect("read adr1 md");
    assert!(md1.contains("ADR-0001: בחירת מנוע חיפוש מקומי"));
    assert!(md1.contains("SQLite FTS5"));

    let search_hits = pi
        .store()
        .search("proj-adr", "חיפוש עברי", 10)
        .expect("hebrew search");
    assert!(!search_hits.is_empty());

    let (superseded, adr2) = pi
        .supersede_adr(
            "proj-adr",
            1,
            &AdrDraft {
                title: "הרחבת מנוע החיפוש לריבוי מאגרים".into(),
                status: AdrStatus::Accepted,
                context: "הפרויקט התרחב לשני מאגרים.".into(),
                decision: "לשמור אינדקס מאוחד לכל מאגרי הפרויקט.".into(),
                consequences: "שמירה על רצף החלטות מלא.".into(),
                related_repos: vec!["core".into()],
            },
            "op-adr-2",
            AT_2,
        )
        .expect("supersede adr");
    assert_eq!(superseded.status, AdrStatus::Superseded { by: 2 });
    assert_eq!(adr2.number, 2);
    assert!(adr2.file_path.exists());
    assert!(fs::read_to_string(&superseded.file_path)
        .expect("read superseded md")
        .contains("Superseded by ADR-0002"));

    // Simulate restart and verify ADR log survives intact.
    drop(pi);
    let reopened = ProjectIntelligence::open(&store_dir).expect("reopen");
    let listed = reopened.list_adrs("proj-adr").expect("list adrs");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].status, AdrStatus::Superseded { by: 2 });
    assert_eq!(listed[1].status, AdrStatus::Accepted);
}

#[test]
fn unfinished_workflow_offered_for_resume_after_restart_and_done_workflow_excluded() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let store_dir = tmp.path().join("store");
    let preserved_wt = tmp.path().join("preserved-worktree");
    fs::create_dir_all(&preserved_wt).expect("create worktree dir");

    {
        let mut pi = ProjectIntelligence::open(&store_dir).expect("open");
        let mut active_wt = BTreeMap::new();
        active_wt.insert("app".into(), preserved_wt.clone());

        let wf = pi
            .create_workflow(
                WorkflowDraft {
                    workflow_id: "wf-greet".into(),
                    project_id: "proj-he".into(),
                    title: "עדכון ברכת הפתיחה והוספת בדיקות".into(),
                    state: WorkflowState::Running,
                    steps: vec![
                        WorkflowStep {
                            step_id: "step-1".into(),
                            title: "עדכון מחרוזת עברית".into(),
                            repo_aliases: vec!["app".into()],
                            completed: false,
                            worktree_paths: active_wt.clone(),
                        },
                        WorkflowStep {
                            step_id: "step-2".into(),
                            title: "הרצת שערי אימות".into(),
                            repo_aliases: vec!["app".into()],
                            completed: false,
                            worktree_paths: active_wt.clone(),
                        },
                    ],
                    active_worktrees: active_wt,
                    resume_hint_he: "השינוי הראשוני נשמר ומוכן להמשך.".into(),
                },
                "op-wf-create-1",
                AT_1,
            )
            .expect("create active workflow");

        let wf = pi
            .complete_workflow_step(
                "proj-he",
                "wf-greet",
                wf.rev,
                "step-1",
                "op-wf-step-1",
                AT_1,
            )
            .expect("complete step 1");
        pi.update_workflow_state(
            "proj-he",
            "wf-greet",
            wf.rev,
            WorkflowState::Paused,
            None,
            "op-wf-pause",
            AT_2,
        )
        .expect("pause workflow");

        // Also create a completed workflow that must NOT be offered for resume.
        let done_wf = pi
            .create_workflow(
                WorkflowDraft {
                    workflow_id: "wf-finished".into(),
                    project_id: "proj-he".into(),
                    title: "משימה שהסתיימה".into(),
                    state: WorkflowState::Running,
                    steps: vec![],
                    active_worktrees: BTreeMap::new(),
                    resume_hint_he: String::new(),
                },
                "op-wf-done-create",
                AT_1,
            )
            .expect("create done workflow");
        pi.update_workflow_state(
            "proj-he",
            "wf-finished",
            done_wf.rev,
            WorkflowState::Done,
            None,
            "op-wf-done-finish",
            AT_2,
        )
        .expect("mark done");
    }

    // Reopen from scratch (daemon restart).
    let mut restarted = ProjectIntelligence::open(&store_dir).expect("reopen after restart");
    let offers = restarted.unfinished_workflows(None).expect("unfinished offers");
    assert_eq!(offers.len(), 1, "only unfinished workflow must be offered");
    let offer = &offers[0];
    assert_eq!(offer.workflow.workflow_id, "wf-greet");
    assert_eq!(offer.workflow.state, WorkflowState::Paused);
    assert_eq!(offer.completed_steps, 1);
    assert_eq!(offer.total_steps, 2);
    assert_eq!(offer.remaining_steps, 1);
    assert_eq!(offer.worktrees_present.get("app"), Some(&true));
    assert!(offer.prompt_he.contains("עדכון ברכת הפתיחה והוספת בדיקות"));
    assert!(offer.prompt_he.contains("1/2"));

    let resumed = restarted
        .resume_workflow("proj-he", "wf-greet", "op-wf-resume", AT_3)
        .expect("resume workflow");
    assert_eq!(resumed.state, WorkflowState::Running);
    assert!(resumed.steps[0].completed, "completed step must stay completed");
    assert!(!resumed.steps[1].completed, "remaining step must stay pending");
    assert!(restarted.store().audit_verify().expect("audit verify") >= 5);
}

#[test]
fn multirepo_change_planned_reviewed_and_merged_as_one_task() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let store_dir = tmp.path().join("store");
    let workspace = tmp.path().join("suite-workspace");

    let mut pi = ProjectIntelligence::open(&store_dir)
        .expect("open")
        .with_author(author());

    let boot = pi
        .bootstrap_project(
            &ProjectBootstrapSpec {
                project_id: "suite".into(),
                name: "מערכת דו-מאגרית".into(),
                workspace_root: workspace.clone(),
                repos: vec![
                    RepoSetupSpec::CreateNew {
                        alias: "backend".into(),
                        relative_dir: PathBuf::from("backend"),
                        default_branch: "main".into(),
                        initial_commit_message: "init backend".into(),
                        readme_content: Some("# Backend\n".into()),
                    },
                    RepoSetupSpec::CreateNew {
                        alias: "frontend".into(),
                        relative_dir: PathBuf::from("frontend"),
                        default_branch: "main".into(),
                        initial_commit_message: "init frontend".into(),
                        readme_content: Some("# Frontend\n".into()),
                    },
                ],
                harness: HarnessInitSpec::default(),
                author: author(),
            },
            "op-multi-boot",
            AT_1,
        )
        .expect("bootstrap multi-repo project");
    assert_eq!(boot.project.repos.len(), 2);

    // 1. Plan one task spanning both repos.
    let planned = pi
        .plan_multirepo_task(
            CoordinatedTaskPlan {
                task_id: "feat-greeting".into(),
                project_id: "suite".into(),
                title: "עדכון חוזה ברכה בשרת ובממשק".into(),
                repo_changes: vec![
                    RepoChangePlan {
                        repo_alias: "backend".into(),
                        base_branch: "main".into(),
                        branch_name: "knobler/feat-greeting/backend".into(),
                        summary: "הוספת נקודת קצה לברכה".into(),
                        acceptance_command: Some("true".into()),
                    },
                    RepoChangePlan {
                        repo_alias: "frontend".into(),
                        base_branch: "main".into(),
                        branch_name: "knobler/feat-greeting/frontend".into(),
                        summary: "הצגת הברכה בממשק".into(),
                        acceptance_command: Some("true".into()),
                    },
                ],
            },
            "op-multi-plan",
            AT_1,
        )
        .expect("plan multirepo task");
    assert_eq!(planned.state, CoordinatedTaskState::Planned);

    // 2. Prepare coordinated worktrees for both repos.
    let ws = pi
        .prepare_multirepo_worktrees("suite", "feat-greeting", "op-multi-wt", AT_1)
        .expect("prepare coordinated worktrees");
    assert_eq!(ws.worktrees.len(), 2);
    let backend_wt = ws.worktrees.get("backend").expect("backend wt").worktree_path.clone();
    let frontend_wt = ws.worktrees.get("frontend").expect("frontend wt").worktree_path.clone();
    assert!(backend_wt.is_dir());
    assert!(frontend_wt.is_dir());

    // Simulate restart before review: the unfinished multi-repo task must be offered with both worktrees.
    drop(pi);
    let mut pi = ProjectIntelligence::open(&store_dir)
        .expect("reopen")
        .with_author(author());
    let offers = pi.unfinished_workflows(Some("suite")).expect("offers");
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].worktrees_present.get("backend"), Some(&true));
    assert_eq!(offers[0].worktrees_present.get("frontend"), Some(&true));

    // Merging before review must be rejected.
    assert!(matches!(
        pi.merge_multirepo_task("suite", "feat-greeting", false, "op-premature-merge", AT_2),
        Err(Error::Invalid(_))
    ));

    // 3. Apply and commit coordinated changes in both worktrees.
    fs::write(backend_wt.join("api.txt"), "greeting=שלום\n").expect("write backend change");
    git::commit_all(&backend_wt, "backend: add greeting endpoint", &author())
        .expect("commit backend");
    fs::write(frontend_wt.join("ui.txt"), "render(greeting)\n").expect("write frontend change");
    git::commit_all(&frontend_wt, "frontend: render greeting", &author())
        .expect("commit frontend");

    // 4. Review both repos together as one task.
    let review = pi
        .review_multirepo_task(
            "suite",
            "feat-greeting",
            true,
            "verified contract parity across backend and frontend",
            "op-multi-review",
            AT_2,
        )
        .expect("review multirepo task");
    assert!(review.approved);
    assert_eq!(review.repo_diffs.len(), 2);
    assert_eq!(review.repo_diffs["backend"].changed_files, vec!["api.txt"]);
    assert_eq!(review.repo_diffs["frontend"].changed_files, vec!["ui.txt"]);

    // 5. Merge both repos together as one task and clean up worktrees.
    let merged = pi
        .merge_multirepo_task("suite", "feat-greeting", true, "op-multi-merge", AT_3)
        .expect("merge multirepo task");
    assert_eq!(merged.merged_commits.len(), 2);

    let backend_root = &boot.project.repos["backend"].path;
    let frontend_root = &boot.project.repos["frontend"].path;
    assert_eq!(
        fs::read_to_string(backend_root.join("api.txt")).expect("read merged backend"),
        "greeting=שלום\n"
    );
    assert_eq!(
        fs::read_to_string(frontend_root.join("ui.txt")).expect("read merged frontend"),
        "render(greeting)\n"
    );
    assert!(!backend_wt.exists(), "backend worktree cleaned up");
    assert!(!frontend_wt.exists(), "frontend worktree cleaned up");

    // Linked workflow is now done and no longer offered for resume.
    assert!(pi.unfinished_workflows(Some("suite")).expect("offers after merge").is_empty());
    let final_task = pi
        .load_multirepo_task("suite", "feat-greeting")
        .expect("load task")
        .expect("task exists");
    assert_eq!(final_task.state, CoordinatedTaskState::Merged);
}

#[test]
fn multirepo_merge_conflict_rolls_back_all_repos_atomically() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let store_dir = tmp.path().join("store");
    let workspace = tmp.path().join("conflict-workspace");

    let mut pi = ProjectIntelligence::open(&store_dir)
        .expect("open")
        .with_author(author());
    let boot = pi
        .bootstrap_project(
            &ProjectBootstrapSpec {
                project_id: "atomic".into(),
                name: "מיזוג אטומי".into(),
                workspace_root: workspace,
                repos: vec![
                    RepoSetupSpec::CreateNew {
                        alias: "alpha".into(),
                        relative_dir: PathBuf::from("alpha"),
                        default_branch: "main".into(),
                        initial_commit_message: "init alpha".into(),
                        readme_content: Some("line1\n".into()),
                    },
                    RepoSetupSpec::CreateNew {
                        alias: "beta".into(),
                        relative_dir: PathBuf::from("beta"),
                        default_branch: "main".into(),
                        initial_commit_message: "init beta".into(),
                        readme_content: Some("shared\n".into()),
                    },
                ],
                harness: HarnessInitSpec::default(),
                author: author(),
            },
            "op-atom-boot",
            AT_1,
        )
        .expect("bootstrap");

    pi.plan_multirepo_task(
        CoordinatedTaskPlan {
            task_id: "t-conflict".into(),
            project_id: "atomic".into(),
            title: "בדיקת שחזור בהתנגשות".into(),
            repo_changes: vec![
                RepoChangePlan {
                    repo_alias: "alpha".into(),
                    base_branch: "main".into(),
                    branch_name: "knobler/t-conflict/alpha".into(),
                    summary: "alpha clean change".into(),
                    acceptance_command: None,
                },
                RepoChangePlan {
                    repo_alias: "beta".into(),
                    base_branch: "main".into(),
                    branch_name: "knobler/t-conflict/beta".into(),
                    summary: "beta conflicting change".into(),
                    acceptance_command: None,
                },
            ],
        },
        "op-atom-plan",
        AT_1,
    )
    .expect("plan");

    let ws = pi
        .prepare_multirepo_worktrees("atomic", "t-conflict", "op-atom-wt", AT_1)
        .expect("prepare");

    let alpha_root = &boot.project.repos["alpha"].path;
    let beta_root = &boot.project.repos["beta"].path;
    let alpha_pre_head = git::rev_parse(alpha_root, "main").expect("alpha head");

    // Clean change in alpha worktree.
    fs::write(ws.worktrees["alpha"].worktree_path.join("new.txt"), "ok\n").expect("write alpha");
    git::commit_all(&ws.worktrees["alpha"].worktree_path, "alpha change", &author())
        .expect("commit alpha");

    // Conflicting edit on README.md in beta worktree vs beta main.
    fs::write(
        ws.worktrees["beta"].worktree_path.join("README.md"),
        "branch version\n",
    )
    .expect("write beta wt");
    git::commit_all(&ws.worktrees["beta"].worktree_path, "beta branch", &author())
        .expect("commit beta wt");
    fs::write(beta_root.join("README.md"), "main conflicting version\n").expect("write beta main");
    git::commit_all(beta_root, "beta main advance", &author()).expect("commit beta main");

    pi.review_multirepo_task("atomic", "t-conflict", true, "approved", "op-atom-rev", AT_2)
        .expect("review");

    let err = pi
        .merge_multirepo_task("atomic", "t-conflict", false, "op-atom-merge", AT_3)
        .expect_err("merge must fail on beta conflict");
    match err {
        Error::MergeConflict {
            repo_alias,
            rolled_back,
            ..
        } => {
            assert_eq!(repo_alias, "beta");
            assert_eq!(rolled_back, vec!["alpha".to_owned()]);
        }
        other => panic!("expected MergeConflict, got {other:?}"),
    }

    // Verify alpha was rolled back to its exact pre-merge commit (no partial landing).
    assert_eq!(
        git::rev_parse(alpha_root, "main").expect("alpha head after rollback"),
        alpha_pre_head
    );
    assert!(!alpha_root.join("new.txt").exists());
}

#[test]
fn zero_manual_setup_owner_scenario_creates_everything_and_launches_cli() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let store_dir = tmp.path().join("store");
    let fresh_root = tmp.path().join("brand-new-project");
    assert!(!fresh_root.exists());

    let mut pi = ProjectIntelligence::open(&store_dir)
        .expect("open")
        .with_author(author());

    // Owner runs zero terminal commands: KNOBLER creates folders, git repo, harness files and worktree.
    let spec = ProjectBootstrapSpec {
        project_id: "owner-demo".into(),
        name: "פרויקט בעלים".into(),
        workspace_root: fresh_root.clone(),
        repos: vec![RepoSetupSpec::CreateNew {
            alias: "app".into(),
            relative_dir: PathBuf::from("app"),
            default_branch: "main".into(),
            initial_commit_message: "bootstrap app".into(),
            readme_content: None,
        }],
        harness: HarnessInitSpec::default(),
        author: author(),
    };
    let boot = pi
        .bootstrap_project(&spec, "op-zero-1", AT_1)
        .expect("zero-setup bootstrap");

    assert!(boot.harness_dir.join("AGENTS.md").is_file());
    assert!(boot.harness_dir.join("policies").join("default.yaml").is_file());
    assert!(boot.harness_dir.join("decisions").is_dir());
    assert!(boot.harness_dir.join("skills").is_dir());
    assert!(boot.harness_dir.join("project.json").is_file());
    assert_eq!(boot.initialized_repos.len(), 1);

    // Verify idempotency preserves owner edits to AGENTS.md.
    let custom_agents = "# Owner custom instructions\n";
    fs::write(boot.harness_dir.join("AGENTS.md"), custom_agents).expect("customize AGENTS.md");
    pi.bootstrap_project(&spec, "op-zero-2", AT_2)
        .expect("re-bootstrap idempotently");
    assert_eq!(
        fs::read_to_string(boot.harness_dir.join("AGENTS.md")).expect("read AGENTS.md"),
        custom_agents
    );

    // Prepare worktree automatically and launch a real CLI binary directly inside it.
    pi.plan_multirepo_task(
        CoordinatedTaskPlan {
            task_id: "owner-task".into(),
            project_id: "owner-demo".into(),
            title: "הפעלת כלי ישירות מתוך KNOBLER".into(),
            repo_changes: vec![RepoChangePlan {
                repo_alias: "app".into(),
                base_branch: "main".into(),
                branch_name: "knobler/owner-task/app".into(),
                summary: "עבודה ראשונית".into(),
                acceptance_command: None,
            }],
        },
        "op-zero-plan",
        AT_2,
    )
    .expect("plan");
    let ws = pi
        .prepare_multirepo_worktrees("owner-demo", "owner-task", "op-zero-wt", AT_2)
        .expect("prepare worktree");

    let wt_path = ws.worktrees["app"].worktree_path.clone();
    let outcome = pi
        .launch_cli(
            &ProcessCliLauncher,
            &CliLaunchSpec::new(
                "git",
                vec![
                    "rev-parse".into(),
                    "--abbrev-ref".into(),
                    "HEAD".into(),
                ],
                wt_path,
            ),
        )
        .expect("launch cli");
    assert!(outcome.success, "CLI launch must succeed: {}", outcome.stderr);
    assert_eq!(outcome.stdout.trim(), "knobler/owner-task/app");
}

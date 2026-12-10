//! CORE-12: checkpoint, rewind and fork against real git repositories and the real journal.

use knobler_engine::journal::Journal;
use knobler_engine::rewind::lineage::LineageError;
use knobler_engine::rewind::{Change, RewindError, Rewinder};
use knobler_engine::{Command, Effect, Gate, Input, Limits, Plan, Step};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as Proc;
use std::time::Instant;

const LIMITS: Limits = Limits { parallel: 2, projects: 4, steps_per_project: 16, lease_seconds: 600 };

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Proc::new("git")
        .arg("-C").arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"])
        .args(args)
        .env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").env_remove("GIT_INDEX_FILE")
        .output().expect("run git");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

/// The test's own tree hash: a fresh index built from the files on disk.
fn disk_tree(worktree: &Path) -> String {
    let index = worktree.join(format!(".git-test-index-{}", std::process::id()));
    let gitdir = git(worktree, &["rev-parse", "--path-format=absolute", "--git-dir"]);
    let index = Path::new(&gitdir).join(index.file_name().unwrap());
    let run = |args: &[&str]| {
        let out = Proc::new("git").arg("-C").arg(worktree).args(args)
            .env("GIT_INDEX_FILE", &index).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    run(&["add", "-A", "--", ":/"]);
    let tree = run(&["write-tree"]);
    let _ = fs::remove_file(&index);
    tree
}

fn init_repo(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    fs::write(dir.join(".gitignore"), "ignored.log\n").unwrap();
    fs::write(dir.join("base.txt"), "base\n").unwrap();
    fs::write(dir.join("keep.txt"), "keep\n").unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "init"]);
}

struct Rig {
    _tmp: tempfile::TempDir,
    repo: PathBuf,
    forks: PathBuf,
    journal: Journal,
    rewinder: Rewinder,
    clock: u64,
    entropy: u64,
}

impl Rig {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        init_repo(&repo);
        let (mut journal, _) = Journal::open(&tmp.path().join("journal"), LIMITS, 1).unwrap();
        let mut rewinder = Rewinder::open(&journal).unwrap();
        rewinder.start_run(&mut journal, "main", &repo).unwrap();
        Self { forks: tmp.path().join("forks"), _tmp: tmp, repo, journal, rewinder, clock: 1, entropy: 1 }
    }

    fn input(&mut self, command: Command) -> Vec<Effect> {
        self.clock += 1;
        self.journal.apply(Input { now: self.clock, command }).unwrap()
    }

    fn add_chain(&mut self, project: u64, steps: std::ops::RangeInclusive<u64>) {
        let steps = steps.map(|id| Step {
            id, depends_on: if id > 1 && project == 1 { vec![id - 1] } else { vec![] }, gate: Gate::Ready,
        }).collect();
        self.input(Command::Add { project, plan: Plan { steps, seconds: 100_000, turns: 100, loops: 100, failures: 5 } });
    }

    /// Runs the next ready step of the engine to completion.
    fn run_step(&mut self, worker: u64) -> (u64, u64) {
        self.entropy += 1;
        let effects = self.input(Command::Dispatch { worker, entropy: self.entropy });
        let lease = effects.iter().find_map(|e| match e { Effect::Start { lease, .. } => Some(*lease), _ => None })
            .expect("a step is ready");
        self.input(Command::Complete { lease, success: true });
        (lease.project, lease.step)
    }
}

fn names(dir: &Path, glob: &str) -> Vec<String> {
    git(dir, &["for-each-ref", "--format=%(refname)", glob]).lines().map(str::to_string).collect()
}

#[test]
fn rewind_to_step_n_reproduces_the_tree_recorded_at_n() {
    let mut rig = Rig::new();
    rig.add_chain(1, 1..=3);
    let mut recorded = Vec::new();
    for step in 1..=3u64 {
        // The step's work: modify, add untracked, delete tracked, and write an ignored file.
        fs::write(rig.repo.join("base.txt"), format!("after step {step}\n")).unwrap();
        fs::write(rig.repo.join(format!("new{step}.txt")), format!("created by {step}\n")).unwrap();
        fs::write(rig.repo.join("ignored.log"), format!("log {step}\n")).unwrap();
        if step == 2 {
            fs::remove_file(rig.repo.join("keep.txt")).unwrap();
        }
        let (project, done) = rig.run_step(1);
        assert_eq!((project, done), (1, step));
        let snaps = rig.rewinder.sync(&mut rig.journal, "main", 1).unwrap();
        assert_eq!(snaps.len(), 1);
        // The recorded hash equals the independently computed hash of the files on disk.
        assert_eq!(snaps[0].tree, disk_tree(&rig.repo));
        assert!(snaps[0].seq <= rig.journal.len());
        recorded.push(snaps[0].clone());
    }
    assert!(rig.rewinder.sync(&mut rig.journal, "main", 1).unwrap().is_empty(), "no duplicate snapshots");
    fs::write(rig.repo.join("late.txt"), "work after step 3\n").unwrap();

    for n in [2u64, 1, 3, 1] {
        let before = disk_tree(&rig.repo);
        let restored = rig.rewinder.rewind(&mut rig.journal, "main", n).unwrap();
        let want = &recorded[n as usize - 1];
        assert_eq!(restored.tree, want.tree);
        assert_eq!(disk_tree(&rig.repo), want.tree, "rewind to step {n}");
        assert_eq!(fs::read_to_string(rig.repo.join("base.txt")).unwrap(), format!("after step {n}\n"));
        assert_eq!(rig.repo.join("keep.txt").exists(), n < 2);
        for later in n + 1..=3 {
            assert!(!rig.repo.join(format!("new{later}.txt")).exists());
        }
        // The state that was left is preserved under a hidden ref, not lost.
        let run = rig.rewinder.lineage().run("main").unwrap();
        let preserved = run.rewinds.last().unwrap();
        assert_eq!(preserved.preserved_tree, before);
        assert!(names(&rig.repo, "refs/knobler/preserved/").contains(&preserved.preserved_ref));
        assert_eq!(git(&rig.repo, &["rev-parse", &format!("{}^{{tree}}", preserved.preserved_ref)]), before);
    }
    // Ignored files are not part of the tree and are left alone.
    assert!(rig.repo.join("ignored.log").exists());
    // Snapshots live only under refs/knobler: no branch or tag appears.
    assert_eq!(git(&rig.repo, &["branch", "--list"]).trim_start_matches("* ").trim(), "main");
    assert_eq!(git(&rig.repo, &["tag", "--list"]), "");
    assert_eq!(names(&rig.repo, "refs/knobler/snapshots/").len(), 3);
    assert_eq!(names(&rig.repo, "refs/knobler/preserved/").len(), 4);
    // The hashes are in the journal and survive a restart.
    let reopened = Rewinder::open(&rig.journal).unwrap();
    assert_eq!(reopened.lineage(), rig.rewinder.lineage());
    rig.journal.store().audit_verify().unwrap();
}

#[test]
fn fork_completes_while_the_original_stays_intact() {
    let mut rig = Rig::new();
    rig.add_chain(1, 1..=3);
    for step in 1..=2u64 {
        fs::write(rig.repo.join(format!("s{step}.txt")), format!("step {step}\n")).unwrap();
        rig.run_step(1);
        rig.rewinder.sync(&mut rig.journal, "main", 1).unwrap();
    }
    fs::write(rig.repo.join("s3.txt"), "step 3 of the original\n").unwrap();
    rig.run_step(1);
    rig.rewinder.sync(&mut rig.journal, "main", 1).unwrap();
    let original_tree = disk_tree(&rig.repo);
    let original_snapshots = rig.rewinder.lineage().run("main").unwrap().snapshots.clone();
    let head = git(&rig.repo, &["rev-parse", "HEAD"]);
    let step2 = rig.rewinder.lineage().snapshot("main", 2).unwrap().clone();

    let fork_dir = rig.forks.join("alt");
    fs::create_dir_all(&rig.forks).unwrap();
    let change = Change {
        instruction: Some("נסה גישה אחרת".into()),
        provider: Some("provider-b".into()),
        model: None,
    };
    let forked = rig.rewinder.fork(&mut rig.journal, "main", 2, "alt", change.clone(), &fork_dir).unwrap();
    assert_eq!(forked.tree, step2.tree);
    assert_eq!(disk_tree(&fork_dir), step2.tree, "fork starts from the recorded tree");
    assert!(!fork_dir.join("s3.txt").exists());
    assert_eq!(rig.rewinder.lineage().run("alt").unwrap().change, change);

    // The fork continues: the engine runs its remaining step and the fork snapshots it.
    rig.add_chain(2, 3..=3);
    fs::write(fork_dir.join("s3.txt"), "step 3 of the fork\n").unwrap();
    assert_eq!(rig.run_step(2), (2, 3));
    let taken = rig.rewinder.sync(&mut rig.journal, "alt", 2).unwrap();
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].tree, disk_tree(&fork_dir));
    assert_ne!(taken[0].tree, original_tree);

    // A fork can be rewound and forked itself.
    rig.rewinder.rewind(&mut rig.journal, "alt", 3).unwrap();

    // The original run, worktree, branch and snapshots are untouched and readable.
    assert_eq!(disk_tree(&rig.repo), original_tree);
    assert_eq!(fs::read_to_string(rig.repo.join("s3.txt")).unwrap(), "step 3 of the original\n");
    assert_eq!(git(&rig.repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(rig.rewinder.lineage().run("main").unwrap().snapshots, original_snapshots);
    assert!(rig.rewinder.lineage().run("main").unwrap().rewinds.is_empty());
    for snapshot in &original_snapshots {
        assert_eq!(git(&rig.repo, &["rev-parse", &format!("{}^{{tree}}", snapshot.ref_name)]), snapshot.tree);
    }
    let reopened = Rewinder::open(&rig.journal).unwrap();
    assert_eq!(reopened.lineage(), rig.rewinder.lineage());
    rig.journal.store().audit_verify().unwrap();
}

#[test]
fn invalid_requests_change_nothing() {
    let mut rig = Rig::new();
    rig.add_chain(1, 1..=1);
    rig.run_step(1);
    rig.rewinder.sync(&mut rig.journal, "main", 1).unwrap();
    let before = rig.rewinder.lineage().clone();
    let rows = rig.journal.store().events_after(0, 10_000).unwrap().len();
    fs::create_dir_all(&rig.forks).unwrap();

    let dir = rig.forks.join("none");
    assert!(matches!(
        rig.rewinder.fork(&mut rig.journal, "main", 1, "none", Change::default(), &dir),
        Err(RewindError::Lineage(LineageError::EmptyChange))
    ));
    assert!(!dir.exists(), "no worktree is created for a refused fork");
    let change = Change { model: Some("m".into()), ..Change::default() };
    assert!(matches!(
        rig.rewinder.fork(&mut rig.journal, "main", 9, "x", change.clone(), &dir),
        Err(RewindError::Lineage(LineageError::UnknownStep { .. }))
    ));
    assert!(matches!(
        rig.rewinder.fork(&mut rig.journal, "main", 1, "../x", change.clone(), &dir),
        Err(RewindError::Lineage(LineageError::InvalidName(_)))
    ));
    assert!(matches!(
        rig.rewinder.fork(&mut rig.journal, "main", 1, "main", change, &dir),
        Err(RewindError::Lineage(LineageError::DuplicateRun(_)))
    ));
    assert!(matches!(
        rig.rewinder.rewind(&mut rig.journal, "main", 42),
        Err(RewindError::Lineage(LineageError::UnknownStep { .. }))
    ));
    assert!(matches!(
        rig.rewinder.rewind(&mut rig.journal, "ghost", 1),
        Err(RewindError::Lineage(LineageError::UnknownRun(_)))
    ));
    assert_eq!(rig.rewinder.lineage(), &before);
    assert_eq!(rig.journal.store().events_after(0, 10_000).unwrap().len(), rows);
    assert!(names(&rig.repo, "refs/knobler/preserved/").is_empty());
}

#[test]
fn snapshot_and_rewind_stay_within_the_performance_targets() {
    let mut rig = Rig::new();
    // P38 / P39 repository: 10k files, 20 changed per step.
    for d in 0..100 {
        let dir = rig.repo.join(format!("d{d}"));
        fs::create_dir_all(&dir).unwrap();
        for f in 0..100 {
            fs::write(dir.join(format!("f{f}.txt")), format!("file {d}/{f}\n")).unwrap();
        }
    }
    git(&rig.repo, &["add", "-A"]);
    git(&rig.repo, &["commit", "-q", "-m", "10k files"]);
    let change = |round: usize| {
        for f in 0..20 {
            fs::write(rig.repo.join(format!("d0/f{f}.txt")), format!("round {round} file {f}\n")).unwrap();
        }
    };
    // Warm-up (also the first snapshot, so rewind has a target).
    change(0);
    rig.rewinder.snapshot(&mut rig.journal, "main", 0).unwrap();

    // Three measured repetitions each, per docs/PERFORMANCE_TARGETS.md ("median of 3").
    let mut snapshot_ms = [0.0f64; 3];
    for (round, slot) in (1..=3usize).zip(&mut snapshot_ms) {
        change(round);
        let start = Instant::now();
        rig.rewinder.snapshot(&mut rig.journal, "main", round as u64).unwrap();
        *slot = start.elapsed().as_secs_f64() * 1000.0;
    }
    let mut rewind_ms = [0.0f64; 3];
    for slot in &mut rewind_ms {
        let start = Instant::now();
        rig.rewinder.rewind(&mut rig.journal, "main", 1).unwrap();
        *slot = start.elapsed().as_secs_f64() * 1000.0;
    }
    snapshot_ms.sort_by(f64::total_cmp);
    rewind_ms.sort_by(f64::total_cmp);
    let (snap_median, snap_max) = (snapshot_ms[1], snapshot_ms[2]);
    let (rewind_median, rewind_max) = (rewind_ms[1], rewind_ms[2]);
    println!("P38 snapshot ms (sorted): {snapshot_ms:.1?}, median {snap_median:.1}, max {snap_max:.1}");
    println!("P39 rewind ms (sorted): {rewind_ms:.1?}, median {rewind_median:.1}, max {rewind_max:.1}");
    // Release enforces the documented targets exactly (P38 <= 150 ms, P39 <= 1 s, tail <= 2x).
    // Debug (what `cargo test` / ci.sh --fast runs) allows the same 5x slack the rest of the
    // codebase uses for wall-clock gates, so a loaded CI host cannot fail on measurement noise;
    // the authoritative numbers are recorded on the owner's idle machine at G8.
    #[cfg(not(debug_assertions))]
    {
        assert!(snap_median <= 150.0, "P38: snapshot median {snap_median:.1} ms exceeds 150 ms");
        assert!(snap_max <= 300.0, "P38: snapshot max {snap_max:.1} ms exceeds 2x the median target");
        assert!(rewind_median <= 1000.0, "P39: rewind median {rewind_median:.1} ms exceeds 1000 ms");
        assert!(rewind_max <= 2000.0, "P39: rewind max {rewind_max:.1} ms exceeds 2x the median target");
    }
    #[cfg(debug_assertions)]
    {
        assert!(snap_median <= 750.0, "P38 (debug): snapshot median {snap_median:.1} ms exceeds 750 ms");
        assert!(rewind_median <= 5000.0, "P39 (debug): rewind median {rewind_median:.1} ms exceeds 5000 ms");
    }
}

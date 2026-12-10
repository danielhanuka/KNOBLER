use super::*;
use crate::Limits;
use std::process::Command as Proc;

const LIMITS: Limits = Limits { parallel: 1, projects: 2, steps_per_project: 4, lease_seconds: 60 };

fn git(dir: &Path, args: &[&str]) {
    let out = Proc::new("git").arg("-C").arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A journal row that claims a tree the hidden ref does not hold is refused, and the
/// worktree is left exactly as it was: the recorded hash is checked, never trusted.
#[test]
fn a_forged_journal_row_is_never_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("a.txt"), "one").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let (mut journal, _) = Journal::open(&tmp.path().join("j"), LIMITS, 1).unwrap();
    let mut rewinder = Rewinder::open(&journal).unwrap();
    rewinder.start_run(&mut journal, "main", &repo).unwrap();
    let first = rewinder.snapshot(&mut journal, "main", 1).unwrap();
    std::fs::write(repo.join("a.txt"), "two").unwrap();
    let second = rewinder.snapshot(&mut journal, "main", 2).unwrap();
    assert_ne!(first.tree, second.tree);

    // Step 7 claims step 2's tree but points at step 1's commit.
    let forged = Snapshot {
        run: "main".into(), step: 7, seq: journal.len(), tree: second.tree.clone(),
        commit: first.commit.clone(), ref_name: "refs/knobler/snapshots/main/forged".into(),
    };
    let event = Event::Snapshotted(forged);
    journal
        .append_engine(LINEAGE, rewinder.rev, event.kind(), "forged", event.encode().as_bytes())
        .unwrap();
    let mut rewinder = Rewinder::open(&journal).unwrap();
    std::fs::write(repo.join("a.txt"), "three").unwrap();
    let before = git::tree_of(&repo).unwrap();
    let err = rewinder.rewind(&mut journal, "main", 7).unwrap_err();
    assert!(matches!(err, RewindError::Tampered { .. }), "{err}");
    assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "three");
    assert_eq!(git::tree_of(&repo).unwrap(), before);
    assert!(rewinder.fork(&mut journal, "main", 7, "f", Change { model: Some("m".into()), ..Change::default() },
        &tmp.path().join("fork")).is_err());
    assert!(!tmp.path().join("fork").exists());
}

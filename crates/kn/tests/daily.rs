//! T99 acceptance: `kn` binds a project to a real Git repository, a Hebrew message yields
//! a proposed plan revision shown by `kn`, and the repository stays byte-identical until
//! approval. Needs `knoblerd` built beside `kn` (`cargo build -p knoblerd`).

use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

use sha2::{Digest, Sha256};

const KN: &str = env!("CARGO_BIN_EXE_kn");

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(root: &Path) -> Daemon {
    let daemon = Path::new(KN).with_file_name("knoblerd");
    assert!(
        daemon.exists(),
        "build the daemon first: cargo build -p knoblerd"
    );
    let mut child = Command::new(daemon)
        .arg("--root")
        .arg(root)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert!(ready.contains("socket"), "{ready}");
    Daemon(child)
}

/// Whether this process may apply the host sandbox the daemon confines every step with. macOS does
/// not nest sandboxes, so inside another one (a supervised session) the daemon fails closed and
/// approval of a plan with steps ends as `outcome_unknown` with nothing run.
fn confinement_available() -> bool {
    Command::new("/usr/bin/sandbox-exec")
        .args(["-p", "(version 1)(allow default)", "/usr/bin/true"])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn kn(root: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(KN)
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn git_out(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// Digest of every file under `dir`, `.git` included: names, modes and bytes.
fn tree_digest(dir: &Path) -> String {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    files.sort();
    let mut hash = Sha256::new();
    for file in files {
        hash.update(file.strip_prefix(dir).unwrap().to_string_lossy().as_bytes());
        hash.update(fs::read(&file).unwrap());
    }
    format!("{:x}", hash.finalize())
}

fn field(json: &str, key: &str) -> String {
    json.split(&format!("\"{key}\":\""))
        .nth(1)
        .unwrap_or_else(|| panic!("{key} in {json}"))
        .split('"')
        .next()
        .unwrap()
        .to_owned()
}

fn number(json: &str, key: &str) -> u64 {
    json.split(&format!("\"{key}\":"))
        .nth(1)
        .unwrap_or_else(|| panic!("{key} in {json}"))
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

#[test]
fn project_on_a_real_repository_hebrew_plan_and_untouched_until_approval() {
    let temporary = tempfile::tempdir().unwrap();
    let repo = fs::canonicalize(temporary.path()).unwrap().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("README.md"), "שלום\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    // A first status settles any index refresh, so later reads must not change a byte.
    git(&repo, &["status", "--short"]);
    let before = tree_digest(&repo);

    let root = temporary.path().join("data");
    let _daemon = start(&root);
    let repo_arg = repo.to_str().unwrap();

    // Refused: not a repository, relative path. Nothing is registered.
    let plain = temporary.path().join("plain");
    fs::create_dir(&plain).unwrap();
    let (code, _, err) = kn(
        &root,
        &[
            "project",
            "create",
            "--project",
            "bad",
            "--repo",
            plain.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 1, "{err}");
    let (code, _, _) = kn(
        &root,
        &[
            "project",
            "create",
            "--project",
            "bad",
            "--repo",
            "relative/path",
        ],
    );
    assert_eq!(code, 1);

    let (code, out, err) = kn(
        &root,
        &[
            "project",
            "create",
            "--project",
            "p1",
            "--repo",
            repo_arg,
            "--name",
            "דוגמה",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    println!("project.create -> {out}");
    let (code, out, _) = kn(&root, &["project", "get", "--project", "p1"]);
    assert_eq!(code, 0);
    assert!(
        out.contains(&format!("\"root\":\"{}\"", repo.display())),
        "{out}"
    );

    let (code, out, err) = kn(
        &root,
        &[
            "conversation",
            "message",
            "--project",
            "p1",
            "--plan",
            "plan-1",
            "--text",
            "להוסיף בדיקות; לעדכן את התיעוד",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    println!("{out}");
    assert!(out.contains("\"state\":\"proposed\""), "{out}");
    assert!(
        out.contains("תוכנית גרסה"),
        "kn prints the plan text: {out}"
    );
    assert!(out.contains("להוסיף בדיקות") && out.contains("לעדכן את התיעוד"));
    let digest = field(&out, "digest");
    let rev = number(&out, "rev");

    assert_eq!(
        tree_digest(&repo),
        before,
        "repository changed before approval"
    );

    // Approval of anything but the exact digest shown is refused and dispatches nothing.
    let rev_arg = rev.to_string();
    let (code, _, _) = kn(
        &root,
        &[
            "plan",
            "approve",
            "--project",
            "p1",
            "--plan",
            "plan-1",
            "--rev",
            &rev_arg,
            "--digest",
            "deadbeef",
        ],
    );
    assert_eq!(code, 1);
    assert!(
        !root.join("engine").exists(),
        "wrong digest must not reach the outbox"
    );
    assert_eq!(tree_digest(&repo), before);

    let (code, out, err) = kn(
        &root,
        &[
            "plan",
            "approve",
            "--project",
            "p1",
            "--plan",
            "plan-1",
            "--rev",
            &rev_arg,
            "--digest",
            &digest,
        ],
    );
    println!("plan.approve -> {out}");
    // Approval now runs the steps for real, in a worktree of this repository: the checked-out
    // tree and the project's own branch stay as they were; the work lands on the integration branch.
    let head = git_out(&repo, &["rev-parse", "HEAD"]);
    assert_eq!(git_out(&repo, &["rev-parse", "refs/heads/main"]), head);
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    if confinement_available() {
        assert_eq!(code, 0, "{out}{err}");
        assert!(number(&out, "outbox_intents") >= 1, "{out}");
        assert!(out.contains("\"outcome_unknown\":[]"), "{out}");
        assert_ne!(
            git_out(&repo, &["rev-parse", "refs/heads/knobler/integration"]),
            head
        );
    } else {
        assert_eq!(code, 1, "unconfined: fails closed, {out}{err}");
        assert!(err.contains("outcome_unknown"), "{err}");
        assert!(git_out(&repo, &["branch", "--list", "knobler/*"]).is_empty());
        assert_eq!(tree_digest(&repo), before, "nothing ran, nothing changed");
    }
    assert!(root.join("engine").exists());
}

fn repo_with_commit(base: &Path, name: &str) -> PathBuf {
    let repo = base.join(name);
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join("f"), name).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", name]);
    repo
}

fn engine_digest(root: &Path) -> String {
    tree_digest(&root.join("engine"))
}

/// Regressions from the T99 review: a refused create changes nothing, every approved plan
/// reaches the outbox, the shown revision is the stored one, a failed dispatch is repaired by
/// retrying the same operation, and the plan carries the fields the Mac app reads.
#[test]
fn review_regressions_stale_create_second_plan_revision_and_retry() {
    let temporary = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(temporary.path()).unwrap();
    let repo1 = repo_with_commit(&base, "r1");
    let repo2 = repo_with_commit(&base, "r2");
    let root = base.join("data");
    let _daemon = start(&root);

    let create = |repo: &Path, op: &str| {
        kn(
            &root,
            &[
                "project",
                "create",
                "--project",
                "p1",
                "--repo",
                repo.to_str().unwrap(),
                "--op-id",
                op,
            ],
        )
    };
    assert_eq!(create(&repo1, "op-c1").0, 0);
    let (code, _, _) = create(&repo2, "op-c2");
    assert_eq!(code, 1, "stale create is refused");
    let (_, events, _) = kn(&root, &["events", "--project", "p1", "--from", "0"]);
    assert!(
        !events.contains("r2"),
        "a refused create must not change the manifest: {events}"
    );
    assert_eq!(create(&repo1, "op-c1").0, 0, "same op-id stays idempotent");

    let msg = |plan: &str, rev: &str, text: &str, op: &str| {
        kn(
            &root,
            &[
                "conversation",
                "message",
                "--project",
                "p1",
                "--plan",
                plan,
                "--rev",
                rev,
                "--text",
                text,
                "--op-id",
                op,
            ],
        )
    };
    let (code, out, err) = msg("plan-1", "0", "להוסיף בדיקות", "op-m1");
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("תוכנית גרסה 1"), "{out}");
    let (code, out2, err) = msg("plan-1", "1", "להוסיף בדיקות ותיעוד", "op-m2");
    assert_eq!(code, 0, "{out2}{err}");
    assert!(
        out2.contains("תוכנית גרסה 2"),
        "revision shown matches store: {out2}"
    );
    assert_eq!(number(&out2, "rev"), 2);

    // Reusing a committed op-id from another operation must not re-register the project.
    let (code, _, _) = create(&repo2, "op-m1");
    assert_ne!(code, 0, "cross-operation op-id reuse is refused");
    let (_, events, _) = kn(&root, &["events", "--project", "p1", "--from", "0"]);
    assert!(
        !events.contains("r2"),
        "cross-op op-id reuse must not change the manifest: {events}"
    );

    // Mac-app fields on the stored event.
    let (_, events, _) = kn(&root, &["events", "--project", "p1", "--from", "0"]);
    for key in [
        "paths",
        "specialists",
        "expected_evidence",
        "dependencies",
        "budget_usd",
        "plan_digest",
    ] {
        assert!(events.contains(key), "plan.proposed lacks {key}: {events}");
    }
    assert!(
        events.contains("conversation.answered") && events.contains("תוכנית"),
        "conversation.answered with the Hebrew presentation is missing: {events}"
    );
    assert_eq!(
        events.matches("conversation.answered").count(),
        events.matches("\"plan.proposed\"").count(),
        "one answered event per proposal, none duplicated on retry: {events}"
    );

    let approve = |plan: &str, rev: u64, digest: &str, op: &str| {
        kn(
            &root,
            &[
                "plan",
                "approve",
                "--project",
                "p1",
                "--plan",
                plan,
                "--rev",
                &rev.to_string(),
                "--digest",
                digest,
                "--op-id",
                op,
            ],
        )
    };
    let (code, out, err) = approve("plan-1", 2, &field(&out2, "digest"), "op-a1");
    // Unconfined (nested sandbox): the intent is journaled, then the run fails closed.
    let confined = confinement_available();
    assert!(code == 0 || !confined, "{out}{err}");
    let after_first = engine_digest(&root);

    // A second plan on the same project reaches the outbox (journal changes).
    let (code, out3, err) = msg("plan-2", "0", "לעדכן את התיעוד", "op-m3");
    assert_eq!(code, 0, "{out3}{err}");
    let (code, out, err) = approve(
        "plan-2",
        number(&out3, "rev"),
        &field(&out3, "digest"),
        "op-a2",
    );
    assert!(code == 0 || !confined, "{out}{err}");
    assert_ne!(
        engine_digest(&root),
        after_first,
        "second plan wrote no intent"
    );
}

/// A dispatch failure after approval is not swallowed by an idempotent retry: the same
/// operation id repeats the dispatch and the intent reaches the outbox.
#[test]
fn failed_dispatch_is_repaired_by_retrying_the_same_operation() {
    let temporary = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(temporary.path()).unwrap();
    let repo = repo_with_commit(&base, "r1");
    let root = base.join("data");
    let _daemon = start(&root);
    let (code, ..) = kn(
        &root,
        &[
            "project",
            "create",
            "--project",
            "p1",
            "--repo",
            repo.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0);
    let (code, out, err) = kn(
        &root,
        &[
            "conversation",
            "message",
            "--project",
            "p1",
            "--plan",
            "plan-1",
            "--text",
            "להוסיף בדיקות",
        ],
    );
    assert_eq!(code, 0, "{out}{err}");
    let (digest, rev) = (field(&out, "digest"), number(&out, "rev").to_string());
    fs::write(root.join("engine"), b"not a directory").unwrap();
    let args = [
        "plan",
        "approve",
        "--project",
        "p1",
        "--plan",
        "plan-1",
        "--rev",
        &rev,
        "--digest",
        &digest,
        "--op-id",
        "op-retry",
    ];
    let (code, ..) = kn(&root, &args);
    assert_eq!(code, 1, "dispatch failure is reported");
    fs::remove_file(root.join("engine")).unwrap();
    let (code, out, err) = kn(&root, &args);
    if confinement_available() {
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            number(&out, "outbox_intents") >= 1,
            "retry wrote the intent: {out}"
        );
    } else {
        // The intent reached the outbox; the run then failed closed for lack of confinement.
        assert_eq!(code, 1, "{out}{err}");
        assert!(err.contains("outcome_unknown"), "{err}");
        assert!(root.join("engine").is_dir(), "retry wrote the journal");
    }
}

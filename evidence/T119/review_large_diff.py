"""Run an augmented sim test in a disposable copy of the reviewed revision."""
import io
import os
import tarfile
from pathlib import Path
import subprocess
import tempfile

evidence = Path(__file__).resolve().parent
with tempfile.TemporaryDirectory(prefix=".diff-probe-", dir=evidence) as checkout:
    archive = subprocess.check_output(["git", "archive", "HEAD"], cwd=evidence.parent.parent)
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        tar.extractall(checkout, filter="data")
    rpc = Path(checkout) / "crates/knoblerd/src/rpc.rs"
    marker = '        // A diff over the limit is cut on a UTF-8 boundary and marked.'
    probe = r'''
        let exact = std::process::Command::new("git")
            .args(["diff", &parent, &commit]).current_dir(&root).output().unwrap();
        assert!(exact.status.success());
        assert_eq!(diff.as_bytes(), exact.stdout);
        let output_path = git_in(&root, &["diff", "--name-only", &parent, &commit]);

        let large = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(large.path()).unwrap();
        let (mut rt, proposed, root) = alpha_with_plan(&base);
        let output_file = root.join(output_path);
        fs::create_dir_all(output_file.parent().unwrap()).unwrap();
        fs::write(output_file, "שלום 😀 \"quoted\"\n".repeat(8_000)).unwrap();
        git_in(&root, &["add", "-A"]);
        git_in(&root, &["commit", "-qm", "large sim input"]);
        let approved = approve_alpha(&mut rt, &proposed);
        let completed = approved.events.iter().find(|e| e.kind == "step.completed").unwrap();
        let payload = completed.payload.as_ref().unwrap();
        let commit = String::decode(&payload["commit"]).unwrap();
        let full = std::process::Command::new("git")
            .args(["diff", &format!("{commit}^1"), &commit])
            .current_dir(&root).output().unwrap();
        assert!(full.status.success());
        let full = String::from_utf8(full.stdout).unwrap();
        let cut = String::decode(&payload["diff"]).unwrap();
        assert!(full.len() > 65_536 && !cut.is_empty() && full.starts_with(&cut));
        assert!(cut.len() < full.len() && bool::decode(&payload["diff_truncated"]).unwrap());
        let rows = rt.store.as_ref().unwrap().events_after(0, 100).unwrap();
        let row = rows.iter().find(|e| e.kind == "step.completed").unwrap();
        let knobler_store::Payload::Inline(bytes) = &row.payload else { panic!("stored as attachment") };
        assert!(bytes.len() <= knobler_store::INLINE_LIMIT);
        println!("exact small diff matched; full={} bytes, retained={} bytes, inline payload={} bytes, diff_truncated=true",
                 full.len(), cut.len(), bytes.len());
'''
    source = rpc.read_text()
    assert source.count(marker) == 1
    rpc.write_text(source.replace(marker, probe + marker))
    subprocess.run(
        ["cargo", "test", "--locked", "-p", "knoblerd", "--bin", "knoblerd",
         "step_completed_carries", "--", "--nocapture"],
        cwd=checkout, check=True,
        env={**os.environ, "CARGO_TARGET_DIR": str(Path(checkout) / "target")},
    )

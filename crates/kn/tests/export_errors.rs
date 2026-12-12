//! Offline restore must fail safely and explain failures in Hebrew.
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn refuses_corruption_and_nonempty_root() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("corrupt");
    fs::create_dir(&archive).unwrap();
    let empty_root = tmp.path().join("empty");
    fs::create_dir(&empty_root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kn"))
        .args(["export", "restore", "--from"])
        .arg(&archive)
        .arg("--root")
        .arg(&empty_root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("השחזור נכשל"));
    assert_eq!(fs::read_dir(&empty_root).unwrap().count(), 0);

    let occupied = tmp.path().join("occupied");
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("keep"), b"unchanged").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kn"))
        .args(["export", "restore", "--from"])
        .arg(&archive)
        .arg("--root")
        .arg(&occupied)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("אינה ריקה"));
    assert_eq!(fs::read(occupied.join("keep")).unwrap(), b"unchanged");
}

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn restored_root_is_private_and_a_tampered_export_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let source = knobler_store::Store::open(&tmp.path().join("src/store")).unwrap();
    let export = tmp.path().join("export");
    source.export(&export).unwrap();
    drop(source);

    let root = tmp.path().join("restored");
    let output = Command::new(env!("CARGO_BIN_EXE_kn"))
        .args(["export", "restore", "--from"])
        .arg(&export)
        .arg("--root")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // knoblerd starts only on a private root; nothing restored may be readable by other users.
    assert_eq!(mode(&root), 0o700);
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                assert_eq!(mode(&path), 0o700, "{}", path.display());
                stack.push(path);
            } else {
                assert_eq!(mode(&path), 0o600, "{}", path.display());
            }
        }
    }

    let journal = export.join("journal.sqlite3");
    let mut bytes = fs::read(&journal).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&journal, bytes).unwrap();
    let tampered_root = tmp.path().join("tampered");
    let output = Command::new(env!("CARGO_BIN_EXE_kn"))
        .args(["export", "restore", "--from"])
        .arg(&export)
        .arg("--root")
        .arg(&tampered_root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("השחזור נכשל"));
    assert!(!tampered_root.exists());
}

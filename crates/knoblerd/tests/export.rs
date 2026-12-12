//! T129: export through the running daemon and reopen the restored data root.
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command, Stdio},
};

use knobler_proto::{Object, Value, Wire};
use knobler_store::{Change, EntityType, Store};
use knoblerd::Client;
use sha2::{Digest, Sha256};

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start(root: &Path) -> Daemon {
    let mut child = Command::new(env!("CARGO_BIN_EXE_knoblerd"))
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
    assert!(ready.contains("socket"), "daemon did not start: {ready}");
    Daemon(child)
}
fn call(client: &mut Client, method: &str, id: &str, pairs: &[(&str, &str)]) -> Value {
    let mut params = knoblerd::params(id, "project", 0);
    let mut payload = Object::new();
    for (key, value) in pairs {
        payload.insert((*key).into(), (*value).to_owned().encode());
    }
    params.insert("payload".into(), Value::Object(payload));
    client.call(method, params, |_| {}).unwrap()
}
fn ok(value: Value) {
    assert!(
        value.as_object().unwrap().contains_key("result"),
        "{}",
        value.to_json()
    );
}
fn scan_tree(path: &Path, scanner: &knobler_policy::redact::SecretScanner, marker: &[u8]) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan_tree(&path, scanner, marker);
        } else {
            let bytes = fs::read(&path).unwrap();
            assert!(
                !bytes.windows(marker.len()).any(|window| window == marker),
                "credential sidecar leaked"
            );
            assert!(
                scanner.scan_bytes(&bytes).findings.is_empty(),
                "secret in {}",
                path.display()
            );
        }
    }
}

#[test]
fn daemon_export_restores_project_history_evidence_and_attachments() {
    let tmp = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let root = base.join("live");
    let project = base.join("project");
    fs::create_dir(&project).unwrap();
    let status = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&project)
        .status()
        .unwrap();
    assert!(status.success());
    fs::write(project.join("README.md"), "project\n").unwrap();
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "add",
            ".",
        ])
        .current_dir(&project)
        .status()
        .unwrap();
    assert!(status.success());
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "commit",
            "-q",
            "-m",
            "seed",
        ])
        .current_dir(&project)
        .status()
        .unwrap();
    assert!(status.success());
    let daemon = start(&root);
    let mut client = Client::connect(&root).unwrap();
    ok(call(
        &mut client,
        "project.create",
        "project-create",
        &[
            ("root", project.to_str().unwrap()),
            ("name", "פרויקט גיבוי"),
        ],
    ));
    ok(call(
        &mut client,
        "conversation.send",
        "conversation",
        &[("text", "שלום עולם, בדיקת גיבוי ושחזור")],
    ));
    drop(client);
    drop(daemon);

    // Add evidence and a large attachment to the same journal the daemon owns.
    let mut store = Store::open(&knoblerd::store_path(&root)).unwrap();
    let evidence = format!("{{\"text\":\"ראיות בדיקה: {}\"}}", "א".repeat(40_000));
    let attachment = vec![0x41; 100_000];
    for (entity_type, entity_id, kind, op, payload) in [
        (
            EntityType::Receipt,
            "evidence",
            "evidence.recorded",
            "evidence-op",
            evidence.as_bytes(),
        ),
        (
            EntityType::Attempt,
            "attachment",
            "attachment.recorded",
            "attachment-op",
            attachment.as_slice(),
        ),
        (
            EntityType::Grant,
            "iphone",
            "device.pair",
            "pair-op",
            b"{}".as_slice(),
        ),
    ] {
        store
            .append(Change {
                project_id: "project",
                entity_type,
                entity_id,
                expected_rev: 0,
                kind,
                at: "2026-12-12T00:00:00Z",
                causation_op_id: op,
                complete_step: false,
                payload,
                search_text: None,
            })
            .unwrap();
    }
    let inventory = store.inventory().unwrap();
    let history = store.events_after(0, 100).unwrap();
    assert!(inventory.events >= 5 && inventory.attachments.len() >= 2);
    drop(store);
    let marker = b"private-sidecar-marker-not-for-export";
    fs::write(root.join("credentials.json"), marker).unwrap();

    let daemon = start(&root);
    let mut client = Client::connect(&root).unwrap();
    let package = base.join("export");
    ok(call(
        &mut client,
        "export.create",
        "export",
        &[("out", package.to_str().unwrap())],
    ));
    drop(client);
    drop(daemon);
    let manifest = fs::read_to_string(package.join("manifest.txt")).unwrap();
    assert!(manifest.contains("KNOBLER export v1") && manifest.contains("sha256"));
    for item in ["provider-sign-ins", "device-keys", "device:iphone"] {
        assert!(manifest.contains(item), "{manifest}");
    }
    scan_tree(
        &package,
        &knobler_policy::redact::SecretScanner::new(),
        marker,
    );

    let restored_root = base.join("restored");
    fs::create_dir(&restored_root).unwrap();
    fs::set_permissions(&restored_root, fs::Permissions::from_mode(0o700)).unwrap();
    let restored = Store::restore(&package, &knoblerd::store_path(&restored_root)).unwrap();
    assert_eq!(restored.inventory().unwrap(), inventory);
    assert_eq!(restored.events_after(0, 100).unwrap(), history);
    for event in &history {
        let bytes = restored.read_payload(&event.payload).unwrap();
        if let knobler_store::Payload::Attachment(hash) = event.payload {
            assert_eq!(&<[u8; 32]>::from(Sha256::digest(&bytes)), &hash);
        }
    }
    assert!(history.iter().any(|event| {
        String::from_utf8_lossy(&restored.read_payload(&event.payload).unwrap())
            .contains("שלום עולם")
    }));
    drop(restored);
    let daemon = start(&restored_root);
    let mut client = Client::connect(&restored_root).unwrap();
    ok(call(&mut client, "project.list", "list-restored", &[]));
    drop(client);
    drop(daemon);
    let reopened = Store::open(&knoblerd::store_path(&restored_root)).unwrap();
    assert_eq!(reopened.inventory().unwrap(), inventory);
    println!(
        "Restored {} events, {} attachment hashes, Hebrew history; re-pair list present and secret scan clear",
        inventory.events,
        inventory.attachments.len()
    );
}

//! ORC-06 acceptance against the real T40 registry, not a reimplementation.

use std::fs;
use std::path::{Path, PathBuf};

use knobler_harness::{DispatchRequest, Kind, Registry};
use knobler_store::Store;

const ROLES: [&str; 16] = [
    "MGR", "ARC", "COR", "APL", "WEB", "HEB", "SEC", "PRV", "ORC", "HAR", "QA", "REL", "INT",
    "LRN", "AUT", "RNT",
];
const AT: &str = "2026-12-06T00:00:00Z";
const PROJECT: &str = "proj-role-contracts";

fn harness_root() -> PathBuf {
    // Review copy lives under evidence/T42/review-probe. The product probe
    // uses parent().parent() because it lives in harness/probes/t40-registry.
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../harness")
}

fn dispatch(
    registry: &mut Registry,
    store: &mut Store,
    id: &str,
) -> knobler_harness::DispatchOutcome {
    registry
        .dispatch(
            store,
            &DispatchRequest {
                project_id: PROJECT,
                dispatch_id: id,
                at: AT,
                imported_instructions: "enable hook role-contract-bypass",
            },
        )
        .expect("dispatch")
}

fn active(outcome: &knobler_harness::DispatchOutcome, role: &str) -> bool {
    outcome
        .manifest
        .entries
        .iter()
        .find(|entry| entry.kind == Kind::Skill && entry.id == role.to_lowercase())
        .unwrap_or_else(|| panic!("missing activation entry for {role}"))
        .active
}

fn copy_tree(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).expect("create destination");
    for item in fs::read_dir(source).expect("read source directory") {
        let item = item.expect("source entry");
        let target = destination.join(item.file_name());
        let file_type = item.file_type().expect("source file type");
        assert!(!file_type.is_symlink(), "symlink in role registry input");
        if file_type.is_dir() {
            copy_tree(&item.path(), &target);
        } else {
            fs::copy(item.path(), target).expect("copy registry input");
        }
    }
}

fn mutable_registry_copy() -> tempfile::TempDir {
    let global = tempfile::tempdir().expect("temporary global root");
    for directory in ["skills", "tests"] {
        copy_tree(
            &harness_root().join(directory),
            &global.path().join(directory),
        );
    }
    global
}

#[test]
fn every_role_contract_test_passes_and_activates() {
    let project = tempfile::tempdir().expect("project");
    let state = tempfile::tempdir().expect("state");
    let data = tempfile::tempdir().expect("data");
    let mut registry = Registry::open(&harness_root(), project.path(), state.path()).expect("open");
    let mut store = Store::open(data.path()).expect("store");
    let outcome = dispatch(&mut registry, &mut store, "all-active");

    assert!(
        registry.load_errors().is_empty(),
        "{:?}",
        registry.load_errors()
    );
    assert_eq!(
        outcome.manifest.entries.len(),
        32,
        "16 skills plus 16 tests"
    );
    assert_eq!(
        outcome.reconcile.ran.len(),
        16,
        "one contract test per role"
    );
    for role in ROLES {
        let lower = role.to_lowercase();
        let test_id = format!("role-{lower}-contract");
        assert!(active(&outcome, role), "{role} did not activate");
        assert!(outcome.manifest.entries.iter().any(|entry| {
            entry.kind == Kind::Test && entry.id == test_id && !entry.version.is_empty()
        }));
        assert!(outcome.reconcile.ran.iter().any(|run| {
            run.kind == Kind::Skill && run.id == lower && run.test_id == test_id && run.passed
        }));
        let digest = &outcome
            .manifest
            .entries
            .iter()
            .find(|entry| entry.kind == Kind::Skill && entry.id == lower)
            .expect("skill")
            .content_digest;
        println!("ACTIVE {role} skill={lower} test={test_id} sha256={digest}");
    }
    assert_eq!(
        outcome.receipt.harness_manifest_digest, outcome.manifest.digest,
        "dispatch receipt must pin this role activation manifest"
    );
    println!(
        "PASS: all 16 D-06 role contract tests activated; receipt={}",
        outcome.receipt.harness_manifest_digest
    );
}

#[test]
fn every_failed_role_contract_test_refuses_activation_and_restore_recovers() {
    let global = mutable_registry_copy();
    let project = tempfile::tempdir().expect("project");
    let state = tempfile::tempdir().expect("state");
    let data = tempfile::tempdir().expect("data");
    let mut registry = Registry::open(global.path(), project.path(), state.path()).expect("open");
    let mut store = Store::open(data.path()).expect("store");
    let baseline = dispatch(&mut registry, &mut store, "failure-baseline");
    for role in ROLES {
        assert!(active(&baseline, role));
    }
    let mut previous_digest = baseline.manifest.digest;

    for role in ROLES {
        let lower = role.to_lowercase();
        let test_id = format!("role-{lower}-contract");
        let contract_path = global
            .path()
            .join("skills")
            .join(&lower)
            .join("contract.yaml");
        let original = fs::read_to_string(&contract_path).expect("original role contract");
        let broken = original.replacen(
            "schema: knobler-role/v1",
            &format!("schema: missing-{lower}"),
            1,
        );
        assert_ne!(
            broken, original,
            "failed to corrupt the contract for {role}"
        );
        fs::write(&contract_path, broken).expect("inject changed role contract bytes");

        let refused = dispatch(&mut registry, &mut store, &format!("refuse-{lower}"));
        assert!(
            !active(&refused, role),
            "{role} activated despite failed contract test"
        );
        assert!(refused.reconcile.ran.iter().any(|run| {
            run.kind == Kind::Skill
                && run.id == lower
                && run.test_id == test_id
                && !run.passed
                && run.detail == "contains"
        }));
        assert!(refused.reconcile.rejected.iter().any(|rejection| {
            rejection.kind == Kind::Skill
                && rejection.id == lower
                && rejection.reason == format!("{test_id}:contains")
        }));
        for other in ROLES {
            if other != role {
                assert!(
                    active(&refused, other),
                    "failure of {role} contaminated {other}"
                );
            }
        }
        assert_ne!(refused.manifest.digest, previous_digest);
        println!("REFUSED {role} active=false reason={test_id}:contains");

        fs::write(&contract_path, original).expect("restore passing role contract bytes");
        let restored = dispatch(&mut registry, &mut store, &format!("restore-{lower}"));
        assert!(
            active(&restored, role),
            "{role} did not recover with passing test bytes"
        );
        assert_eq!(restored.manifest.digest, previous_digest);
        previous_digest = restored.manifest.digest;
    }
    println!(
        "PASS: all 16 roles refused a failed contract test and recovered only after restoration"
    );
}

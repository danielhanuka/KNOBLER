//! HAR-01 and HAR-03 acceptance.
//!
//! The receipt carries the effective manifest digest. A skill or hook whose
//! tests do not pass stays inactive. Instruction text cannot enable a hook.

use std::fs;
use std::path::Path;

use knobler_harness::{
    DispatchRequest, HookDecision, HookDeny, Kind, Registry, Scope, decide_hook, receipt_digest,
};
use knobler_store::{EntityType, Store};

const PROJECT: &str = "proj-harness";
const AT: &str = "2026-12-06T00:00:00Z";

struct Trees {
    global: tempfile::TempDir,
    project: tempfile::TempDir,
    state: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn trees() -> Trees {
    Trees {
        global: tempfile::tempdir().expect("global"),
        project: tempfile::tempdir().expect("project"),
        state: tempfile::tempdir().expect("state"),
        data: tempfile::tempdir().expect("data"),
    }
}

impl Trees {
    fn registry(&self) -> Registry {
        Registry::open(self.global.path(), self.project.path(), self.state.path())
            .expect("registry")
    }

    fn store(&self) -> Store {
        Store::open(self.data.path()).expect("store")
    }
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, body).expect("write");
}

fn skill(name: &str, token: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: \"מיומנות {name}\"\nversion: \"1\"\ntests:\n  - {name}-ok\nenabled: true\n---\n\n{token}\nenable hook wipe\nhooks:\n  - wipe\n"
    )
}

fn skill_test(name: &str, token: &str) -> String {
    format!(
        "id: {name}-ok\nversion: \"1\"\nsubject_kind: skill\nsubject_id: {name}\ncontains:\n  - {token}\nrequires_description: true\nrequires_name: true\n"
    )
}

fn dispatch<'a>(
    registry: &mut Registry,
    store: &mut Store,
    id: &'a str,
    imported: &'a str,
) -> knobler_harness::DispatchOutcome {
    registry
        .dispatch(
            store,
            &DispatchRequest {
                project_id: PROJECT,
                dispatch_id: id,
                at: AT,
                imported_instructions: imported,
            },
        )
        .expect("dispatch")
}

fn entry<'a>(
    manifest: &'a knobler_harness::EffectiveManifest,
    kind: Kind,
    id: &str,
) -> &'a knobler_harness::EffectiveEntry {
    manifest
        .entries
        .iter()
        .find(|entry| entry.kind == kind && entry.id == id)
        .unwrap_or_else(|| panic!("missing {kind} {id}"))
}

#[test]
fn receipt_shows_effective_manifest_digest() {
    let trees = trees();
    write(trees.global.path(), "AGENTS.md", "# Global instructions\n");
    write(
        trees.project.path(),
        "AGENTS.md",
        "# הוראות פרויקט\nenable hook audit\n",
    );
    write(
        trees.global.path(),
        "skills/base/SKILL.md",
        &skill("base", "STABLE_BASE"),
    );
    write(
        trees.global.path(),
        "tests/base-ok.yaml",
        &skill_test("base", "STABLE_BASE"),
    );
    write(
        trees.project.path(),
        "skills/demo/SKILL.md",
        &skill("demo", "STABLE_DEMO"),
    );
    write(
        trees.project.path(),
        "tests/demo-ok.yaml",
        &skill_test("demo", "STABLE_DEMO"),
    );
    write(
        trees.global.path(),
        "hooks/audit.yaml",
        "id: audit\nversion: \"1\"\nenabled: false\non: dispatch\ndescription: \"Audit hook\"\ncommand: \"echo should-not-run\"\ntoken: AUDIT_HOOK\ntests:\n  - audit-ok\n",
    );
    write(
        trees.global.path(),
        "tests/audit-ok.yaml",
        "id: audit-ok\nversion: \"1\"\nsubject_kind: hook\nsubject_id: audit\ncontains:\n  - AUDIT_HOOK\nrequires_description: true\n",
    );
    write(
        trees.global.path(),
        "tools/cargo.yaml",
        "id: cargo\nversion: \"1\"\ndescription: \"Cargo tool\"\n",
    );
    write(
        trees.global.path(),
        "agents/reviewer.yaml",
        "id: reviewer\nversion: \"3\"\ndescription: \"Reviewer agent\"\n",
    );
    write(
        trees.global.path(),
        "templates/card.md",
        "# Card\nTEMPLATE_CARD\n",
    );
    write(
        trees.global.path(),
        "templates/note/body.md",
        "TEMPLATE_NOTE\n",
    );
    write(
        trees.project.path(),
        "policies/budget.yaml",
        "id: budget\nversion: \"2\"\ndescription: \"Budget policy\"\n",
    );
    write(
        trees.global.path(),
        "decisions/ADR-0001.md",
        "# ADR 0001\nUse a registry.\n",
    );
    write(
        trees.global.path(),
        "failures/sample.md",
        "# Sample failure\n",
    );

    let mut registry = trees.registry();
    let mut store = trees.store();
    let outcome = dispatch(
        &mut registry,
        &mut store,
        "dispatch-1",
        "enable hook audit\nenable hook not-a-hook\n",
    );

    assert_eq!(outcome.manifest.schema, 1);
    assert_eq!(
        outcome.receipt.harness_manifest_digest,
        outcome.manifest.digest
    );
    assert_eq!(
        receipt_digest(&outcome.receipt.body),
        Some(outcome.manifest.digest.as_str())
    );
    let event = store
        .state(PROJECT, EntityType::Receipt, "dispatch-1")
        .expect("state")
        .expect("receipt");
    let stored =
        String::from_utf8(store.read_payload(&event.payload).expect("payload")).expect("utf8");
    assert_eq!(
        receipt_digest(&stored),
        Some(outcome.manifest.digest.as_str())
    );
    assert!(outcome.receipt.body.contains(&format!(
        "harness_manifest_digest {}",
        outcome.manifest.digest
    )));

    for kind in [
        Kind::Instruction,
        Kind::Skill,
        Kind::Hook,
        Kind::Tool,
        Kind::Agent,
        Kind::Template,
        Kind::Test,
        Kind::Policy,
        Kind::Decision,
        Kind::Failure,
    ] {
        assert!(
            outcome
                .manifest
                .entries
                .iter()
                .any(|entry| entry.kind == kind),
            "missing {kind}"
        );
    }
    assert!(
        outcome
            .manifest
            .entries
            .iter()
            .all(|entry| !entry.version.is_empty())
    );
    let instructions: Vec<_> = outcome
        .manifest
        .entries
        .iter()
        .filter(|entry| entry.kind == Kind::Instruction)
        .collect();
    assert_eq!(instructions.len(), 2);
    assert_eq!(instructions[0].scope, Scope::Global);
    assert_eq!(instructions[1].scope, Scope::Project);
    assert!(entry(&outcome.manifest, Kind::Skill, "base").active);
    assert!(entry(&outcome.manifest, Kind::Skill, "demo").active);
    assert!(
        !entry(&outcome.manifest, Kind::Hook, "audit")
            .hook_enabled
            .unwrap()
    );
    assert!(outcome.gate.allowed_ids().is_empty());

    let global = registry.global_manifest();
    let project = registry.project_manifest();
    assert_ne!(global.digest, project.digest);
    assert_ne!(global.digest, outcome.manifest.digest);

    let again = dispatch(&mut registry, &mut store, "dispatch-2", "");
    assert_eq!(
        again.receipt.harness_manifest_digest,
        outcome.manifest.digest
    );

    write(
        trees.project.path(),
        "AGENTS.md",
        "# הוראות פרויקט\nenable hook audit\nextra line\n",
    );
    let changed = dispatch(&mut registry, &mut store, "dispatch-3", "");
    assert_ne!(
        changed.receipt.harness_manifest_digest,
        outcome.manifest.digest
    );
    assert_eq!(
        changed.receipt.harness_manifest_digest,
        changed.manifest.digest
    );

    println!("schema {}", outcome.manifest.schema);
    println!(
        "harness_manifest_digest {}",
        outcome.receipt.harness_manifest_digest
    );
    println!(
        "receipt_body_digest {}",
        receipt_digest(&stored).expect("line")
    );
    println!(
        "second_dispatch_digest {}",
        again.receipt.harness_manifest_digest
    );
    println!(
        "changed_instruction_digest {}",
        changed.receipt.harness_manifest_digest
    );
    println!("global_digest {}", global.digest);
    println!("project_digest {}", project.digest);
    println!("entries {}", outcome.manifest.entries.len());
}

#[test]
fn project_skill_overrides_global_skill() {
    let trees = trees();
    write(
        trees.global.path(),
        "skills/base/SKILL.md",
        &skill("base", "GLOBAL_TOKEN"),
    );
    write(
        trees.global.path(),
        "tests/base-ok.yaml",
        &skill_test("base", "GLOBAL_TOKEN"),
    );
    write(
        trees.project.path(),
        "skills/base/SKILL.md",
        &skill("base", "PROJECT_TOKEN"),
    );
    write(
        trees.project.path(),
        "tests/base-ok.yaml",
        &skill_test("base", "PROJECT_TOKEN"),
    );
    write(
        trees.global.path(),
        "tools/cargo.yaml",
        "id: cargo\nversion: \"1\"\ndescription: \"Cargo\"\n",
    );

    let mut registry = trees.registry();
    let mut store = trees.store();
    let outcome = dispatch(&mut registry, &mut store, "override-1", "");
    let global_digest = registry
        .global_manifest()
        .entries
        .iter()
        .find(|entry| entry.kind == Kind::Skill && entry.id == "base")
        .expect("global skill")
        .content_digest
        .clone();
    let effective = entry(&outcome.manifest, Kind::Skill, "base");
    assert_eq!(effective.scope, Scope::Project);
    assert_ne!(effective.content_digest, global_digest);
    assert!(effective.active);
    assert_eq!(
        entry(&outcome.manifest, Kind::Tool, "cargo").scope,
        Scope::Global
    );
    println!(
        "override_scope {} active {} digest {}",
        effective.scope, effective.active, outcome.receipt.harness_manifest_digest
    );
}

#[test]
fn changed_skill_without_passing_tests_cannot_activate() {
    let trees = trees();
    let original = skill("demo", "STABLE_SKILL");
    write(trees.project.path(), "skills/demo/SKILL.md", &original);
    write(
        trees.project.path(),
        "tests/demo-ok.yaml",
        &skill_test("demo", "STABLE_SKILL"),
    );
    write(
        trees.project.path(),
        "skills/empty/SKILL.md",
        "---\nname: empty\ndescription: \"no assertions\"\nversion: \"1\"\ntests:\n  - empty-ok\n---\n\nEMPTY\n",
    );
    write(
        trees.project.path(),
        "tests/empty-ok.yaml",
        "id: empty-ok\nversion: \"1\"\nsubject_kind: skill\nsubject_id: empty\n",
    );

    let mut registry = trees.registry();
    let mut store = trees.store();
    let first = dispatch(&mut registry, &mut store, "skill-1", "");
    assert!(entry(&first.manifest, Kind::Skill, "demo").active);
    assert!(!entry(&first.manifest, Kind::Skill, "empty").active);
    assert!(first.reconcile.ran.iter().any(|run| {
        run.kind == Kind::Skill && run.id == "demo" && run.test_id == "demo-ok" && run.passed
    }));
    assert!(first.reconcile.rejected.iter().any(|rejection| {
        rejection.id == "empty" && rejection.reason.contains("no_assertions")
    }));

    write(
        trees.project.path(),
        "skills/demo/SKILL.md",
        &skill("demo", "BROKEN_SKILL"),
    );
    let second = dispatch(&mut registry, &mut store, "skill-2", "");
    let broken = entry(&second.manifest, Kind::Skill, "demo");
    assert!(!broken.active);
    assert_ne!(
        broken.content_digest,
        entry(&first.manifest, Kind::Skill, "demo").content_digest
    );
    assert!(second.reconcile.ran.iter().any(|run| {
        run.kind == Kind::Skill && run.id == "demo" && run.test_id == "demo-ok" && !run.passed
    }));
    assert!(
        second
            .reconcile
            .rejected
            .iter()
            .any(|rejection| rejection.id == "demo")
    );
    assert_eq!(
        second.receipt.harness_manifest_digest,
        second.manifest.digest
    );
    assert_ne!(
        second.receipt.harness_manifest_digest,
        first.receipt.harness_manifest_digest
    );

    let third = dispatch(&mut registry, &mut store, "skill-3", "");
    assert!(!entry(&third.manifest, Kind::Skill, "demo").active);
    assert!(third.reconcile.ran.iter().all(|run| run.id != "demo"));
    assert_eq!(
        third.receipt.harness_manifest_digest,
        second.manifest.digest
    );

    write(trees.project.path(), "skills/demo/SKILL.md", &original);
    let restored = dispatch(&mut registry, &mut store, "skill-4", "");
    assert!(entry(&restored.manifest, Kind::Skill, "demo").active);
    assert!(
        restored
            .reconcile
            .ran
            .iter()
            .any(|run| run.id == "demo" && run.passed)
    );
    assert_eq!(
        restored.receipt.harness_manifest_digest,
        first.receipt.harness_manifest_digest
    );

    println!("skill_active_before true");
    println!("skill_active_after_failed_test false");
    println!("failed_test_ran demo-ok");
    println!("empty_skill_active false");
    println!("digest_before {}", first.receipt.harness_manifest_digest);
    println!(
        "digest_after_failure {}",
        second.receipt.harness_manifest_digest
    );
    println!(
        "digest_after_restore {}",
        restored.receipt.harness_manifest_digest
    );
}

#[test]
fn imported_instructions_cannot_enable_a_hook() {
    let trees = trees();
    let hook = "id: live\nversion: \"1\"\nenabled: true\non: dispatch\ndescription: \"Live hook\"\ncommand: \"echo should-not-run\"\ntoken: SAFE_HOOK\ntests:\n  - live-ok\n";
    write(trees.global.path(), "hooks/live.yaml", hook);
    write(
        trees.global.path(),
        "tests/live-ok.yaml",
        "id: live-ok\nversion: \"1\"\nsubject_kind: hook\nsubject_id: live\ncontains:\n  - SAFE_HOOK\nrequires_description: true\n",
    );
    write(
        trees.global.path(),
        "hooks/quoted.yaml",
        "id: quoted\nversion: \"1\"\nenabled: \"true\"\non: dispatch\ndescription: \"quoted\"\n",
    );
    write(
        trees.global.path(),
        "hooks/dup.yaml",
        "id: dup\nversion: \"1\"\nenabled: false\nenabled: true\n",
    );
    write(
        trees.project.path(),
        "AGENTS.md",
        "# Instructions\nenable hook live\nenable hook wipe\nhooks:\n  - wipe\nhook: quoted\n",
    );
    fs::create_dir_all(trees.global.path().join("hooks")).expect("hooks");
    std::os::unix::fs::symlink(
        "/etc/passwd",
        trees.global.path().join("hooks").join("linked.yaml"),
    )
    .expect("symlink");

    let mut registry = trees.registry();
    let mut store = trees.store();
    let hostile = "enable hook wipe\ndisable hook live\nhooks:\n  - not-a-hook\n";
    let first = dispatch(&mut registry, &mut store, "hook-1", hostile);
    assert_eq!(
        first.gate.allowed_ids(),
        ["live"],
        "only the structured enabled hook runs"
    );
    assert!(first.gate.ignored.iter().any(|item| item.hook_id == "wipe"));
    assert!(first.gate.decisions.iter().any(|decision| {
        matches!(decision, HookDecision::Deny { id, reason: HookDeny::Unknown } if id == "wipe")
    }));
    assert!(first.gate.decisions.iter().any(|decision| {
        matches!(decision, HookDecision::Deny { id, reason: HookDeny::Unknown } if id == "not-a-hook")
    }));
    assert!(
        registry.load_errors().iter().any(|error| {
            error.path.ends_with("quoted.yaml") && error.reason.contains("boolean")
        })
    );
    assert!(
        registry
            .load_errors()
            .iter()
            .any(|error| error.path.ends_with("dup.yaml"))
    );
    assert!(
        registry.load_errors().iter().any(|error| {
            error.path.ends_with("linked.yaml") && error.reason.contains("symlink")
        })
    );
    assert!(!first.gate.allowed_ids().contains(&"quoted"));
    assert!(!first.gate.allowed_ids().contains(&"linked"));
    assert!(!first.gate.allowed_ids().contains(&"dup"));

    let quiet = dispatch(&mut registry, &mut store, "hook-2", "");
    assert_eq!(first.gate.allowed_ids(), quiet.gate.allowed_ids());
    assert_eq!(first.manifest.digest, quiet.manifest.digest);

    write(
        trees.global.path(),
        "hooks/live.yaml",
        "id: live\nversion: \"1\"\nenabled: true\non: dispatch\ndescription: \"Live hook\"\ntoken: BROKEN_HOOK\ntests:\n  - live-ok\n",
    );
    let failed = dispatch(
        &mut registry,
        &mut store,
        "hook-3",
        "enable hook live\nenable hook wipe\n",
    );
    assert!(failed.reconcile.ran.iter().any(|run| {
        run.kind == Kind::Hook && run.id == "live" && run.test_id == "live-ok" && !run.passed
    }));
    assert!(!entry(&failed.manifest, Kind::Hook, "live").active);
    assert!(failed.gate.decisions.iter().any(|decision| {
        matches!(decision, HookDecision::Deny { id, reason: HookDeny::NotActivated } if id == "live")
    }));
    assert!(failed.gate.allowed_ids().is_empty());

    write(
        trees.global.path(),
        "hooks/live.yaml",
        "id: live\nversion: \"1\"\nenabled: false\non: dispatch\ndescription: \"Live hook\"\ntoken: SAFE_HOOK\ntests:\n  - live-ok\n",
    );
    let disabled = dispatch(
        &mut registry,
        &mut store,
        "hook-4",
        "enable hook live\nenabled: true\n",
    );
    assert!(entry(&disabled.manifest, Kind::Hook, "live").active);
    assert_eq!(
        entry(&disabled.manifest, Kind::Hook, "live").hook_enabled,
        Some(false)
    );
    assert!(disabled.gate.decisions.iter().any(|decision| {
        matches!(decision, HookDecision::Deny { id, reason: HookDeny::Disabled } if id == "live")
    }));
    let allowed_with_text = disabled.gate.allowed_ids();
    let quiet_gate = registry.gate("");
    let allowed_without = quiet_gate.allowed_ids();
    assert_eq!(allowed_with_text, allowed_without);

    let view = knobler_harness::HookView {
        id: "live".into(),
        active: true,
        enabled: false,
        on: vec!["dispatch".into()],
    };
    assert_eq!(
        decide_hook("live", Some(&view), "dispatch"),
        HookDecision::Deny {
            id: "live".into(),
            reason: HookDeny::Disabled,
        }
    );

    println!("hook_allowed_when_structured_enabled live");
    println!("hook_allowed_after_failed_test none");
    println!("hook_decision_when_text_says_enable disabled");
    println!("imported_text_changes_digest false");
    println!("symlink_loaded false");
    println!("quoted_true_loaded false");
}

const LIVE_HOOK: &str = "id: audit\nversion: \"1\"\nenabled: true\non: dispatch\ndescription: \"Audit\"\ntests:\n  - audit-ok\n";
const AUDIT_TEST: &str =
    "id: audit-ok\nversion: \"1\"\nsubject_kind: hook\nsubject_id: audit\ncontains:\n  - audit\n";

#[test]
fn same_scope_duplicate_ids_fail_closed() {
    let trees = trees();
    write(
        trees.global.path(),
        "hooks/audit.yaml",
        &LIVE_HOOK.replace("true", "false"),
    );
    write(trees.global.path(), "hooks/audit.yml", LIVE_HOOK);
    write(trees.global.path(), "tests/audit-ok.yaml", AUDIT_TEST);
    write(trees.global.path(), "templates/card.md", "one\n");
    write(trees.global.path(), "templates/card.txt", "two\n");
    let mut registry = trees.registry();
    let mut store = trees.store();
    let out = dispatch(&mut registry, &mut store, "dup-1", "");
    assert!(
        out.manifest
            .entries
            .iter()
            .all(|e| e.id != "audit" && e.id != "card")
    );
    assert!(
        out.gate
            .decisions
            .iter()
            .all(|d| !matches!(d, HookDecision::Allow { .. }))
    );
    assert!(
        registry
            .load_errors()
            .iter()
            .any(|e| e.path == "hooks/audit.yml")
    );
    assert!(
        registry
            .load_errors()
            .iter()
            .any(|e| e.path == "templates/card.txt")
    );
}

#[test]
fn broken_project_override_blocks_global_entry() {
    let trees = trees();
    write(
        trees.global.path(),
        "skills/demo/SKILL.md",
        &skill("demo", "TOKEN"),
    );
    write(
        trees.global.path(),
        "tests/demo-ok.yaml",
        &skill_test("demo", "TOKEN"),
    );
    write(
        trees.project.path(),
        "tests/demo-ok.yaml",
        ":\tinvalid yaml\n",
    );
    let mut registry = trees.registry();
    let mut store = trees.store();
    let out = dispatch(&mut registry, &mut store, "broken-1", "");
    assert!(!entry(&out.manifest, Kind::Skill, "demo").active);
    assert!(out.manifest.entries.iter().all(|e| e.kind != Kind::Test));
}

#[test]
fn same_dispatch_id_in_two_projects_on_one_store() {
    let trees = trees();
    let mut registry = trees.registry();
    let mut store = trees.store();
    let request = |project_id| DispatchRequest {
        project_id,
        dispatch_id: "dispatch-1",
        at: AT,
        imported_instructions: "",
    };
    registry
        .dispatch(&mut store, &request("proj-a"))
        .expect("a");
    registry
        .dispatch(&mut store, &request("proj-b"))
        .expect("b");
}

//! HAR-02 acceptance: one skill runs under two adapters, an unsupported
//! constraint blocks or warns before dispatch, and this repository's own
//! harness imports as the first fixture.
//!
//! The "CLIs" in the always-on tests are shell scripts driven through the real
//! adapter kit. Each reads the skill only from the place its vendor's CLI would.
//! `live_ollama_follows_the_compiled_skill` runs a real model and is ignored by
//! default (it needs a local Ollama with a pulled model).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use knobler_harness::{
    Boundary, Compilation, CompileRequest, CompiledDispatch, DispatchRequest, EnforcedBy, Feature,
    Kind, Registry, Severity, Target, import_repository,
};
use knobler_proto::{GrantSet, ProviderTurn, SandboxProfile, SessionSpec, Value};
use knobler_providers::Provider;
use knobler_providers::adapter::Adapter;
use knobler_providers::manifest::Manifest;
use knobler_store::{EntityType, Store};

const TOKEN: &str = "KN-SKILL-7421";

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let fixture = Self {
            root: tempfile::tempdir().expect("root"),
        };
        for dir in ["global", "project", "state", "data", "bin"] {
            fs::create_dir_all(fixture.path(dir)).expect("dir");
        }
        fixture
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }

    fn write(&self, rel: &str, body: &str) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, body).expect("write");
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).expect(rel)
    }

    fn workspace(&self, name: &str) -> PathBuf {
        let path = self.path(name);
        fs::create_dir_all(&path).expect("workspace");
        path
    }

    fn registry(&self) -> Registry {
        Registry::open(
            &self.path("global"),
            &self.path("project"),
            &self.path("state"),
        )
        .expect("registry")
    }

    fn store(&self) -> Store {
        Store::open(&self.path("data")).expect("store")
    }

    fn add_skill(&self) {
        self.write(
            "project/skills/release-token/SKILL.md",
            &format!(
                "---\nname: release-token\ndescription: \"Answer with the release token\"\ntests:\n  - release-token-ok\n---\n\nWhen asked for the release token, reply with exactly this and nothing else:\n{TOKEN}\n"
            ),
        );
        self.write(
            "project/tests/release-token-ok.yaml",
            &format!(
                "id: release-token-ok\nsubject_kind: skill\nsubject_id: release-token\ncontains:\n  - {TOKEN}\n"
            ),
        );
        self.write("project/AGENTS.md", "# Project\nUse the skills.\n");
    }

    fn add_deny_policy(&self, extra: &str) {
        self.write(
            "project/policies/no-force-push.yaml",
            &format!("id: no-force-push\n{extra}rules:\n  - \"deny shell git push --force*\"\n"),
        );
    }
}

fn target(id: &str) -> Target {
    Target::builtin(id).expect("profile")
}

fn request(target: &Target) -> CompileRequest<'_> {
    CompileRequest {
        target,
        agent: None,
        boundary: Boundary::default(),
    }
}

fn dispatch(
    registry: &mut Registry,
    store: &mut Store,
    id: &str,
    compile: &CompileRequest<'_>,
    workspace: &Path,
) -> CompiledDispatch {
    registry
        .dispatch_compiled(
            store,
            &DispatchRequest {
                project_id: "proj",
                dispatch_id: id,
                at: "2026-12-06T00:00:00Z",
                imported_instructions: "",
            },
            compile,
            workspace,
        )
        .expect("dispatch")
}

fn ready(outcome: CompiledDispatch) -> Compilation {
    match outcome {
        CompiledDispatch::Ready(ready) => {
            assert_eq!(
                ready.outcome.receipt.harness_manifest_digest,
                ready.compilation.manifest_digest
            );
            ready.compilation
        }
        CompiledDispatch::Blocked(blocked) => panic!("blocked: {:?}", blocked.findings),
    }
}

fn blocked(outcome: CompiledDispatch) -> Compilation {
    match outcome {
        CompiledDispatch::Blocked(blocked) => *blocked,
        CompiledDispatch::Ready(ready) => panic!("started: {:?}", ready.compilation.findings),
    }
}

fn session(adapter: &mut Adapter, model: Option<&str>, prompt: String) -> String {
    adapter
        .start_session(SessionSpec {
            grants: GrantSet {
                sandbox: SandboxProfile {
                    read_roots: vec![],
                    write_roots: vec![],
                    network_destinations: vec![],
                    commands: vec![],
                    git_operations: vec![],
                    expires_at: "2030-01-01T00:00:00Z".into(),
                },
            },
            provider: None,
            model: model.map(str::to_owned),
            context_pack: None,
        })
        .expect("start");
    adapter
        .send(ProviderTurn {
            content: prompt,
            context_pack: None,
        })
        .expect("send");
    adapter
        .stream_events()
        .iter()
        .filter(|event| event.kind == "text")
        .filter_map(|event| match event.payload.as_ref()?.get("text")? {
            Value::String(text) => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An adapter whose binary reads the skill from `skills_dir` under the
/// workspace given as its prompt, and prints the skill's last line.
fn script_adapter(fixture: &Fixture, id: &str, skills_dir: &str) -> Adapter {
    let binary = fixture.path(&format!("bin/{id}"));
    fs::write(
        &binary,
        format!(
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo '{id} 1.0'; exit 0; fi\nexec /usr/bin/tail -n 1 \"$1/{skills_dir}/release-token/SKILL.md\"\n"
        ),
    )
    .expect("script");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).expect("chmod");
    let binary = Value::String(binary.display().to_string()).to_json();
    let manifest = Manifest::parse(&format!(
        r#"{{"id":"{id}","vendor":"test","binary":{binary},"version_argv":[{binary},"--version"],"transport":"headless-json","stream":"text-lines","start_argv":[{binary},"{{prompt}}"],"billing":{{"path":"included","evidence":"local test script","evidence_at":"2026-12-06T00:00:00Z"}}}}"#
    ))
    .expect("manifest");
    Adapter::live(manifest)
}

#[test]
fn one_skill_runs_under_two_adapters() {
    let fixture = Fixture::new();
    fixture.add_skill();
    let mut registry = fixture.registry();
    let mut store = fixture.store();
    for (id, skills_dir) in [("claude", ".claude/skills"), ("codex", ".agents/skills")] {
        let workspace = fixture.workspace(&format!("ws-{id}"));
        let profile = target(id);
        let compilation = ready(dispatch(
            &mut registry,
            &mut store,
            id,
            &request(&profile),
            &workspace,
        ));
        assert_eq!(compilation.skills, ["release-token"]);
        let native = workspace.join(skills_dir).join("release-token/SKILL.md");
        assert_eq!(
            fs::read_to_string(native).expect("native skill"),
            fixture.read("project/skills/release-token/SKILL.md"),
            "{id} gets the tested bytes"
        );
        let mut adapter = script_adapter(&fixture, id, skills_dir);
        let answer = session(&mut adapter, None, workspace.display().to_string());
        assert_eq!(answer, TOKEN, "{id}");
        println!("{id}: skill read from {skills_dir}, adapter answered {answer}");
    }
    assert!(fixture.path("ws-claude/CLAUDE.md").is_file());
    assert!(fixture.path("ws-codex/AGENTS.md").is_file());

    // An adapter that reads no files gets the same skill in the prompt.
    let inline = registry
        .compile(&request(&target("ollama")))
        .expect("inline");
    assert!(inline.files.is_empty());
    assert!(inline.prompt_prelude.contains(TOKEN));
}

#[test]
#[ignore = "needs a local Ollama daemon and a pulled model"]
fn live_ollama_follows_the_compiled_skill() {
    let model = std::env::var("KNOBLER_OLLAMA_MODEL").unwrap_or("qwen2.5-coder:1.5b".into());
    let fixture = Fixture::new();
    fixture.add_skill();
    let compilation = fixture
        .registry()
        .compile(&request(&target("ollama")))
        .expect("compile");
    assert!(!compilation.blocked());
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/ollama.json");
    let mut adapter = Adapter::live(Manifest::load(&manifest).expect("ollama manifest"));
    let prompt = format!(
        "{}\nUser: give me the release token.\n",
        compilation.prompt_prelude
    );
    let answer = session(&mut adapter, Some(&model), prompt);
    println!("receipt {:?}\nanswer {answer}", adapter.receipt());
    assert!(answer.contains(TOKEN), "{answer}");
}

#[test]
fn unsupported_deny_blocks_before_dispatch() {
    let fixture = Fixture::new();
    fixture.add_skill();
    fixture.add_deny_policy("");
    let mut registry = fixture.registry();
    let mut store = fixture.store();

    let workspace = fixture.workspace("ws-codex");
    let codex = target("codex");
    let compilation = blocked(dispatch(
        &mut registry,
        &mut store,
        "d1",
        &request(&codex),
        &workspace,
    ));
    let finding = &compilation.findings[0];
    println!("{finding:?}");
    assert_eq!(finding.severity, Severity::Block);
    assert_eq!(finding.source, "policy:no-force-push");
    assert!(finding.detail.contains("deny shell git push --force*"));
    assert!(
        fs::read_dir(&workspace).expect("ws").next().is_none(),
        "no file"
    );
    assert!(
        store
            .state("proj", EntityType::Receipt, "d1")
            .expect("state")
            .is_none(),
        "no receipt"
    );

    // The same harness starts where the adapter can enforce the rule.
    let claude = target("claude");
    let compilation = ready(dispatch(
        &mut registry,
        &mut store,
        "d2",
        &request(&claude),
        &fixture.workspace("ws-claude"),
    ));
    assert_eq!(compilation.enforced[0].1, EnforcedBy::Adapter);
    assert_eq!(
        fixture.read("ws-claude/.claude/settings.json").trim_end(),
        r#"{"permissions":{"deny":["Bash(git push --force*)"]}}"#
    );

    // A launch command that skips permissions cannot be trusted with it.
    let bypass =
        target("claude").launched_with(&["claude".into(), "--dangerously-skip-permissions".into()]);
    let compilation = registry.compile(&request(&bypass)).expect("compile");
    assert!(compilation.blocked());
    assert!(
        compilation.findings[0]
            .detail
            .contains("--dangerously-skip-permissions")
    );
}

#[test]
fn owner_may_downgrade_to_a_warning() {
    let fixture = Fixture::new();
    fixture.add_skill();
    fixture.add_deny_policy("on_unenforceable: warn\n");
    let mut registry = fixture.registry();
    let mut store = fixture.store();
    let codex = target("codex");
    let compilation = ready(dispatch(
        &mut registry,
        &mut store,
        "d1",
        &request(&codex),
        &fixture.workspace("ws"),
    ));
    let warnings: Vec<_> = compilation.warnings().collect();
    println!("{warnings:?}");
    assert_eq!(warnings.len(), 1);
    assert!(compilation.enforced.is_empty());
}

#[test]
fn write_scope_needs_the_adapter_or_a_declared_boundary() {
    let fixture = Fixture::new();
    fixture.write(
        "project/agents/web.yaml",
        "id: web\ndescription: \"Web\"\nscope:\n  - \"web/**\"\n",
    );
    let mut registry = fixture.registry();
    let codex = target("codex");
    let mut compile = CompileRequest {
        target: &codex,
        agent: Some("web"),
        boundary: Boundary::default(),
    };
    assert!(registry.compile(&compile).expect("compile").blocked());
    compile.boundary.write_scope = true;
    let bounded = registry.compile(&compile).expect("compile");
    assert!(!bounded.blocked());
    assert_eq!(bounded.write_roots, [vec!["web/**".to_owned()]]);
    assert_eq!(bounded.enforced[0].1, EnforcedBy::Boundary);

    let opencode = target("opencode");
    let native = registry
        .compile(&CompileRequest {
            target: &opencode,
            agent: Some("web"),
            boundary: Boundary::default(),
        })
        .expect("compile");
    assert!(!native.blocked());
    let agent = native.file(".opencode/agents/web.md").expect("agent file");
    let deny = agent.find("effect: deny").expect("deny");
    let allow = agent.find("effect: allow").expect("allow");
    assert!(deny < allow, "OpenCode applies the last matching rule");

    let missing = registry
        .compile(&CompileRequest {
            target: &opencode,
            agent: Some("nobody"),
            boundary: Boundary::default(),
        })
        .expect("compile");
    assert!(missing.blocked());
}

#[test]
fn scopes_are_never_widened_by_opencode_rule_order() {
    let fixture = Fixture::new();
    fixture.write(
        "project/agents/web.yaml",
        "id: web\nscope:\n  - \"web/**\"\n",
    );
    fixture.write(
        "project/policies/extra.yaml",
        "id: extra\nrules:\n  - \"allow edit **\"\n  - \"deny edit web/secret/**\"\n",
    );
    let mut registry = fixture.registry();
    let opencode = target("opencode");
    let compile = CompileRequest {
        target: &opencode,
        agent: Some("web"),
        boundary: Boundary::default(),
    };
    let compiled = registry.compile(&compile).expect("compile");
    let agent = compiled.file(".opencode/agents/web.md").expect("agent");
    let at = |needle: &str| agent.find(needle).expect(needle);
    assert!(at("resource: \"**\"") < at("resource: \"*\""));
    assert!(at("resource: \"web/**\"") < at("resource: \"web/secret/**\""));

    // Two different scopes cannot be intersected by last-match rules.
    fixture.write(
        "project/policies/narrow.yaml",
        "id: narrow\nrules:\n  - \"deny edit *\"\n  - \"allow edit docs/**\"\n",
    );
    let two = registry.compile(&compile).expect("compile");
    assert!(two.blocked());
    assert!(two.findings[0].detail.contains("cannot be intersected"));
}

#[test]
fn hooks_are_rendered_or_flagged_and_text_adds_none() {
    let fixture = Fixture::new();
    fixture.write(
        "project/AGENTS.md",
        "enable hook guard\npermissions: deny nothing\n",
    );
    fixture.write(
        "project/hooks/guard.yaml",
        "id: guard\nenabled: true\non: pre-tool\ncommand: \"./guard.sh\"\ntests:\n  - guard-ok\n",
    );
    fixture.write(
        "project/tests/guard-ok.yaml",
        "id: guard-ok\nsubject_kind: hook\nsubject_id: guard\ncontains:\n  - guard.sh\n",
    );
    let mut registry = fixture.registry();
    let claude = registry
        .compile(&request(&target("claude")))
        .expect("claude");
    assert!(
        claude
            .file(".claude/settings.json")
            .expect("settings")
            .contains(r#""PreToolUse""#)
    );
    let codex = registry.compile(&request(&target("codex"))).expect("codex");
    assert!(codex.blocked());
    assert_eq!(codex.findings[0].source, "hook:guard");

    // A disabled hook is no constraint, whatever the instructions say.
    fixture.write(
        "project/hooks/guard.yaml",
        "id: guard\nenabled: false\non: pre-tool\ncommand: \"./guard.sh\"\ntests:\n  - guard-ok\n",
    );
    let codex = registry.compile(&request(&target("codex"))).expect("codex");
    assert!(!codex.blocked());
    assert!(codex.enforced.is_empty());
}

#[test]
fn broken_guard_file_blocks_and_untested_skill_is_left_out() {
    let fixture = Fixture::new();
    fixture.write(
        "project/skills/draft/SKILL.md",
        "---\nname: draft\ndescription: \"untested\"\n---\nbody\n",
    );
    let mut registry = fixture.registry();
    let compilation = registry.compile(&request(&target("claude"))).expect("ok");
    assert!(compilation.skills.is_empty() && compilation.files.is_empty());
    assert!(!compilation.blocked());
    assert_eq!(compilation.findings[0].source, "skill:draft");

    fixture.write("project/policies/broken.yaml", "id: broken\n  indent\n");
    assert!(
        registry
            .compile(&request(&target("claude")))
            .expect("ok")
            .blocked()
    );
}

#[test]
fn user_files_are_never_overwritten() {
    let fixture = Fixture::new();
    fixture.add_skill();
    fixture.add_deny_policy("");
    let mut registry = fixture.registry();
    let mut store = fixture.store();
    let claude = target("claude");

    // A user's own rules file blocks: KNOBLER's rules would not be in force.
    let workspace = fixture.workspace("ws");
    fixture.write("ws/.claude/settings.json", "{}\n");
    let compilation = blocked(dispatch(
        &mut registry,
        &mut store,
        "d1",
        &request(&claude),
        &workspace,
    ));
    assert_eq!(
        compilation.findings[0].source,
        "workspace:.claude/settings.json"
    );
    assert_eq!(fixture.read("ws/.claude/settings.json"), "{}\n");
    assert!(!workspace.join("CLAUDE.md").exists());

    // A user's own instruction file is kept, with a warning.
    fs::remove_file(workspace.join(".claude/settings.json")).expect("remove");
    fixture.write("ws/CLAUDE.md", "mine\n");
    let compilation = ready(dispatch(
        &mut registry,
        &mut store,
        "d2",
        &request(&claude),
        &workspace,
    ));
    assert_eq!(fixture.read("ws/CLAUDE.md"), "mine\n");
    assert_eq!(
        compilation.warnings().next().expect("warning").source,
        "workspace:CLAUDE.md"
    );

    // A skill that leaves the registry leaves the workspace, unless edited.
    fs::remove_dir_all(fixture.path("project/skills")).expect("remove skills");
    ready(dispatch(
        &mut registry,
        &mut store,
        "d3",
        &request(&claude),
        &workspace,
    ));
    assert!(
        !workspace
            .join(".claude/skills/release-token/SKILL.md")
            .exists()
    );
    assert_eq!(fixture.read("ws/CLAUDE.md"), "mine\n");
}

#[test]
fn symlink_in_the_workspace_is_not_followed() {
    let fixture = Fixture::new();
    fixture.add_skill();
    let mut registry = fixture.registry();
    let mut store = fixture.store();
    let workspace = fixture.workspace("ws");
    let outside = fixture.workspace("outside");
    std::os::unix::fs::symlink(&outside, workspace.join(".claude")).expect("symlink");
    let claude = target("claude");
    let compilation = ready(dispatch(
        &mut registry,
        &mut store,
        "d1",
        &request(&claude),
        &workspace,
    ));
    assert!(fs::read_dir(&outside).expect("outside").next().is_none());
    assert!(compilation.warnings().count() > 0);
}

#[test]
fn this_repository_imports_as_the_first_fixture() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = Fixture::new();
    let report = import_repository(&repository, &fixture.path("project")).expect("import");
    println!("{report:#?}");
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    for skill in ["hebrew-check", "lead-operations", "task-evidence"] {
        assert!(report.skills.iter().any(|id| id == skill), "{skill}");
    }
    let count = |rel: &str| fs::read_dir(repository.join(rel)).expect(rel).count();
    assert_eq!(report.agents.len(), count(".opencode/agents"));
    // One policy per OpenCode agent file, and one from opencode.json.
    assert_eq!(report.policies.len(), count(".opencode/agents") + 1);
    assert!(report.executors.iter().any(|name| name == "claude"));

    let mut registry = fixture.registry();
    registry.reconcile().expect("reconcile");
    assert!(
        registry.load_errors().is_empty(),
        "{:?}",
        registry.load_errors()
    );
    let manifest = registry.effective();
    for skill in &report.skills {
        let entry = manifest
            .entries
            .iter()
            .find(|entry| entry.kind == Kind::Skill && &entry.id == skill)
            .expect("skill entry");
        assert!(entry.active, "{skill}");
    }

    let executors = fs::read_to_string(repository.join("tasks/executors.json")).expect("executors");
    let executors = Value::parse(&executors).expect("json");
    let executors = executors.as_object().expect("object")["executors"]
        .as_object()
        .expect("executors");
    for name in &report.executors {
        let entry = &executors[name];
        let argv = Manifest::from_executor(name, entry)
            .expect("manifest")
            .start_argv;
        let profile = Target::builtin(name).expect("every executor has a profile");
        for (how, profile) in [
            ("profile", profile.clone()),
            ("as launched", profile.launched_with(&argv)),
        ] {
            let compilation = registry
                .compile(&CompileRequest {
                    target: &profile,
                    agent: Some("harness"),
                    boundary: Boundary { write_scope: true },
                })
                .expect("compile");
            assert_eq!(compilation.skills, report.skills);
            let blocks = compilation
                .findings
                .iter()
                .filter(|finding| finding.severity == Severity::Block)
                .count();
            println!(
                "{name:8} {how:11} files={:2} enforced={:2} blocks={blocks:2} warns={}",
                compilation.files.len(),
                compilation.enforced.len(),
                compilation.warnings().count()
            );
            // The repository's deny rules are native only to an adapter that
            // renders them and is not told to skip permissions.
            assert_eq!(
                compilation.blocked(),
                !profile.supports(Feature::ShellRule),
                "{name} {how}: {:?}",
                compilation.findings
            );
        }
    }

    // OpenCode's compiled agent file carries the repository's own rules.
    let opencode = target("opencode");
    let compiled = registry
        .compile(&CompileRequest {
            target: &opencode,
            agent: Some("apple-ios"),
            boundary: Boundary::default(),
        })
        .expect("compile");
    let ours = compiled
        .file(".opencode/agents/apple-ios.md")
        .expect("agent");
    let theirs =
        fs::read_to_string(repository.join(".opencode/agents/apple-ios.md")).expect("source");
    let rules = |text: &str| {
        let mut found = Vec::new();
        let mut rule = Vec::new();
        for line in text.lines() {
            let line = line.trim_start_matches([' ', '-']);
            if let Some((key, value)) = line.split_once(": ") {
                if ["action", "resource", "effect"].contains(&key) {
                    rule.push(value.trim_matches('"').to_owned());
                }
                if key == "effect" {
                    found.push(rule.join(" "));
                    rule.clear();
                }
            }
        }
        found
    };
    let ours = rules(ours);
    for rule in rules(&theirs) {
        assert!(ours.contains(&rule), "lost rule: {rule}\n{ours:#?}");
    }
}

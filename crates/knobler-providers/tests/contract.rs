use std::path::{Path, PathBuf};

use knobler_proto::{BillingPath, ErrorKind, ProviderEvent, Value};
use knobler_provider_sim::{Scenario, SimProvider};
use knobler_providers::Provider;
use knobler_providers::adapter::Adapter;
use knobler_providers::contract::{self, Check, passed};
use knobler_providers::manifest::Manifest;
use knobler_providers::policy::{self, QuotaDecision};
use knobler_providers::recording::Recording;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest(name: &str) -> Manifest {
    Manifest::load(&root().join("adapters").join(format!("{name}.json"))).unwrap()
}

fn recording(name: &str) -> Recording {
    Recording::load(&root().join("adapters/recordings").join(name)).unwrap()
}

fn replay_suite(m: &Manifest, r: &Recording) -> Vec<Check> {
    let (m, r) = (m.clone(), r.clone());
    let (prompt, model) = (r.prompt.clone(), r.model.clone());
    contract::run(
        &mut || Box::new(Adapter::replay(m.clone(), r.clone())),
        &prompt,
        model.as_deref(),
    )
}

fn failing(checks: &[Check]) -> Vec<&'static str> {
    checks.iter().filter(|c| !c.ok).map(|c| c.name).collect()
}

#[test]
fn both_adapters_pass_from_recordings() {
    let ollama = replay_suite(&manifest("ollama"), &recording("ollama.jsonl"));
    assert!(passed(&ollama), "{:?}", failing(&ollama));
    let codex = replay_suite(&manifest("codex"), &recording("codex.synthetic.jsonl"));
    assert!(passed(&codex), "{:?}", failing(&codex));
}

#[test]
fn synthetic_fixture_is_labelled_and_codex_is_unverified_live() {
    assert_eq!(recording("codex.synthetic.jsonl").origin, "synthetic");
    assert_eq!(recording("ollama.jsonl").origin, "recorded");
    assert_eq!(manifest("codex").live, "unverified");
    assert_eq!(manifest("ollama").live, "verified");
}

#[test]
fn seeded_drift_fails_the_suite() {
    let m = manifest("codex");
    let text =
        std::fs::read_to_string(root().join("adapters/recordings/codex.synthetic.jsonl")).unwrap();
    for (from, to) in [
        ("item.completed", "item.done"), // renamed event
        ("\\\"text\\\":\\\"ok\\\"", "\\\"body\\\":\\\"ok\\\""), // moved field
        ("turn.completed", "turn.finished"), // renamed terminator
    ] {
        let rec = Recording::parse(&text.replace(from, to)).unwrap();
        let checks = replay_suite(&m, &rec);
        assert!(!passed(&checks), "drift `{from}` was not detected");
        assert!(
            failing(&checks).contains(&"no_protocol_drift")
                || failing(&checks).contains(&"text_event")
        );
    }
    // Truncated JSON line.
    let rec =
        Recording::parse(&text.replace("{\\\"type\\\":\\\"turn.started\\\"}", "{\\\"type\\\":"))
            .unwrap();
    assert!(!passed(&replay_suite(&m, &rec)));
    // Text adapter: a session that fails is not a pass.
    let mut rec = recording("ollama.jsonl");
    rec.items
        .retain(|i| !matches!(i, knobler_providers::recording::Item::Line(_, _)));
    assert!(!passed(&replay_suite(&manifest("ollama"), &rec)));
}

#[test]
fn quota_is_typed_never_retried_and_pauses_or_falls_back() {
    let m = manifest("codex");
    let r = recording("codex.quota.synthetic.jsonl");
    let (mm, rr) = (m.clone(), r.clone());
    let checks = contract::run_quota(
        &mut || Box::new(Adapter::replay(mm.clone(), rr.clone())),
        "x",
    );
    assert!(passed(&checks), "{:?}", failing(&checks));

    let mut a = Adapter::replay(m.clone(), r);
    a.start_session(knobler_proto::SessionSpec {
        grants: contract::grants(),
        provider: None,
        model: Some("gpt-5".into()),
        context_pack: None,
    })
    .unwrap();
    a.send(knobler_proto::ProviderTurn {
        content: "x".into(),
        context_pack: None,
    })
    .unwrap();
    let events: Vec<ProviderEvent> = a.stream_events();
    let q = events
        .iter()
        .find(|e| e.kind == "quota_exhausted")
        .unwrap()
        .quota
        .clone()
        .unwrap();
    assert_eq!(q.window.as_deref(), Some("weekly"));

    let ollama = manifest("ollama");
    // Another eligible adapter the owner allowed: fallback. Otherwise: pause.
    assert_eq!(
        policy::on_quota(&m, &q, &[(&ollama, true)]),
        QuotaDecision::Fallback("ollama".into())
    );
    assert!(matches!(
        policy::on_quota(&m, &q, &[(&ollama, false)]),
        QuotaDecision::Pause { .. }
    ));
    // A paid path is never a fallback.
    let mut paid = ollama.clone();
    paid.id = "paid".into();
    paid.billing.path = BillingPath::Metered;
    assert!(matches!(
        policy::on_quota(&m, &q, &[(&paid, true)]),
        QuotaDecision::Pause { .. }
    ));
}

#[test]
fn paid_or_unknown_billing_blocks_dispatch() {
    for path in [BillingPath::Metered, BillingPath::Unknown] {
        let mut m = manifest("ollama");
        m.billing.path = path;
        assert_eq!(policy::dispatch_gate(&m), Err(ErrorKind::BudgetBlocked));
        let r = recording("ollama.jsonl");
        let mut a = Adapter::replay(m.clone(), r.clone());
        let spec = knobler_proto::SessionSpec {
            grants: contract::grants(),
            provider: None,
            model: None,
            context_pack: None,
        };
        assert_eq!(a.start_session(spec), Err(ErrorKind::BudgetBlocked));
        assert_eq!(a.spawn_count(), 0);
        let checks = replay_suite(&m, &r);
        assert!(passed(&checks)); // contract: gate must hold
        assert_eq!(
            checks
                .iter()
                .filter(|c| c.name == "zero_cost_gate" && c.ok)
                .count(),
            1
        );
    }
    let mut no_evidence = manifest("ollama");
    no_evidence.billing.evidence.clear();
    assert_eq!(
        policy::dispatch_gate(&no_evidence),
        Err(ErrorKind::BudgetBlocked)
    );
}

#[test]
fn executors_json_is_the_first_manifest_fixture_and_never_dispatches() {
    let text = std::fs::read_to_string(root().join("tasks/executors.json")).unwrap();
    let v = Value::parse(&text).unwrap();
    let executors = v
        .as_object()
        .unwrap()
        .get("executors")
        .unwrap()
        .as_object()
        .unwrap()
        .clone();
    assert!(executors.len() >= 5);
    let all: Vec<Manifest> = executors
        .iter()
        .map(|(k, e)| Manifest::from_executor(k, e).unwrap())
        .collect();
    assert!(
        policy::eligible(&all).is_empty(),
        "no billing evidence means no dispatch"
    );
    let claude = all.iter().find(|m| m.id == "claude").unwrap();
    assert!(claude.quota_signatures.iter().any(|s| s == "usage limit"));
    assert!(claude.credential_paths.is_empty() || !claude.credential_paths[0].is_empty());
}

#[test]
fn eligibility_and_selected_model_recorded() {
    let mut paid = manifest("codex");
    paid.id = "paid".into();
    paid.billing.path = BillingPath::Metered;
    let all = vec![manifest("ollama"), manifest("codex"), paid];
    let offered: Vec<&str> = policy::eligible(&all)
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(offered, ["ollama", "codex"]);

    let r = recording("ollama.jsonl");
    let mut a = Adapter::replay(all[0].clone(), r);
    let spec = knobler_proto::SessionSpec {
        grants: contract::grants(),
        provider: None,
        model: Some("qwen2.5-coder:1.5b".into()),
        context_pack: None,
    };
    a.start_session(spec).unwrap();
    assert_eq!(a.receipt().executor, "ollama:qwen2.5-coder:1.5b");
    assert_eq!(a.receipt().billing, "included");
}

#[test]
fn outbound_hosts_are_official_or_loopback() {
    for ok in [
        "127.0.0.1:11434",
        "localhost",
        "api.openai.com",
        "chatgpt.com:443",
        "https://api.anthropic.com/v1",
    ] {
        assert!(policy::host_allowed(ok, &[]).is_ok(), "{ok}");
    }
    for bad in [
        "openrouter.ai",
        "api.openrouter.ai",
        "evil.example.com",
        "api.openai.com.evil.com",
        "litellm.example",
    ] {
        assert!(policy::host_allowed(bad, &[]).is_err(), "{bad}");
    }
    let codex = manifest("codex");
    let seen = vec![
        "chatgpt.com".to_string(),
        "127.0.0.1".to_string(),
        "openrouter.ai".to_string(),
    ];
    assert_eq!(policy::audit_outbound(&seen, &codex), ["openrouter.ai"]);
    let router = std::fs::read_to_string(root().join("adapters/codex.json"))
        .unwrap()
        .replace("chatgpt.com", "openrouter.ai");
    assert!(Manifest::parse(&router).is_err());
}

#[test]
fn no_adapter_code_opens_credential_files() {
    let src = root().join("crates/knobler-providers/src");
    let markers = [
        "auth.json",
        ".credentials.json",
        "oauth_creds",
        ".codex/",
        ".claude/",
        ".gemini/",
        "Keychain",
        "security find-",
    ];
    let mut reads = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        if name != "policy.rs" {
            for m in markers {
                assert!(!text.contains(m), "{name} mentions {m}");
            }
        }
        if text.contains("read_to_string")
            || text.contains("File::open")
            || text.contains("fs::read(")
        {
            reads.push(name);
        }
    }
    reads.sort();
    // Only the manifest and recording loaders read files, and both call the credential guard first.
    assert_eq!(reads, ["manifest.rs", "recording.rs"]);
    for name in reads {
        assert!(
            std::fs::read_to_string(src.join(name))
                .unwrap()
                .contains("deny_credential_path")
        );
    }
    let home = Path::new("/Users/x/.codex/auth.json");
    assert!(policy::deny_credential_path(home).is_err());
    assert!(Recording::load(home).is_err());
    assert!(Manifest::load(Path::new("/Users/x/.codex/config.toml")).is_err());
    let all = vec![manifest("codex")];
    assert!(
        policy::deny_declared_credential(Path::new("/Users/x/.codex/auth.json"), &all).is_err()
    );
}

#[test]
fn recordings_are_redacted() {
    let secret = &["sk-", "proj-AbCdEf0123456789AbCdEf0123456789"].concat();
    let line = format!(
        "key {secret} mail me@example.com path /Users/alice/.ssh/x Bearer ghp_abcdefghijklmnop1234"
    );
    let red = knobler_providers::redact::redact(&line);
    for leaked in [
        secret,
        "me@example.com",
        "alice",
        "ghp_abcdefghijklmnop1234",
    ] {
        assert!(!red.contains(leaked), "{red}");
    }
    assert!(red.contains("[REDACTED]"));
    assert_eq!(knobler_providers::redact::redact("plain ok"), "plain ok");
    // A recording that still carries a secret is refused at load.
    let mut rec = recording("ollama.jsonl");
    rec.items.push(knobler_providers::recording::Item::Line(
        knobler_providers::classify::Stream::Stdout,
        secret.into(),
    ));
    assert!(rec.is_dirty());
    assert!(!rec.clone().redacted().is_dirty());
    let tmp = std::env::temp_dir().join("t13-dirty.jsonl");
    std::fs::write(&tmp, rec.to_jsonl()).unwrap();
    assert!(Recording::load(&tmp).is_err());
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn recording_roundtrip_is_stable() {
    let r = recording("codex.synthetic.jsonl");
    assert_eq!(Recording::parse(&r.to_jsonl()).unwrap(), r);
}

/// A new adapter is a manifest only, and it runs live over a stand-in binary (`sh`).
#[test]
fn new_adapter_needs_no_shared_code_change() {
    let json = r#"{
 "id": "fake", "vendor": "test", "binary": "sh", "version_argv": ["sh", "-c", "echo fake 1.0"],
 "transport": "headless-json", "stream": "json-lines",
 "start_argv": ["sh", "-c", "echo '{\"k\":\"say\",\"t\":\"hello\"}'; echo '{\"k\":\"end\"}'", "x", "{prompt}"],
 "auth_modes": ["none"],
 "billing": {"path": "included", "evidence": "test", "evidence_at": "2026-12-06T00:00:00Z"},
 "quota_signatures": ["usage limit"], "auth_signatures": [],
 "kind_field": "k", "event_map": {"say": "text", "end": "turn_done"}, "text_paths": ["t"],
 "endpoints": ["127.0.0.1"]
}"#;
    let m = Manifest::parse(json).unwrap();
    let m2 = m.clone();
    let checks = contract::run(&mut || Box::new(Adapter::live(m2.clone())), "hi", None);
    assert!(passed(&checks), "{:?}", failing(&checks));

    // Live quota: stderr signature, exit 1, exactly one process started.
    let mut q = m.clone();
    q.start_argv = [
        "sh",
        "-c",
        "echo 'Error: daily usage limit reached' >&2; exit 1",
        "x",
        "{prompt}",
    ]
    .map(String::from)
    .to_vec();
    let q2 = q.clone();
    let checks = contract::run_quota(&mut || Box::new(Adapter::live(q2.clone())), "hi");
    assert!(passed(&checks), "{:?}", failing(&checks));
}

#[test]
fn provider_secrets_are_stripped_from_child_environment() {
    let json = r#"{
 "id": "envprobe", "vendor": "test", "binary": "sh", "version_argv": ["sh", "-c", "echo v1"],
 "transport": "headless-json", "stream": "text-lines",
 "start_argv": ["sh", "-c", "echo \"[${OPENAI_API_KEY:-unset}][${ANTHROPIC_API_KEY:-unset}]\"", "x", "{prompt}"],
 "auth_modes": ["none"],
 "billing": {"path": "included", "evidence": "test", "evidence_at": "2026-12-06T00:00:00Z"}
}"#;
    let m = Manifest::parse(json).unwrap();
    if std::env::var("T13_INNER").is_err() {
        // Re-run this test with provider keys present in the parent environment.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "provider_secrets_are_stripped_from_child_environment",
                "--exact",
                "--nocapture",
            ])
            .env("T13_INNER", "1")
            .env("OPENAI_API_KEY", "must-not-reach-child")
            .env("ANTHROPIC_API_KEY", "must-not-reach-child")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mut a = Adapter::live(m);
    a.start_session(knobler_proto::SessionSpec {
        grants: contract::grants(),
        provider: None,
        model: None,
        context_pack: None,
    })
    .unwrap();
    a.send(knobler_proto::ProviderTurn {
        content: "x".into(),
        context_pack: None,
    })
    .unwrap();
    let text: Vec<String> = a
        .stream_events()
        .iter()
        .filter_map(|e| {
            e.payload.as_ref()?.get("text").and_then(|v| {
                if let Value::String(s) = v {
                    Some(s.clone())
                } else {
                    None
                }
            })
        })
        .collect();
    assert_eq!(text, ["[unset][unset]"]);
}

struct SimAdapter(SimProvider);

impl Provider for SimAdapter {
    fn capabilities(&self) -> knobler_proto::ProviderCapabilities {
        self.0.capabilities()
    }
    fn health(&self) -> knobler_proto::ProviderHealth {
        self.0.health()
    }
    fn quota_status(&self) -> knobler_proto::QuotaStatus {
        self.0.quota_status()
    }
    fn start_session(&mut self, s: knobler_proto::SessionSpec) -> Result<String, ErrorKind> {
        self.0.start_session(s)
    }
    fn send(&mut self, t: knobler_proto::ProviderTurn) -> Result<(), ErrorKind> {
        self.0.send(t)
    }
    fn stream_events(&mut self) -> Vec<ProviderEvent> {
        self.0.advance(std::time::Duration::from_secs(10));
        let mut e = self.0.stream_events();
        if !e.iter().any(|x| x.kind == "quota_exhausted") {
            e.push(ProviderEvent {
                kind: "turn_done".into(),
                payload: None,
                quota: None,
            });
        }
        e
    }
    fn cancel(&mut self) -> Result<(), ErrorKind> {
        self.0.cancel()
    }
    fn resume(&mut self, s: knobler_proto::ResumeSpec) -> Result<(), ErrorKind> {
        self.0.resume(s)
    }
    fn has_grants(&self) -> bool {
        self.0.active_grants().is_some()
    }
    fn spawn_count(&self) -> usize {
        1
    }
}

#[test]
fn the_sim_provider_is_the_reference_for_the_suite() {
    let quota = contract::run_quota(
        &mut || Box::new(SimAdapter(SimProvider::new(Scenario::QuotaExhaustion, 1))),
        "x",
    );
    assert!(passed(&quota), "{:?}", failing(&quota));
    let ok = contract::run(
        &mut || Box::new(SimAdapter(SimProvider::new(Scenario::Success, 1))),
        "x",
        None,
    );
    // The sim has no `text` after cancel etc.; the deciding checks must at least pass.
    assert!(
        !failing(&ok).contains(&"zero_cost_gate") && !failing(&ok).contains(&"start_session"),
        "{:?}",
        failing(&ok)
    );
}

fn session(model: &str) -> knobler_proto::SessionSpec {
    knobler_proto::SessionSpec {
        grants: contract::grants(),
        provider: None,
        model: Some(model.into()),
        context_pack: None,
    }
}

/// A local runtime can also front a cloud model; that is not the recorded zero-cost path.
#[test]
fn a_cloud_model_on_the_local_runtime_blocks_dispatch() {
    let m = manifest("ollama");
    assert!(m.env_strip.iter().any(|k| k == "OLLAMA_HOST"));
    for model in ["gpt-oss:120b-cloud", "glm-4.6:CLOUD"] {
        let mut a = Adapter::replay(m.clone(), recording("ollama.jsonl"));
        assert_eq!(
            a.start_session(session(model)),
            Err(ErrorKind::BudgetBlocked),
            "{model}"
        );
        assert_eq!(a.spawn_count(), 0);
        assert!(!a.has_grants());
    }
    assert!(policy::model_gate(&m, Some("qwen2.5-coder:1.5b")).is_ok());
}

#[test]
fn a_failing_version_probe_is_unhealthy_and_never_dispatches() {
    let mut m = manifest("ollama");
    m.version_argv = ["sh", "-c", "echo 'terms 255 not accepted' >&2; exit 69"]
        .map(String::from)
        .to_vec();
    let mut a = Adapter::live(m);
    assert!(!a.health().healthy);
    assert_eq!(
        a.start_session(session("x")),
        Err(ErrorKind::ProviderUnavailable)
    );
    assert_eq!(a.spawn_count(), 0);
}

/// `model_allow` is the billing boundary for a runtime that can also leave the machine.
#[test]
fn an_unlisted_model_blocks_dispatch() {
    let json = r#"{
 "id": "local", "vendor": "test", "binary": "sh",
 "version_argv": ["sh", "-c", "echo v1"],
 "transport": "headless-json", "stream": "text-lines",
 "start_argv": ["sh", "-c", "echo ok", "x", "{prompt}"],
 "auth_modes": ["none"],
 "billing": {"path": "included", "evidence": "test", "evidence_at": "2026-12-06T00:00:00Z"},
 "model_allow": ["system"], "endpoints": []
}"#;
    let m = Manifest::parse(json).unwrap();
    assert!(policy::model_gate(&m, Some("system")).is_ok());
    assert!(policy::model_gate(&m, None).is_ok());
    assert_eq!(
        policy::model_gate(&m, Some("pcc")),
        Err(ErrorKind::BudgetBlocked)
    );
    assert!(m.endpoints.is_empty());
}

/// The captured `fm` refusal (exit 69, license not accepted). It is a typed `auth_required`
/// and the contract suite does not pass, so `fm` is not a manifest on the kit.
#[test]
fn a_refused_license_is_auth_required_and_is_not_on_the_kit() {
    let json = r#"{
 "id": "apple-fm", "vendor": "Apple Foundation Models CLI", "binary": "fm",
 "version_argv": ["sw_vers", "-productVersion"],
 "transport": "headless-json", "stream": "text-lines",
 "start_argv": ["fm", "respond", "--model", "system", "--no-stream", "--text={prompt}"],
 "auth_modes": ["none"],
 "billing": {"path": "included", "evidence": "on-device, license not accepted on this Mac", "evidence_at": "2026-12-06T00:00:00Z"},
 "auth_signatures": ["have not agreed"], "model_allow": ["system"], "endpoints": []
}"#;
    let m = Manifest::parse(json).unwrap();
    let rec = Recording::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fm-unlicensed.jsonl"),
    )
    .unwrap();
    assert_eq!(rec.origin, "recorded");
    assert!(
        !passed(&replay_suite(&m, &rec)),
        "a license refusal is not a passing suite"
    );
    let mut a = Adapter::replay(m, rec);
    a.start_session(session("system")).unwrap();
    a.send(knobler_proto::ProviderTurn {
        content: "x".into(),
        context_pack: None,
    })
    .unwrap();
    let kinds: Vec<String> = a.stream_events().into_iter().map(|e| e.kind).collect();
    assert_eq!(kinds, ["auth_required"]);
    assert!(!a.health().healthy);
    assert!(!root().join("adapters/apple-fm.json").exists());
}

/// The version probe is a spawn of the official binary. It strips the same variables as the run,
/// so `OLLAMA_HOST` cannot make `ollama --version` dial a non-loopback host.
#[test]
fn version_probe_strips_declared_env_and_provider_secrets() {
    let json = r#"{
 "id": "envprobe", "vendor": "test", "binary": "sh",
 "version_argv": ["sh", "-c", "echo v1 key=${OPENAI_API_KEY:-unset} host=${OLLAMA_HOST:-unset}"],
 "transport": "headless-json", "stream": "text-lines",
 "start_argv": ["sh", "-c", "echo ok", "x", "{prompt}"],
 "auth_modes": ["none"],
 "billing": {"path": "included", "evidence": "test", "evidence_at": "2026-12-06T00:00:00Z"},
 "env_strip": ["OLLAMA_HOST"]
}"#;
    if std::env::var("T66_PROBE_INNER").is_err() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "version_probe_strips_declared_env_and_provider_secrets",
                "--exact",
                "--nocapture",
            ])
            .env("T66_PROBE_INNER", "1")
            .env("OPENAI_API_KEY", "sk-must-not-reach-probe")
            .env("OLLAMA_HOST", "http://203.0.113.10:11434")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let a = Adapter::live(Manifest::parse(json).unwrap());
    let v = a.capabilities().version;
    assert!(a.health().healthy, "{v}");
    assert!(v.contains("key=unset"), "{v}");
    assert!(v.contains("host=unset"), "{v}");
    assert!(!v.contains("203.0.113.10"), "{v}");
    assert!(!v.contains("sk-must-not-reach-probe"), "{v}");
}

/// AUT-05: a manifest is on the kit only when it can be offered. `fm` is absent until a real
/// session passes. Codex stays the T13 sandbox carve-out (`live=unverified`).
#[test]
fn the_kit_offers_no_adapter_without_a_passing_recording() {
    let dir = root().join("adapters");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    let all: Vec<Manifest> = paths.iter().map(|p| Manifest::load(p).unwrap()).collect();
    let ids: Vec<_> = all.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["codex", "ollama"]);
    let offered: Vec<_> = policy::eligible(&all)
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(offered, ["codex", "ollama"]);
    assert_eq!(manifest("ollama").live, "verified");
    assert_eq!(recording("ollama.jsonl").origin, "recorded");
    assert!(passed(&replay_suite(
        &manifest("ollama"),
        &recording("ollama.jsonl")
    )));
    assert_eq!(manifest("codex").live, "unverified");
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("t105-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn t93_f4_credential_path_guard_covers_executors_symlinks_and_ssh_without_overblocking() {
    for refused in [
        "/Users/x/.claude.json",
        "/Users/x/.CLAUDE.JSON",
        "/Users/x/.claude.json.backup",
        "/Users/x/.gemini/google_accounts.json",
        "/Users/x/.gemini/oauth_creds.json",
        "/Users/x/.cursor/cli-config.json",
        "/Users/x/.config/cursor/state.vscdb",
        "/Users/x/.ssh/id_ed25519",
        "/Users/x/.ssh/id_rsa",
        "/Users/x/.ssh/id_ecdsa",
        "/tmp/id_ed25519",
        "/Users/x/.codex/AUTH.JSON",
        "/Users/x/.codex/config.toml",
        "/Users/x/.grok/config.toml",
        "/Users/x/.local/share/opencode/auth.json",
        "/Users/x/Library/Keychains/login.keychain-db",
        "/Users/x/Library/Application Support/antigravity/User/state.vscdb",
        "/Users/x/safe/../.claude.json",
    ] {
        assert!(
            policy::deny_credential_path(Path::new(refused)).is_err(),
            "expected refusal for {refused}"
        );
    }

    // Cover every `creds` entry in tasks/executors.json (exact, nested, and uppercase).
    let text = std::fs::read_to_string(root().join("tasks/executors.json")).unwrap();
    let v = Value::parse(&text).unwrap();
    let executors = v
        .as_object()
        .unwrap()
        .get("executors")
        .unwrap()
        .as_object()
        .unwrap();
    for (name, entry) in executors {
        if let Some(Value::Array(creds)) = entry.as_object().unwrap().get("creds") {
            for item in creds {
                let Value::String(cred) = item else { continue };
                let exact = PathBuf::from("/Users/x").join(cred);
                let nested = exact.join("token.json");
                let upper = PathBuf::from("/Users/x").join(cred.to_ascii_uppercase());
                for p in [&exact, &nested, &upper] {
                    assert!(
                        policy::deny_credential_path(p).is_err(),
                        "executor {name} cred {cred} not refused at {}",
                        p.display()
                    );
                }
            }
        }
    }

    // Unrelated config.toml and keychain docs must not be over-blocked.
    for allowed in [
        "/Users/x/proj/config.toml",
        "/Users/x/proj/keychain_guide.md",
        "/Users/x/proj/adapters/codex.json",
    ] {
        assert!(
            policy::deny_credential_path(Path::new(allowed)).is_ok(),
            "unexpectedly refused {allowed}"
        );
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let tmp = TempDir::new("f4-symlinks");
        let base = tmp.path();
        std::fs::create_dir_all(base.join(".codex")).unwrap();
        std::fs::write(base.join(".codex/auth.json"), "{}").unwrap();
        std::fs::create_dir_all(base.join(".gemini")).unwrap();
        std::fs::write(base.join(".gemini/google_accounts.json"), "{}").unwrap();
        std::fs::create_dir_all(base.join("proj")).unwrap();
        std::fs::write(base.join("proj/config.toml"), "ok = true\n").unwrap();

        let abs_link = base.join("innocent.json");
        symlink(base.join(".codex/auth.json"), &abs_link).unwrap();
        assert!(policy::deny_credential_path(&abs_link).is_err());
        assert!(Manifest::load(&abs_link).is_err());
        assert!(Recording::load(&abs_link).is_err());

        let rel_link = base.join("rel_link.json");
        symlink(".codex/auth.json", &rel_link).unwrap();
        assert!(policy::deny_credential_path(&rel_link).is_err());

        let dangling_link = base.join("dangling.json");
        symlink("/Users/x/.claude.json", &dangling_link).unwrap();
        assert!(policy::deny_credential_path(&dangling_link).is_err());

        let dir_link = base.join("dir_link");
        symlink(base.join(".gemini"), &dir_link).unwrap();
        assert!(policy::deny_credential_path(&dir_link.join("google_accounts.json")).is_err());

        let loop_a = base.join("loop_a");
        let loop_b = base.join("loop_b");
        symlink(&loop_b, &loop_a).unwrap();
        symlink(&loop_a, &loop_b).unwrap();
        assert!(policy::deny_credential_path(&loop_a).is_err());

        let ok_link = base.join("ok_link.toml");
        symlink(base.join("proj/config.toml"), &ok_link).unwrap();
        assert!(policy::deny_credential_path(&ok_link).is_ok());
    }
}

#[test]
fn t93_f4b_deny_declared_credential_is_case_insensitive_and_resolves_symlinks() {
    let mut claude_manifest = manifest("codex");
    claude_manifest.id = "claude".into();
    claude_manifest.credential_paths = vec![".claude.json".into()];
    assert!(
        policy::deny_declared_credential(
            Path::new("/Users/x/.claude.json"),
            std::slice::from_ref(&claude_manifest)
        )
        .is_err()
    );
    assert!(
        policy::deny_declared_credential(
            Path::new("/Users/x/.CLAUDE.JSON"),
            std::slice::from_ref(&claude_manifest)
        )
        .is_err()
    );

    let mut custom = manifest("codex");
    custom.id = "custom".into();
    custom.credential_paths = vec![".custom-vendor/token.bin".into(), ".custom-dir".into()];
    for refused in [
        "/Users/x/.custom-vendor/token.bin",
        "/Users/x/.CUSTOM-VENDOR/TOKEN.BIN",
        "/Users/x/.CUSTOM-DIR/sub/file",
    ] {
        assert!(
            policy::deny_declared_credential(Path::new(refused), std::slice::from_ref(&custom))
                .is_err(),
            "expected declared credential refusal for {refused}"
        );
    }
    for allowed in ["/Users/x/proj/other.bin", "/Users/x/not.custom-dir"] {
        assert!(
            policy::deny_declared_credential(Path::new(allowed), std::slice::from_ref(&custom))
                .is_ok(),
            "unexpectedly refused {allowed}"
        );
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let tmp = TempDir::new("f4b-symlink");
        let base = tmp.path();
        std::fs::create_dir_all(base.join(".custom-vendor")).unwrap();
        std::fs::write(base.join(".custom-vendor/token.bin"), "secret").unwrap();
        let link = base.join("harmless.txt");
        symlink(base.join(".custom-vendor/token.bin"), &link).unwrap();
        assert!(policy::deny_declared_credential(&link, &[custom]).is_err());
    }
}

#[test]
fn t93_f5_and_f5b_strict_url_host_parsing_and_case_insensitive_audit_outbound() {
    for bypass in [
        // Exact T93 Probe 4a & §5 item 6 bypass reproductions
        "https://claude.ai:x@evil.com/p",
        "https://evil.com?x=.claude.ai/",
        "evil.com#.claude.ai",
        "https://evil.com/://claude.ai",
        "https://evil.com/://localhost",
        "http://[claude.ai]@evil.com",
        "http://[localhost]@evil.com",
        "claude.ai@evil.com",
        "evilclaude.ai",
        "api.openai.com.evil.com",
        // Additional adversarial URL and port cases
        "http://[claude.ai]",
        "http://[localhost]",
        "https://user:pass@api.openai.com/v1",
        "https://claude.ai/://evil.com",
        r"https://claude.ai\@evil.com",
        "https://.claude.ai",
        "file://localhost/etc/passwd",
        "claude.ai#evil.com",
        "claude.ai?x=evil.com",
        "https://api.openai.com:0/v1",
        "https://api.openai.com:99999/v1",
        "https://api.openai.com:+443/v1",
        "",
        "api.openai.com\n",
    ] {
        assert!(
            policy::host_allowed(bypass, &[]).is_err(),
            "host_allowed unexpectedly accepted {bypass:?}"
        );
        assert!(
            !policy::is_loopback(bypass),
            "is_loopback unexpectedly accepted {bypass:?}"
        );
    }

    for valid_loopback in [
        "127.0.0.1:11434",
        "localhost",
        "LOCALHOST:8080",
        "[::1]:11434",
        "::1",
        "http://[::1]:11434/api",
    ] {
        assert!(policy::is_loopback(valid_loopback), "{valid_loopback}");
        assert!(
            policy::host_allowed(valid_loopback, &[]).is_ok(),
            "{valid_loopback}"
        );
    }

    for valid_official in [
        "api.openai.com",
        "API.OPENAI.COM",
        "chatgpt.com:443",
        "https://api.anthropic.com/v1",
        "HTTPS://API.OPENAI.COM:443/v1",
        "https://sub.api.openai.com/v1",
    ] {
        assert!(!policy::is_loopback(valid_official), "{valid_official}");
        assert!(
            policy::host_allowed(valid_official, &[]).is_ok(),
            "{valid_official}"
        );
    }

    // F5b: audit_outbound compares hosts case-insensitively.
    let codex = manifest("codex");
    assert!(
        policy::audit_outbound(&["API.OPENAI.COM".into()], &codex).is_empty(),
        "uppercase official host was falsely flagged"
    );
    assert!(
        policy::audit_outbound(
            &[
                "HTTPS://API.OPENAI.COM:443/v1".into(),
                "CHATGPT.COM".into(),
                "[::1]:11434".into(),
            ],
            &codex
        )
        .is_empty()
    );
    assert_eq!(
        policy::audit_outbound(
            &[
                "API.OPENAI.COM".into(),
                "https://claude.ai:x@evil.com/p".into(),
                "http://[localhost]@evil.com".into(),
            ],
            &codex
        ),
        vec![
            "https://claude.ai:x@evil.com/p",
            "http://[localhost]@evil.com"
        ]
    );
}

#[test]
fn t93_f3b_deny_credential_covers_aws_npmrc_docker_and_hardlinks() {
    for refused in [
        "/Users/owner/.aws/credentials",
        "/Users/owner/.aws/config",
        "/Users/owner/.npmrc",
        "/Users/owner/.docker/config.json",
        "/Users/owner/.config/git/credentials",
        "/Users/owner/.git-credentials",
        "/Users/owner/.gnupg/secring.gpg",
        "/Users/owner/.kube/config",
    ] {
        assert!(
            policy::deny_credential_path(Path::new(refused)).is_err(),
            "expected F3b credential refusal for {refused}"
        );
    }

    #[cfg(unix)]
    {
        let root =
            std::env::temp_dir().join(format!("knobler-t93-f3b-hardlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let fake_home = root.join("home");
        let aws_dir = fake_home.join(".aws");
        let work_dir = root.join("repo");
        std::fs::create_dir_all(&aws_dir).unwrap();
        std::fs::create_dir_all(&work_dir).unwrap();

        let cred_file = aws_dir.join("credentials");
        std::fs::write(
            &cred_file,
            "[default]
aws_secret_access_key=topsecret
",
        )
        .unwrap();
        let disguised = work_dir.join("notes.txt");
        std::fs::hard_link(&cred_file, &disguised).unwrap();

        // A hardlink disguised as a normal project file must be refused when checking against fake_home.
        let err = policy::deny_credential_path_in_home(&disguised, Some(&fake_home)).unwrap_err();
        assert!(err.contains("hardlink"), "unexpected error: {err}");

        // An unrelated regular file in the same repo is allowed.
        let innocent = work_dir.join("readme.md");
        std::fs::write(&innocent, "hello").unwrap();
        assert!(policy::deny_credential_path_in_home(&innocent, Some(&fake_home)).is_ok());

        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(unix)]
#[test]
fn t93_f3b_hardlink_into_symlinked_credential_store_is_refused() {
    let root = std::env::temp_dir().join(format!("knobler-t93-f3b-symlink-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fake_home = root.join("home");
    let real_store = root.join("store");
    let work_dir = root.join("repo");
    for d in [&fake_home, &real_store, &work_dir] {
        std::fs::create_dir_all(d).unwrap();
    }
    // The credential store lives elsewhere and $HOME holds only a symlink to it.
    std::os::unix::fs::symlink(&real_store, fake_home.join(".kube")).unwrap();
    let cred = real_store.join("config");
    std::fs::write(&cred, "token: fixture").unwrap();
    let disguised = work_dir.join("notes.txt");
    std::fs::hard_link(&cred, &disguised).unwrap();
    let err = policy::deny_credential_path_in_home(&disguised, Some(&fake_home)).unwrap_err();
    assert!(err.contains("hardlink"), "unexpected error: {err}");
    let _ = std::fs::remove_dir_all(&root);
}

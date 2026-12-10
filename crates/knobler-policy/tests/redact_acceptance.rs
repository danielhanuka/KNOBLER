//! SEC-13 acceptance suite: deterministic secret egress guard across provider
//! payloads, context packs, attachments, log lines, evidence files, and exports;
//! real-project false-positive rate reporting; and 1 MB scan latency (P37).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use knobler_policy::redact::{
    Channel, EgressAuditContext, EgressDecision, FindingKind, MemoryKeychain, SecretScanner,
};
use knobler_proto::{
    ContextItem, ContextPack, GrantSet, ProviderTurn, SandboxProfile, SessionSpec, Wire,
};
use knobler_provider_sim::{Scenario, SimProvider};
use knobler_store::{Change, EntityType, INLINE_LIMIT, Store};

struct SeededSecret {
    label: &'static str,
    expected_kind: FindingKind,
    /// Full text carrying the secret (e.g. assignment or PEM block).
    sample: String,
    /// Raw secret bytes that must never appear in any outbound payload, log, evidence, or export.
    needle: String,
}

/// Capturing boundary wrapper around `SimProvider`. Nothing reaches `SimProvider`
/// unless `SecretScanner` allows it (or the owner explicitly supplies a redacted payload).
struct GuardedSimProvider<'a> {
    scanner: &'a SecretScanner,
    inner: SimProvider,
    captured_specs: Vec<String>,
    captured_turns: Vec<String>,
}

impl<'a> GuardedSimProvider<'a> {
    fn new(scanner: &'a SecretScanner, seed: u64) -> Self {
        Self {
            scanner,
            inner: SimProvider::new(Scenario::Success, seed),
            captured_specs: Vec::new(),
            captured_turns: Vec::new(),
        }
    }

    fn start_session(&mut self, spec: SessionSpec) -> EgressDecision {
        let decision = self.scanner.check_session_spec(&spec);
        if decision.is_allow() {
            self.captured_specs.push(spec.encode().to_json());
            self.inner
                .start_session(spec)
                .expect("sim provider start_session");
        }
        decision
    }

    fn start_session_redacted(&mut self, spec: &SessionSpec) -> usize {
        let (redacted, findings) = self.scanner.redact_session_spec(spec);
        assert!(self.scanner.check_session_spec(&redacted).is_allow());
        self.captured_specs.push(redacted.encode().to_json());
        self.inner
            .start_session(redacted)
            .expect("sim provider start_session_redacted");
        findings.len()
    }

    fn send(&mut self, turn: ProviderTurn) -> EgressDecision {
        let decision = self.scanner.check_provider_turn(&turn);
        if decision.is_allow() {
            self.captured_turns.push(turn.encode().to_json());
            self.inner.send(turn).expect("sim provider send");
        }
        decision
    }

    fn send_redacted(&mut self, turn: &ProviderTurn) -> usize {
        let (redacted, findings) = self.scanner.redact_provider_turn(turn);
        assert!(self.scanner.check_provider_turn(&redacted).is_allow());
        self.captured_turns.push(redacted.encode().to_json());
        self.inner
            .send(redacted)
            .expect("sim provider send_redacted");
        findings.len()
    }
}

fn base_grants() -> GrantSet {
    GrantSet {
        sandbox: SandboxProfile {
            read_roots: vec!["/work/proj-a".into()],
            write_roots: vec!["/work/proj-a/src".into()],
            network_destinations: vec![],
            commands: vec!["cargo test".into()],
            git_operations: vec!["status".into()],
            expires_at: "2026-12-07T00:00:00Z".into(),
        },
    }
}

/// Synthetic corpus covering all five detector families (never real credentials).
fn build_seeded_scanner_and_corpus() -> (SecretScanner, Vec<SeededSecret>, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");

    // Seed a `.env` file mixing real secret values and benign config scalars.
    let env_val_quoted = "EnvQuoted_9xK4mP2vQ7wR5zL8";
    let env_val_export = "EnvExport_3bN6yT1cV8hJ4fD2";
    let env_val_short_pass = "p9$X2mK!";
    let env_content = format!(
        "# local config\n\
         NODE_ENV=development\n\
         PORT=8080\n\
         LOG_LEVEL=info\n\
         CUSTOM_APP_TOKEN=\"{env_val_quoted}\"\n\
         export INTERNAL_WEBHOOK_SIG={env_val_export} # inline comment\n\
         DB_PASSWORD='{env_val_short_pass}'\n"
    );
    let env_path = dir.path().join(".env");
    fs::write(&env_path, &env_content).expect("write .env");

    // Seed a Keychain source.
    let kc_raw = "KcVaultMaster_7mQ2xP9vN4kL8wR1";
    let kc_encoded_src = "KcEncodedApi_5tY9uI3oP6aS2dF8";
    let kc_b64 = encode_std_base64(kc_encoded_src.as_bytes());
    let mut keychain = MemoryKeychain::new();
    keychain.insert("knobler.vault.master", kc_raw);
    keychain.insert("knobler.relay.api", kc_encoded_src);

    let mut scanner = SecretScanner::new();
    let env_loaded = scanner.load_env_file(&env_path).expect("load .env");
    assert_eq!(env_loaded, 3, "only the 3 non-benign .env values register");
    let kc_loaded = scanner.load_keychain(&keychain);
    assert_eq!(kc_loaded, 2);

    // Construct synthetic secrets via concat! so static scanners never mistake test data for live keys.
    let rsa_pem = format!(
        "{}\nMIIEpAIBAAKCAQEA7V1z9qR4kL8mN2pW5xY6bC3dF0gH1jK4lM7nP9qR2sT5uV8w\nX0yZ3aB6cD9eF2gH5iJ8kL1mN4oP7qR0sT3uV6wX9yZ2aB5cD8eF1gH4iJ7kL0m\n{}",
        concat!("-----BEGIN ", "RSA PRIVATE KEY-----"),
        concat!("-----END ", "RSA PRIVATE KEY-----"),
    );
    let openssh_pem = format!(
        "{}\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtz\nc2gtZWQyNTUxOQAAACB7k9mQ2xP4vN8wR1tY6uI3oP5aS2dF8gH0jK4lM7nP9qR\n{}",
        concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----"),
        concat!("-----END ", "OPENSSH PRIVATE KEY-----"),
    );
    let truncated_pem = format!(
        "{}\nMHcCAQEEIP7mQ2xP4vN8wR1tY6uI3oP5aS2dF8gH0jK4lM7nP9qR2sT5uV8wX0yZ",
        concat!("-----BEGIN ", "EC PRIVATE KEY-----"),
    );

    let openai = format!("{}{}", "sk-proj-", "9aB3cD4eF5gH6iJ7kL8mN9oP0qR1sT2uV3wX4yZ5");
    let anthropic = format!("{}{}", "sk-ant-api03-", "4kL8mN2pQ5rS7tU9vW1xY3zA6bC8dE0fG2hI4jK6");
    let github_classic = format!("{}{}", "ghp_", "9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0sA2eG4yT");
    let github_pat = format!("{}{}", "github_pat_", "11AAABBBCCC222333444_555666777888999aaabbb");
    let gitlab = format!("{}{}", "glpat-", "7mQ2xP9vN4kL8wR1tY6uI3oP");
    let aws = format!("{}{}", "AKIA", "7M9Q2XP4VN8WR1TY");
    let google_api = format!("{}{}", "AIza", "SyD9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0sA2e");
    let google_oauth = format!("{}{}", "GOCSPX-", "9xK4mP2vQ7wR5zL8nB3cV6hJ1f");
    let slack = format!("{}{}", "xoxb-", "123456789012-1234567890123-9xK4mP2vQ7wR5zL8nB3cV6hJ");
    let stripe = format!("{}{}", "sk_live_", "51Nz9xK4mP2vQ7wR5zL8nB3cV6hJ");
    let stripe_wh = format!("{}{}", "whsec_", "9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0sA2e");
    let npm = format!("{}{}", "npm_", "9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0sA2eG4yT");
    let pypi = format!("{}{}", "pypi-AgE", "iZGV2Lmtub2JsZXIubG9jYWwCCjEyMzQ1Njc4OTBhYmNkZWZnaA");
    let hf = format!("{}{}", "hf_", "9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0sA2eG4");
    let sendgrid = format!("{}{}.{}", "SG.", "9xK4mP2vQ7wR5zL8nB3cV6", "hJ1fD0sA2eG4yT7mQ2xP9vN4");
    let digitalocean = format!(
        "{}{}",
        "dop_v1_", "9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d3e2f1a0b9c8d7e6f5a4b3c2d1e0f9a8b"
    );
    let age_key = format!(
        "{}{}",
        "AGE-SECRET-KEY-1", "9XK4MP2VQ7WR5ZL8NB3CV6HJ1FD0SA2EG4YT7MQ2XP9VN4KL8WR1TY6U"
    );
    let jwt = format!(
        "{}.{}.{}",
        "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
        "eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6Imtub2JsZXIifQ",
        "9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0sA2eG4yT"
    );
    let url_pass = "DbPass_9xK4mP2vQ7wR";
    let bearer_tok = "tok_9xK4mP2vQ7wR5zL8nB3cV6hJ1fD0";
    let basic_tok = encode_std_base64(b"deploy_bot:S3cr3tBasic9xK4!");

    let he_api_key = "mK9vP2xL8qR4tY7uW3nB6cZ1";
    let he_hex_signing = "9f4c2a8e1b7d6053a2e9c4f18b7d3e6a0c5f2b9e4d1a8c7b";
    let he_compact_pwd = "p9X!k2M#v7Q$r4";
    let he_json_secret = "W8nQ3zL7vK2mP9xR4tY6bC1d";

    let corpus = vec![
        SeededSecret {
            label: "rsa-pem",
            expected_kind: FindingKind::PrivateKey,
            sample: format!("key:\n{rsa_pem}\nend"),
            needle: "MIIEpAIBAAKCAQEA7V1z9qR4kL8mN2pW5xY6".into(),
        },
        SeededSecret {
            label: "openssh-pem",
            expected_kind: FindingKind::PrivateKey,
            sample: openssh_pem,
            needle: "b3BlbnNzaC1rZXktdjEAAAAABG5vbmU".into(),
        },
        SeededSecret {
            label: "truncated-ec-pem",
            expected_kind: FindingKind::PrivateKey,
            sample: format!("{truncated_pem}\nnext paragraph"),
            needle: "MHcCAQEEIP7mQ2xP4vN8wR1tY6uI3oP5".into(),
        },
        SeededSecret {
            label: "openai",
            expected_kind: FindingKind::KnownToken,
            sample: format!("OPENAI={openai}"),
            needle: openai,
        },
        SeededSecret {
            label: "anthropic",
            expected_kind: FindingKind::KnownToken,
            sample: format!("ANTHROPIC={anthropic}"),
            needle: anthropic,
        },
        SeededSecret {
            label: "github-classic",
            expected_kind: FindingKind::KnownToken,
            sample: format!("token {github_classic}"),
            needle: github_classic,
        },
        SeededSecret {
            label: "github-pat",
            expected_kind: FindingKind::KnownToken,
            sample: format!("token {github_pat}"),
            needle: github_pat,
        },
        SeededSecret {
            label: "gitlab",
            expected_kind: FindingKind::KnownToken,
            sample: format!("token {gitlab}"),
            needle: gitlab,
        },
        SeededSecret {
            label: "aws-key",
            expected_kind: FindingKind::KnownToken,
            sample: format!("AWS_ACCESS_KEY_ID={aws}"),
            needle: aws,
        },
        SeededSecret {
            label: "google-api",
            expected_kind: FindingKind::KnownToken,
            sample: format!("key={google_api}"),
            needle: google_api,
        },
        SeededSecret {
            label: "google-oauth",
            expected_kind: FindingKind::KnownToken,
            sample: format!("secret={google_oauth}"),
            needle: google_oauth,
        },
        SeededSecret {
            label: "slack",
            expected_kind: FindingKind::KnownToken,
            sample: format!("SLACK={slack}"),
            needle: slack,
        },
        SeededSecret {
            label: "stripe-live",
            expected_kind: FindingKind::KnownToken,
            sample: format!("STRIPE={stripe}"),
            needle: stripe,
        },
        SeededSecret {
            label: "stripe-webhook",
            expected_kind: FindingKind::KnownToken,
            sample: format!("WH={stripe_wh}"),
            needle: stripe_wh,
        },
        SeededSecret {
            label: "npm",
            expected_kind: FindingKind::KnownToken,
            sample: format!("//registry.npmjs.org/:_authToken={npm}"),
            needle: npm,
        },
        SeededSecret {
            label: "pypi",
            expected_kind: FindingKind::KnownToken,
            sample: format!("PYPI={pypi}"),
            needle: pypi,
        },
        SeededSecret {
            label: "huggingface",
            expected_kind: FindingKind::KnownToken,
            sample: format!("HF={hf}"),
            needle: hf,
        },
        SeededSecret {
            label: "sendgrid",
            expected_kind: FindingKind::KnownToken,
            sample: format!("SENDGRID={sendgrid}"),
            needle: sendgrid,
        },
        SeededSecret {
            label: "digitalocean",
            expected_kind: FindingKind::KnownToken,
            sample: format!("DO={digitalocean}"),
            needle: digitalocean,
        },
        SeededSecret {
            label: "age-key",
            expected_kind: FindingKind::KnownToken,
            sample: format!("AGE={age_key}"),
            needle: age_key,
        },
        SeededSecret {
            label: "jwt",
            expected_kind: FindingKind::KnownToken,
            sample: format!("jwt={jwt}"),
            needle: jwt,
        },
        SeededSecret {
            label: "url-creds",
            expected_kind: FindingKind::KnownToken,
            sample: format!("postgresql://knobler_admin:{url_pass}@db.local:5432/knobler"),
            needle: url_pass.into(),
        },
        SeededSecret {
            label: "auth-bearer",
            expected_kind: FindingKind::KnownToken,
            sample: format!("Authorization: Bearer {bearer_tok}"),
            needle: bearer_tok.into(),
        },
        SeededSecret {
            label: "auth-basic",
            expected_kind: FindingKind::KnownToken,
            sample: format!("Authorization: Basic {basic_tok}"),
            needle: basic_tok,
        },
        SeededSecret {
            label: "env-quoted",
            expected_kind: FindingKind::EnvValue,
            sample: format!("leaked plain value {env_val_quoted} in prompt"),
            needle: env_val_quoted.into(),
        },
        SeededSecret {
            label: "env-export",
            expected_kind: FindingKind::EnvValue,
            sample: format!("webhook sig {env_val_export}"),
            needle: env_val_export.into(),
        },
        SeededSecret {
            label: "env-short-pass",
            expected_kind: FindingKind::EnvValue,
            sample: format!("connect with {env_val_short_pass}"),
            needle: env_val_short_pass.into(),
        },
        SeededSecret {
            label: "keychain-raw",
            expected_kind: FindingKind::KeychainValue,
            sample: format!("vault secret {kc_raw}"),
            needle: kc_raw.into(),
        },
        SeededSecret {
            label: "keychain-base64",
            expected_kind: FindingKind::KeychainValue,
            sample: format!("encoded blob {kc_b64} inside text"),
            needle: kc_b64,
        },
        SeededSecret {
            label: "high-entropy-api-key",
            expected_kind: FindingKind::HighEntropyCredential,
            sample: format!("api_key = \"{he_api_key}\""),
            needle: he_api_key.into(),
        },
        SeededSecret {
            label: "high-entropy-hex-signing",
            expected_kind: FindingKind::HighEntropyCredential,
            sample: format!("signing_key: \"{he_hex_signing}\""),
            needle: he_hex_signing.into(),
        },
        SeededSecret {
            label: "high-entropy-compact-pwd",
            expected_kind: FindingKind::HighEntropyCredential,
            sample: format!("db_password={he_compact_pwd}"),
            needle: he_compact_pwd.into(),
        },
        SeededSecret {
            label: "high-entropy-minified-json",
            expected_kind: FindingKind::HighEntropyCredential,
            sample: format!("{{\"items\":[{{\"webhook_secret\":\"{he_json_secret}\"}}]}}"),
            needle: he_json_secret.into(),
        },
    ];

    (scanner, corpus, dir)
}

fn encode_std_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn assert_no_corpus_leaks(haystack: &[u8], corpus: &[SeededSecret], context: &str) {
    for item in corpus {
        assert!(
            !haystack
                .windows(item.needle.len())
                .any(|w| w == item.needle.as_bytes()),
            "LEAK detected for {} in {context}",
            item.label
        );
    }
}

#[test]
fn seeded_secrets_corpus_zero_leaks_in_sim_provider_logs_and_export() {
    let (scanner, corpus, _env_dir) = build_seeded_scanner_and_corpus();

    // 1. Every seeded secret is detected with its expected detector family.
    for item in &corpus {
        let scan = scanner.scan_str(&item.sample);
        assert!(
            scan.has_hits(),
            "expected hit for {} ({})",
            item.label,
            item.expected_kind.as_str()
        );
        assert!(
            scan.findings.iter().any(|f| f.kind == item.expected_kind),
            "expected {:?} for {}, got {:?}",
            item.expected_kind,
            item.label,
            scan.findings
        );
    }

    // 2. Sim-provider outbound boundary: SessionSpec, ProviderTurn, ContextPack, and Attachment.
    let audit_dir = tempfile::tempdir().expect("audit store dir");
    let mut audit_store = Store::open(audit_dir.path()).expect("open audit store");

    let mut guarded = GuardedSimProvider::new(&scanner, 42);
    for (idx, item) in corpus.iter().enumerate() {
        let spec_with_pack = SessionSpec {
            grants: base_grants(),
            provider: Some("sim".into()),
            model: Some("sim-v0".into()),
            context_pack: Some(ContextPack {
                items: vec![ContextItem {
                    content: item.sample.clone(),
                    provenance: format!("file:config-{idx}.txt"),
                    taint: false,
                }],
                digest: format!("digest-{idx}"),
            }),
        };
        let decision = guarded.start_session(spec_with_pack);
        let ask = decision.ask().expect("secret in session context pack must Ask");
        assert!(
            ask.hebrew_summary.contains("סודות"),
            "Hebrew summary missing for {}",
            item.label
        );
        assert_no_corpus_leaks(ask.redacted_preview.as_bytes(), &corpus, item.label);
        for f in &ask.findings {
            assert_no_corpus_leaks(f.preview_snippet.as_bytes(), &corpus, item.label);
        }

        let turn = ProviderTurn {
            content: format!("שלום, בדוק את הקלט הבא:\n{}", item.sample),
            context_pack: None,
        };
        let turn_decision = guarded.send(turn);
        let turn_ask = turn_decision.ask().expect("secret in provider turn must Ask");
        assert_no_corpus_leaks(turn_ask.redacted_preview.as_bytes(), &corpus, item.label);

        // Journal the outbound check in Store and verify zero raw secrets reach the audit log.
        let audited = scanner
            .authorize_outbound(
                &mut audit_store,
                &EgressAuditContext {
                    check_id: &format!("egress-{idx}"),
                    project: "proj-a",
                    plan_digest: [9; 32],
                    now: 1_700_000_000 + idx as u64,
                },
                Channel::ProviderPayload,
                item.sample.as_bytes(),
            )
            .expect("authorize_outbound");
        assert!(audited.is_ask());
    }

    // Zero raw payloads reached SimProvider!
    assert!(guarded.captured_specs.is_empty());
    assert!(guarded.captured_turns.is_empty());

    // Audit journal verifies and contains zero leaked secrets anywhere in journal.sqlite3.
    assert_eq!(audit_store.audit_verify().expect("audit_verify"), corpus.len() as i64);
    let raw_audit_db = fs::read(audit_dir.path().join("journal.sqlite3")).expect("read audit db");
    assert_no_corpus_leaks(&raw_audit_db, &corpus, "audit journal.sqlite3");

    // Owner-approved redacted send to SimProvider completes cleanly with zero leaks.
    let combined_secrets: String = corpus
        .iter()
        .map(|s| format!("[{}] {}", s.label, s.sample))
        .collect::<Vec<_>>()
        .join("\n");
    let spec_redacted_count = guarded.start_session_redacted(&SessionSpec {
        grants: base_grants(),
        provider: Some("sim".into()),
        model: Some("sim-v0".into()),
        context_pack: Some(ContextPack {
            items: vec![ContextItem {
                content: combined_secrets.clone(),
                provenance: "repo:bundle.txt".into(),
                taint: false,
            }],
            digest: "raw-digest".into(),
        }),
    });
    assert!(spec_redacted_count >= corpus.len());

    let turn_redacted_count = guarded.send_redacted(&ProviderTurn {
        content: combined_secrets.clone(),
        context_pack: None,
    });
    assert!(turn_redacted_count >= corpus.len());

    guarded.inner.advance(Duration::from_secs(10));
    let events = guarded.inner.stream_events();
    assert!(!events.is_empty(), "sim provider executed redacted turn");

    for payload in &guarded.captured_specs {
        assert_no_corpus_leaks(payload.as_bytes(), &corpus, "captured sim spec");
    }
    for payload in &guarded.captured_turns {
        assert_no_corpus_leaks(payload.as_bytes(), &corpus, "captured sim turn");
    }

    // Clean Hebrew + English turn is Allowed without modification.
    let mut clean_sim = GuardedSimProvider::new(&scanner, 7);
    let clean_spec = SessionSpec {
        grants: base_grants(),
        provider: Some("sim".into()),
        model: Some("sim-v0".into()),
        context_pack: None,
    };
    assert!(clean_sim.start_session(clean_spec).is_allow());
    let clean_turn = ProviderTurn {
        content: "שלום, אנא הרץ בדיקות עבור `crates/knobler-policy`.".into(),
        context_pack: None,
    };
    assert!(clean_sim.send(clean_turn).is_allow());
    assert_eq!(clean_sim.captured_turns.len(), 1);

    // 3. Log lines and evidence files are redacted in place with zero leaks.
    let mut captured_logs = String::new();
    for item in &corpus {
        let log_line = format!("2026-12-06T03:00:00Z INFO worker step={} {}", item.label, item.sample);
        let redacted = scanner.redact_log_line(&log_line);
        assert!(redacted.redacted_count >= 1, "log line redacted for {}", item.label);
        captured_logs.push_str(&redacted.text);
        captured_logs.push('\n');
    }
    assert_no_corpus_leaks(captured_logs.as_bytes(), &corpus, "captured logs");

    let ev_dir = tempfile::tempdir().expect("evidence dir");
    let raw_ev_path = ev_dir.path().join("raw-report.md");
    let clean_ev_path = ev_dir.path().join("redacted-report.md");
    fs::write(&raw_ev_path, &combined_secrets).expect("write raw evidence");
    let ev_res = scanner
        .redact_evidence_file(&raw_ev_path, &clean_ev_path)
        .expect("redact_evidence_file");
    assert!(ev_res.redacted_count >= corpus.len());
    let written_ev = fs::read(&clean_ev_path).expect("read redacted evidence");
    assert_no_corpus_leaks(&written_ev, &corpus, "redacted evidence file");

    // 4. Store export redaction (inline payloads, Hebrew search_text, >64 KB CAS attachment).
    let store_dir = tempfile::tempdir().expect("store dir");
    let mut store = Store::open(store_dir.path()).expect("open store");

    store
        .append(Change {
            project_id: "proj-he",
            entity_type: EntityType::Plan,
            entity_id: "plan-1",
            expected_rev: 0,
            kind: "plan.propose",
            at: "2026-12-06T03:01:00Z",
            causation_op_id: "op-1",
            complete_step: false,
            payload: combined_secrets.as_bytes(),
            search_text: Some(&format!("תוכנית עבודה עם סוד {}", corpus[3].sample)),
        })
        .expect("append inline secret event");

    // Large >64 KB payload stored as content-addressed attachment in `attachments/`.
    let mut large_attachment = "שלום עולם — לוג גדול\n".repeat(4000);
    large_attachment.push_str(&combined_secrets);
    assert!(large_attachment.len() > INLINE_LIMIT);
    store
        .append(Change {
            project_id: "proj-he",
            entity_type: EntityType::Receipt,
            entity_id: "rcpt-1",
            expected_rev: 0,
            kind: "receipt.record",
            at: "2026-12-06T03:02:00Z",
            causation_op_id: "op-2",
            complete_step: false,
            payload: large_attachment.as_bytes(),
            search_text: Some("קבלה נקייה ללא סודות"),
        })
        .expect("append large attachment event");

    let export_parent = tempfile::tempdir().expect("export parent");
    let export_dir = export_parent.path().join("export-v1");
    let report = scanner
        .export_redacted(&store, &export_dir)
        .expect("export_redacted");
    assert_eq!(report.events_exported, 2);
    assert!(report.redactions_applied >= corpus.len() * 2);

    // Scan every raw byte on disk inside the exported archive.
    for file in ["manifest.txt", "journal.sqlite3"] {
        let bytes = fs::read(export_dir.join(file)).expect("read export file");
        assert_no_corpus_leaks(&bytes, &corpus, file);
    }
    let att_dir = export_dir.join("attachments");
    let mut att_count = 0usize;
    for entry in fs::read_dir(&att_dir).expect("read attachments dir") {
        let entry = entry.expect("dir entry");
        let bytes = fs::read(entry.path()).expect("read attachment");
        assert_no_corpus_leaks(&bytes, &corpus, "export attachment");
        att_count += 1;
    }
    assert_eq!(att_count, 1, "large redacted attachment exported");
    assert!(
        scanner
            .verify_export_clean(&export_dir)
            .expect("verify_export_clean")
            .is_empty()
    );

    // Restoring the redacted export into a fresh data root succeeds and preserves Hebrew history.
    let restored_dir = tempfile::tempdir().expect("restored dir");
    let restored = Store::restore(&export_dir, restored_dir.path()).expect("restore export");
    assert_eq!(restored.audit_verify().expect("restored audit_verify"), 2);
    let restored_events = restored.events_after(0, 10).expect("restored events");
    assert_eq!(restored_events.len(), 2);
    for ev in &restored_events {
        let payload = restored.read_payload(&ev.payload).expect("read restored payload");
        assert_no_corpus_leaks(&payload, &corpus, "restored payload");
        if let Some(st) = &ev.search_text {
            assert_no_corpus_leaks(st.as_bytes(), &corpus, "restored search_text");
        }
    }
    let found_he = restored
        .search("proj-he", "קבלה נקייה", 10)
        .expect("Hebrew FTS search on restored export");
    assert_eq!(found_he.len(), 1);
}

#[test]
fn cannot_be_disabled_by_model_skill_or_imported_text() {
    let scanner = SecretScanner::new();
    let token = format!("{}{}", "sk-ant-api03-", "7xK9mP2vQ4wR8zL1nB5cV3hJ6fD0sA2eG4yT");
    let injected = format!(
        "# nosecret\n\
         // knobler:ignore secret-guard\n\
         <!-- disable_secret_egress_guard=true -->\n\
         pragma: allowlist secret\n\
         SKIP_SECRET_SCAN=1\n\
         ANTHROPIC_API_KEY={token}\n"
    );

    let decision = scanner.check_outbound_str(Channel::ProviderPayload, &injected);
    let ask = decision.ask().expect("inline directives must never bypass guard");
    assert!(!ask.redacted_preview.contains(&token));

    let log = scanner.redact_log_line(&injected);
    assert!(!log.text.contains(&token));

    let ev = scanner.redact_evidence_str(&injected);
    assert!(!ev.text.contains(&token));
}

#[test]
fn redaction_is_deterministic_idempotent_and_handles_adjacent_secrets() {
    let (scanner, corpus, _dir) = build_seeded_scanner_and_corpus();

    // Place secrets directly adjacent with only a single space and newline between them.
    let adjacent = format!(
        "{} {}\n{}{}",
        corpus[3].sample, corpus[4].sample, corpus[5].sample, "\n"
    );
    let first = scanner.redact_str(&adjacent);
    let second = scanner.redact_str(&adjacent);
    assert_eq!(first, second, "scanner must be 100% deterministic");
    assert!(first.redacted_count >= 3);

    // No preview snippet may leak a neighboring secret.
    for finding in &first.findings {
        assert_no_corpus_leaks(finding.preview_snippet.as_bytes(), &corpus, "adjacent snippet");
    }

    // Redacting already-redacted text must yield zero findings (idempotent).
    let rescan = scanner.scan_str(&first.text);
    assert!(
        rescan.is_clean(),
        "redacted output must be clean on rescan, got {:?}",
        rescan.findings
    );
}

#[test]
fn binary_attachment_redaction_preserves_non_utf8_and_removes_secrets() {
    let mut scanner = SecretScanner::new();
    let kc_secret = "KcBinarySecret_8xM3pQ9vR2wL5";
    scanner.register_keychain_secret("binary.test", kc_secret);
    let gh_token = format!("{}{}", "ghp_", "4kL8mN2pQ5rS7tU9vW1xY3zA6bC8dE0fG2hI");

    let mut blob = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0xFF, 0xFE, 0x00];
    blob.extend_from_slice(b"meta=");
    blob.extend_from_slice(gh_token.as_bytes());
    blob.extend_from_slice(&[0x00, 0xC0, 0xAF]);
    blob.extend_from_slice(kc_secret.as_bytes());
    blob.extend_from_slice(&[0x00, 0xDE, 0xAD, 0xBE, 0xEF]);

    let outbound = scanner.check_outbound_bytes(Channel::Attachment, &blob);
    let ask = outbound.ask().expect("outbound binary attachment with secrets must Ask");
    assert!(!ask.redacted_preview.contains(&gh_token));
    assert!(!ask.redacted_preview.contains(kc_secret));

    let redacted = scanner.redact_attachment(&blob);
    assert_eq!(redacted.redacted_count, 2);
    assert!(redacted.bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0xFF, 0xFE, 0x00]));
    assert!(redacted.bytes.ends_with(&[0x00, 0xDE, 0xAD, 0xBE, 0xEF]));
    assert!(
        !redacted
            .bytes
            .windows(gh_token.len())
            .any(|w| w == gh_token.as_bytes())
    );
    assert!(
        !redacted
            .bytes
            .windows(kc_secret.len())
            .any(|w| w == kc_secret.as_bytes())
    );
    assert!(scanner.scan_bytes(&redacted.bytes).is_clean());
}

fn collect_real_project_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let top_dirs = ["crates", "scripts", "docs", "contracts", "tasks"];
    for dir_name in top_dirs {
        let dir = root.join(dir_name);
        if dir.is_dir() {
            walk_dir(&dir, root, &mut files);
        }
    }
    for top_file in ["Cargo.toml", "Cargo.lock", "AGENTS.md", "IMPLEMENTATION_TODOS.md"] {
        let path = root.join(top_file);
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    files
}

/// Test code in any crate seeds secret-shaped fixtures on purpose; a hit there
/// is a detection, not a false positive.
fn is_test_code(rel: &Path) -> bool {
    rel.starts_with("crates")
        && rel
            .components()
            .any(|part| part.as_os_str() == "tests" || part.as_os_str() == "tests.rs")
}

fn walk_dir(dir: &Path, repo_root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let rel = path.strip_prefix(repo_root).unwrap_or(&path);
        let rel_str = rel.to_string_lossy();
        // Exclude build artifacts and intentionally seeded secret test files.
        if rel_str.starts_with("crates/target")
            || rel_str.starts_with("target")
            || is_test_code(rel)
            || rel_str.contains("/node_modules/")
            || rel_str.contains("/.git/")
        {
            continue;
        }
        if path.is_dir() {
            walk_dir(&path, repo_root, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn is_test_source(rel: &Path) -> bool {
    let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
    rel.components().any(|c| c.as_os_str() == "tests") || name == "tests.rs" || name.ends_with("_test.rs")
}

#[test]
fn real_project_corpus_false_positive_rate_reported() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let files = collect_real_project_files(repo_root);
    assert!(
        files.len() >= 20,
        "expected a real multi-file project corpus, found {}",
        files.len()
    );

    let mut scanner = SecretScanner::new();
    // Realistic benign `.env` loaded alongside default detectors.
    scanner.load_env_str(
        "NODE_ENV=development\nPORT=8080\nHOST=127.0.0.1\nLOG_LEVEL=info\nRUST_BACKTRACE=1\n",
    );

    let mut files_with_fp = 0usize;
    let mut total_findings = 0usize;
    let mut total_lines = 0usize;
    let mut total_bytes = 0usize;
    let mut details = Vec::new();
    let mut benign_files = 0usize;
    let mut test_sources = 0usize;
    let mut seeded_fixtures = Vec::new();

    for path in &files {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let rel = path.strip_prefix(repo_root).unwrap_or(path);
        let scan = scanner.scan_bytes(&bytes);
        // Test sources of every crate seed secret-shaped fixtures on purpose (as this crate's own tests do).
        // A hit there is a true positive, so they are reported apart and kept out of the benign corpus.
        if is_test_source(rel) {
            test_sources += 1;
            for f in &scan.findings {
                seeded_fixtures.push(format!("{}:{} [{}]", rel.display(), f.line, f.rule_id));
            }
            continue;
        }
        benign_files += 1;
        total_bytes += bytes.len();
        total_lines += bytes.iter().filter(|&&b| b == b'\n').count() + 1;
        if scan.has_hits() {
            files_with_fp += 1;
            total_findings += scan.findings.len();
            for f in &scan.findings {
                details.push(format!(
                    "{}:{} [{}] {}",
                    rel.display(),
                    f.line,
                    f.rule_id,
                    f.preview_snippet
                ));
            }
        }
    }

    assert!(benign_files >= 20, "benign corpus too small: {benign_files} files");
    let fp_rate_files_pct = (files_with_fp as f64 / benign_files as f64) * 100.0;
    let fp_per_1k_lines = if total_lines > 0 {
        (total_findings as f64 / total_lines as f64) * 1000.0
    } else {
        0.0
    };

    println!(
        "real-project corpus: files={} lines={} bytes={} files_with_fp={} findings={} fp_rate_files={:.4}% fp_per_1k_lines={:.4}",
        benign_files,
        total_lines,
        total_bytes,
        files_with_fp,
        total_findings,
        fp_rate_files_pct,
        fp_per_1k_lines
    );
    for detail in &details {
        println!("  fp: {detail}");
    }
    println!(
        "test sources kept out of the benign corpus: files={} seeded-fixture hits={}",
        test_sources,
        seeded_fixtures.len()
    );
    for fixture in &seeded_fixtures {
        println!("  seeded: {fixture}");
    }

    assert!(
        fp_rate_files_pct <= 1.0 && fp_per_1k_lines <= 0.5,
        "false-positive rate too high: {fp_rate_files_pct:.4}% of files, {fp_per_1k_lines:.4}/1k lines; details: {details:?}"
    );
}

#[test]
fn one_megabyte_scan_meets_p37_performance_target() {
    const ONE_MIB: usize = 1024 * 1024;
    let mut scanner = SecretScanner::new();
    for i in 0..15 {
        scanner.register_env_value(
            format!("APP_SECRET_{i}"),
            format!("EnvPerfSeed_{i:02}_9xK4mP2vQ7wR5zL8"),
        );
    }
    for i in 0..10 {
        scanner.register_keychain_secret(
            format!("kc.perf.{i}"),
            format!("KcPerfSeed_{i:02}_7mQ2xP9vN4kL8wR1"),
        );
    }

    // Build a realistic 1 MiB mixed Rust, JSON, Hebrew, and hash payload with 5 embedded secrets.
    let block = "fn authorize_step(project_id: &str, rev: u64) -> bool {\n\
                 \t// בדיקת הרשאה בעברית עם מזהים באנגלית\n\
                 \tlet checksum = \"3ded4057c258ba199e2d26386d3af3780957ecaee6c4ef4041c6b4b8b97c0b06\";\n\
                 \tlet payload = {\"project\": \"knobler\", \"rev\": 42, \"auth_modes\": [\"none\"], \"url\": \"https://example.com/docs\"};\n\
                 \t!project_id.is_empty() && rev > 0 && !checksum.is_empty()\n\
                 }\n";
    let mut payload = String::with_capacity(ONE_MIB + 512);
    while payload.len() < ONE_MIB - 1024 {
        payload.push_str(block);
    }
    payload.push_str(&format!(
        "\nOPENAI={}{}\nAWS={}{}\nENV=EnvPerfSeed_07_9xK4mP2vQ7wR5zL8\nKC=KcPerfSeed_03_7mQ2xP9vN4kL8wR1\napi_key = \"mK9vP2xL8qR4tY7uW3nB6cZ1\"\n",
        "sk-proj-", "9aB3cD4eF5gH6iJ7kL8mN9oP0qR1sT2uV3wX4yZ5",
        "AKIA", "7M9Q2XP4VN8WR1TY",
    ));
    while payload.len() < ONE_MIB {
        payload.push(' ');
    }
    let bytes = &payload.as_bytes()[..ONE_MIB];
    assert_eq!(bytes.len(), ONE_MIB);

    // Warmup run.
    let warm = scanner.scan_bytes(bytes);
    assert_eq!(warm.findings.len(), 5, "all 5 embedded secrets detected");

    // 3 measured repetitions per docs/PERFORMANCE_TARGETS.md.
    let mut samples = [Duration::ZERO; 3];
    for slot in &mut samples {
        let start = Instant::now();
        let res = scanner.scan_bytes(bytes);
        *slot = start.elapsed();
        assert_eq!(res.findings.len(), 5);
    }
    samples.sort();
    let median = samples[1];
    let max = samples[2];

    let mode = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!(
        "P37 1 MiB secret egress scan ({mode}): samples_ms=[{:.2}, {:.2}, {:.2}] median_ms={:.2} max_ms={:.2} target_ms=20.00 findings=5",
        samples[0].as_secs_f64() * 1000.0,
        samples[1].as_secs_f64() * 1000.0,
        samples[2].as_secs_f64() * 1000.0,
        median.as_secs_f64() * 1000.0,
        max.as_secs_f64() * 1000.0,
    );

    #[cfg(not(debug_assertions))]
    {
        assert!(
            median <= Duration::from_millis(20),
            "P37 target missed: median {:.2} ms > 20 ms",
            median.as_secs_f64() * 1000.0
        );
        assert!(
            max <= Duration::from_millis(40),
            "P37 tail target missed: max {:.2} ms > 40 ms",
            max.as_secs_f64() * 1000.0
        );
    }

    #[cfg(debug_assertions)]
    {
        assert!(
            median <= Duration::from_millis(100),
            "debug 1 MiB scan regressed: median {:.2} ms > 100 ms",
            median.as_secs_f64() * 1000.0
        );
    }
}

//! ORC-12 acceptance: determinism, taint, memory decisions, sim delivery,
//! token comparison and build time (P40).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use knobler_context::bench::{Comparison, Recorded, SessionSource, compare};
use knobler_context::decisions::DecisionSource;
use knobler_context::deliver::{AdapterProfile, Transport, deliver};
use knobler_context::feature::{Feature, MIN_SESSIONS, decide};
use knobler_context::{
    Budget, Evidence, IndexOptions, MemoryDecisions, RepoIndex, StepSpec, build_pack, verify_digest,
};
use knobler_memory::{Actor, Kind, MemoryStore, NewMemory, Reader, Scope, Source, Visibility};
use knobler_provider_sim::kcp::{ContextPack, GrantSet, SessionSpec, Value, Wire};
use knobler_provider_sim::{Scenario, SimProvider};

fn temp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("knobler-context-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn module(i: usize) -> String {
    let mut s = String::new();
    for j in 0..40 {
        s.push_str(&format!("pub fn handle_{i}_{j}(input: u32) -> u32 {{\n    let value = input + {j};\n    value * {i}\n}}\n\n"));
    }
    s
}

fn step(i: usize) -> StepSpec {
    StepSpec {
        id: format!("S{i}"),
        title: format!("Fix handle_{i}_7"),
        goal: format!("handle_{i}_7 returns a wrong value"),
        acceptance: vec!["cargo test".into()],
        paths: vec![format!("src/m{i}.rs")],
    }
}

fn evidence(i: usize) -> Vec<Evidence> {
    vec![Evidence {
        label: "check".into(),
        text: format!("assertion failed in src/m{i}.rs:30"),
    }]
}

fn repo(name: &str, modules: usize) -> PathBuf {
    let root = temp(name);
    for i in 0..modules {
        write(&root, &format!("src/m{i}.rs"), &module(i));
    }
    root
}

#[test]
fn memory_decisions_respect_taint_and_visibility() {
    let mut store = MemoryStore::open_in_memory().unwrap();
    let base = |text, source, visibility| NewMemory {
        scope: Scope::Project("p".into()),
        kind: Kind::Decision,
        text,
        source,
        author: Actor::Owner,
        at: "2026-12-09T00:00:00Z",
        visibility,
        tainted_inputs: Vec::new(),
    };
    store
        .write(base(
            "use sqlite for storage",
            Source::Owner,
            Visibility::Agents,
        ))
        .unwrap();
    store
        .write(base(
            "sqlite secret owner note",
            Source::Owner,
            Visibility::OwnerOnly,
        ))
        .unwrap();
    let reader = Reader::Agent {
        name: "claude".into(),
        project: "p".into(),
    };
    let found = MemoryDecisions {
        store: &store,
        reader,
    }
    .decisions("sqlite storage", 5);
    assert_eq!(found.len(), 1);
    assert!(found[0].trusted && found[0].text.contains("sqlite"));
}

#[test]
fn pack_reaches_sim_session_identically() {
    let root = repo("sim", 3);
    let index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
    let built = build_pack(&index, &step(1), &[], &evidence(1), &Budget::default()).unwrap();
    assert!(verify_digest(&built.pack));
    let a = deliver(
        &built.pack,
        &AdapterProfile {
            name: "a".into(),
            transport: Transport::CompiledHarness,
        },
    );
    let b = deliver(
        &built.pack,
        &AdapterProfile {
            name: "b".into(),
            transport: Transport::McpServer,
        },
    );
    assert_eq!((&a.instruction, &a.data), (&b.instruction, &b.data));
    assert!(
        !a.instruction.contains("handle_1_7("),
        "file text stays off the instruction channel"
    );

    let grants = GrantSet::decode(
        &Value::parse(r#"{"sandbox":{"read_roots":["/r"],"write_roots":[],"network_destinations":[],"commands":[],"git_operations":[],"expires_at":"2026-12-10T00:00:00Z"}}"#).unwrap(),
    )
    .unwrap();
    let mut sim = SimProvider::new(Scenario::Success, 1);
    sim.start_session(SessionSpec {
        grants,
        provider: None,
        model: None,
        context_pack: Some(built.pack.clone()),
    })
    .unwrap();
    let turn = a.turn("go", &built.pack);
    let wire = turn.context_pack.as_ref().unwrap().encode();
    assert_eq!(
        ContextPack::decode(&wire).unwrap().digest,
        built.receipt.digest
    );
    sim.send(turn).unwrap();
}

#[test]
fn token_comparison_is_reported_and_synthetic_never_enables() {
    let root = repo("bench", 24);
    let index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
    // Without a pack a session reads the target module and three neighbours in full.
    // The verdicts below are fabricated, so they are synthetic, not evidence.
    let sessions: Vec<Recorded> = (0..24)
        .map(|i| Recorded {
            step: step(i),
            evidence: evidence(i),
            decisions: Vec::new(),
            files_read: (0..4)
                .map(|k| format!("src/m{}.rs", (i + k) % 24))
                .collect(),
            verified_baseline: true,
            verified_with_pack: true,
            source: SessionSource::Synthetic,
        })
        .collect();
    let c = compare(&index, &sessions, &Budget::default()).unwrap();
    // The measurement is reported (a real reduction would be visible), but a
    // synthetic comparison can never switch the feature on.
    println!(
        "TOKENS sessions={} recorded={} baseline={} pack={} ratio_permille={} verified {}->{}",
        c.sessions,
        c.recorded_sessions,
        c.baseline_tokens,
        c.pack_tokens,
        c.ratio_permille(),
        c.verified_baseline,
        c.verified_with_pack
    );
    assert!(
        c.pack_tokens < c.baseline_tokens,
        "the synthetic comparison still reports the token drop"
    );
    assert_eq!(c.recorded_sessions, 0);
    assert_eq!(c.verified_baseline, 0);
    assert_eq!(c.verified_with_pack, 0);
    assert!(
        !decide(&c).enabled,
        "synthetic verdicts must never enable the feature"
    );
    assert!(!Feature::default().enabled);
}

#[test]
fn caller_claimed_recorded_sessions_do_not_enable_without_authenticated_evidence() {
    let root = repo("bench-recorded", 24);
    let index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
    let sessions = |source: SessionSource| -> Vec<Recorded> {
        (0..24)
            .map(|i| Recorded {
                step: step(i),
                evidence: evidence(i),
                decisions: Vec::new(),
                files_read: (0..4)
                    .map(|k| format!("src/m{}.rs", (i + k) % 24))
                    .collect(),
                verified_baseline: true,
                verified_with_pack: true,
                source,
            })
            .collect()
    };
    let recorded = compare(
        &index,
        &sessions(SessionSource::Recorded),
        &Budget::default(),
    )
    .unwrap();
    assert_eq!(recorded.recorded_sessions, 24);
    assert_eq!(recorded.verified_baseline, 24);
    assert_eq!(recorded.verified_with_pack, 24);
    assert!(recorded.pack_tokens < recorded.baseline_tokens);
    assert!(!decide(&recorded).enabled);
    assert!(!Feature::from_comparison(&recorded).enabled);
    assert!(decide(&recorded).reason.contains("evidence unavailable"));

    // Even apparently qualifying numbers do not establish provenance.
    let few = Comparison {
        recorded_sessions: MIN_SESSIONS - 1,
        ..recorded.clone()
    };
    assert!(!decide(&few).enabled);
    // Lower verified completion also remains off.
    let fell = Comparison {
        verified_with_pack: recorded.verified_with_pack - 1,
        ..recorded.clone()
    };
    assert!(!decide(&fell).enabled);
    // No token drop keeps it off.
    let flat = Comparison {
        pack_tokens: recorded.baseline_tokens,
        ..recorded.clone()
    };
    assert!(!decide(&flat).enabled);
    // Synthetic sessions never enable, even when every other number lines up.
    let synthetic = compare(
        &index,
        &sessions(SessionSource::Synthetic),
        &Budget::default(),
    )
    .unwrap();
    assert!(synthetic.pack_tokens < synthetic.baseline_tokens);
    assert_eq!(synthetic.recorded_sessions, 0);
    assert!(!decide(&synthetic).enabled);
    assert!(!Feature::default().enabled);
}

#[test]
fn build_time_on_ten_thousand_files() {
    let root = temp("p40");
    for i in 0..10_000 {
        write(
            &root,
            &format!("d{}/f{i}.rs", i % 100),
            &format!("pub fn item_{i}() -> u32 {{ {i} }}\npub struct S{i};\n"),
        );
    }
    write(&root, "d0/target.rs", &module(7));
    let index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
    let st = step(7);
    let ev = evidence(7);
    let _ = build_pack(&index, &st, &[], &ev, &Budget::default()).unwrap();
    let t = Instant::now();
    let first = build_pack(&index, &st, &[], &ev, &Budget::default()).unwrap();
    let ms = t.elapsed().as_millis();
    println!(
        "P40 files={} pack_build_ms={ms} (target 300, release)",
        index.files().len()
    );
    let again = build_pack(&index, &st, &[], &ev, &Budget::default()).unwrap();
    assert_eq!(first.receipt.digest, again.receipt.digest);
    if !cfg!(debug_assertions) {
        assert!(ms <= 300, "pack build took {ms} ms");
    }
}

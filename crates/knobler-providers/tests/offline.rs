//! CORE-07 / AUT-05: the offline scenario on the local model. A run on the local adapter, its
//! history and its evidence are written to the real journal, reopened and read back, while the
//! sockets of the runtime are sampled for anything that is not loopback.
//!
//! Live (needs a running Ollama with a local model):
//!   cargo test -p knobler-providers --test offline -- --ignored --nocapture
//! `KNOBLER_REQUIRE_OFFLINE=1` also fails unless the machine really has no network.

use std::collections::BTreeSet;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use knobler_proto::{ProviderTurn, SessionSpec, Value};
use knobler_providers::Provider;
use knobler_providers::adapter::Adapter;
use knobler_providers::contract;
use knobler_providers::manifest::Manifest;
use knobler_providers::policy;
use knobler_providers::recording::Recording;
use knobler_store::{Change, EntityType, Payload, Store};

const PROJECT: &str = "offline-project";
const PROMPT: &str = "reply with the single word ok";
/// Long enough for the connection sampler to see the run.
const LIVE_PROMPT: &str = "count from 1 to 150, one number per line";
const HEBREW_NOTE: &str = "תרחיש לא מקוון";

fn manifest() -> Manifest {
    Manifest::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/ollama.json"))
        .unwrap()
}

/// Remote ends of every socket held by `ollama`, its model runner or this test and its children.
fn remote_hosts() -> Vec<String> {
    let me = std::process::id().to_string();
    let mut pids = BTreeSet::from([me.clone()]);
    for args in [
        ["-f", "ollama"],
        ["-f", "llama-server"],
        ["-P", me.as_str()],
    ] {
        if let Ok(out) = Command::new("pgrep").args(args).output() {
            pids.extend(
                String::from_utf8_lossy(&out.stdout)
                    .split_whitespace()
                    .map(String::from),
            );
        }
    }
    let list = pids.into_iter().collect::<Vec<_>>().join(",");
    let out = Command::new("lsof")
        .args(["-nP", "-a", "-i", "-p", &list])
        .output()
        .expect("lsof is needed to audit connections");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_once("->"))
        .map(|(_, rest)| rest.split_whitespace().next().unwrap_or("").to_string())
        .collect()
}

fn network_reachable() -> bool {
    ["1.1.1.1:443", "[2606:4700:4700::1111]:443"]
        .iter()
        .filter_map(|a| a.parse::<SocketAddr>().ok())
        .any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(2)).is_ok())
}

fn record(store: &mut Store, kind: EntityType, id: &str, rev: i64, event: &str, body: &[u8]) {
    let op = format!("op-{id}-{rev}");
    store
        .append(Change {
            project_id: PROJECT,
            entity_type: kind,
            entity_id: id,
            expected_rev: rev,
            kind: event,
            at: "2026-12-06T00:00:00Z",
            causation_op_id: &op,
            complete_step: false,
            payload: body,
            search_text: std::str::from_utf8(body).ok().filter(|t| t.len() < 4096),
        })
        .unwrap();
}

/// Run one turn on `adapter`, journal it, reopen the journal and prove nothing was lost.
fn scenario(mut adapter: Adapter, model: &str, prompt: &str, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("t66-offline-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    adapter
        .start_session(SessionSpec {
            grants: contract::grants(),
            provider: None,
            model: Some(model.into()),
            context_pack: None,
        })
        .expect("local adapter dispatches");
    adapter
        .send(ProviderTurn {
            content: prompt.into(),
            context_pack: None,
        })
        .expect("send");
    let events = adapter.stream_events();
    let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds.last(), Some(&"turn_done"), "{kinds:?}");
    assert!(
        !kinds.contains(&"error") && !kinds.contains(&"drift"),
        "{kinds:?}"
    );
    let answer: String = events
        .iter()
        .filter_map(|e| match e.payload.as_ref()?.get("text") {
            Some(Value::String(s)) => Some(s.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!answer.trim().is_empty(), "the model said nothing");

    let receipt = adapter.receipt();
    assert_eq!(receipt.executor, format!("ollama:{model}"));
    assert_eq!(receipt.billing, "included");
    // Larger than the inline limit, so the evidence goes through the attachment store.
    let evidence = format!("{receipt:?}\n{answer}\n").repeat(2000).into_bytes();

    {
        let mut store = Store::open(&dir).unwrap();
        record(
            &mut store,
            EntityType::Step,
            "step-1",
            0,
            "step.started",
            HEBREW_NOTE.as_bytes(),
        );
        record(
            &mut store,
            EntityType::Step,
            "step-1",
            1,
            "step.output",
            answer.as_bytes(),
        );
        record(
            &mut store,
            EntityType::Receipt,
            "receipt-1",
            0,
            "receipt.evidence",
            &evidence,
        );
    }

    let store = Store::open(&dir).unwrap();
    assert_eq!(store.audit_verify().unwrap(), 3);
    let history = store.events_after(0, 10).unwrap();
    assert_eq!(
        history.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
        ["step.started", "step.output", "receipt.evidence"]
    );
    assert_eq!(
        store.read_payload(&history[1].payload).unwrap(),
        answer.as_bytes()
    );
    assert!(matches!(history[2].payload, Payload::Attachment(_)));
    assert_eq!(store.read_payload(&history[2].payload).unwrap(), evidence);
    assert_eq!(store.search(PROJECT, "לא מקוון", 5).unwrap().len(), 1);
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
    answer
}

/// Always runs: the same scenario on the recorded session, no runtime and no network needed.
#[test]
fn offline_scenario_from_the_recording() {
    let rec = Recording::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../adapters/recordings/ollama.jsonl"),
    )
    .unwrap();
    let model = rec.model.clone().unwrap();
    assert_eq!(
        scenario(Adapter::replay(manifest(), rec), &model, PROMPT, "replay"),
        "ok"
    );
}

#[test]
#[ignore = "needs a running local Ollama"]
fn offline_scenario_on_the_local_model() {
    let model =
        std::env::var("KNOBLER_LOCAL_MODEL").unwrap_or_else(|_| "qwen2.5-coder:1.5b".into());
    let reachable = network_reachable();
    println!("network reachable: {reachable}");
    if std::env::var_os("KNOBLER_REQUIRE_OFFLINE").is_some() {
        assert!(!reachable, "disable the network and run again");
    }

    let done = Arc::new(AtomicBool::new(false));
    let stop = done.clone();
    let sampler = std::thread::spawn(move || {
        let (mut seen, mut samples) = (BTreeSet::new(), 0);
        while !stop.load(Ordering::SeqCst) {
            seen.extend(remote_hosts());
            samples += 1;
        }
        (seen, samples)
    });
    let answer = scenario(Adapter::live(manifest()), &model, LIVE_PROMPT, "live");
    done.store(true, Ordering::SeqCst);
    let (seen, samples) = sampler.join().unwrap();

    // The connectivity probe above is closed before sampling starts and is never in `seen`.
    let outbound: Vec<&String> = seen.iter().filter(|h| !policy::is_loopback(h)).collect();
    println!("answer lines: {}", answer.lines().count());
    println!("samples: {samples}; peers seen: {seen:?}");
    println!("outbound (non-loopback) connections: {outbound:?}");
    // An audit that saw nothing proves nothing: the call to the local daemon must be visible.
    assert!(
        seen.iter().any(|h| h.ends_with(":11434")),
        "the sampler missed the run: {seen:?}"
    );
    assert!(outbound.is_empty(), "{outbound:?}");
}

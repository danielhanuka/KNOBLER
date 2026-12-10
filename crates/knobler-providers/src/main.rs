//! `knobler-providers` command line: validate manifests, record a session, verify recordings.
//!
//!   knobler-providers manifests <dir>
//!   knobler-providers verify <manifest.json> <recording.jsonl>
//!   knobler-providers record <manifest.json> <out.jsonl> <model> <prompt>
//!   knobler-providers live <manifest.json> <model> <prompt>
//!   knobler-providers eligible <dir>

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use knobler_providers::Provider;
use knobler_providers::adapter::Adapter;
use knobler_providers::contract::{self, Check, passed};
use knobler_providers::manifest::Manifest;
use knobler_providers::policy;
use knobler_providers::recording::{Item, Recording};

fn manifests(dir: &Path) -> Result<Vec<Manifest>, String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    paths.iter().map(|p| Manifest::load(p)).collect()
}

fn print(label: &str, checks: &[Check]) -> bool {
    for c in checks {
        println!(
            "{label} {} {} {}",
            if c.ok { "PASS" } else { "FAIL" },
            c.name,
            c.detail
        );
    }
    let ok = passed(checks);
    println!("{label} {}", if ok { "SUITE PASS" } else { "SUITE FAIL" });
    ok
}

fn verify(manifest: &Manifest, rec: &Recording) -> bool {
    let (m, r) = (manifest.clone(), rec.clone());
    let (m2, r2) = (manifest.clone(), rec.clone());
    let prompt = rec.prompt.clone();
    let model = rec.model.clone();
    let a = print(
        &format!("{} replay[{}]", manifest.id, rec.origin),
        &contract::run(
            &mut || Box::new(Adapter::replay(m.clone(), r.clone())),
            &prompt,
            model.as_deref(),
        ),
    );
    let _ = (m2, r2);
    a
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["manifests", dir] => {
            for m in manifests(Path::new(dir))? {
                println!("{} binary={} billing={:?} eligible={} live={}", m.id, m.binary, m.billing.path, policy::dispatch_gate(&m).is_ok(), m.live);
            }
            Ok(true)
        }
        ["eligible", dir] => {
            let all = manifests(Path::new(dir))?;
            for m in policy::eligible(&all) {
                println!("{}", m.id);
            }
            Ok(true)
        }
        ["verify", manifest, rec] => {
            let m = Manifest::load(Path::new(manifest))?;
            let r = Recording::load(Path::new(rec))?;
            Ok(verify(&m, &r))
        }
        ["live", manifest, model, prompt] => {
            let m = Manifest::load(Path::new(manifest))?;
            let (m, model, prompt) = (m, model.to_string(), prompt.to_string());
            let id = m.id.clone();
            Ok(print(
                &format!("{id} live"),
                &contract::run(&mut || Box::new(Adapter::live(m.clone())), &prompt, Some(&model)),
            ))
        }
        ["record", manifest, out, model, prompt] => {
            let m = Manifest::load(Path::new(manifest))?;
            let rec = record(&m, model, prompt)?;
            std::fs::write(out, rec.to_jsonl()).map_err(|e| format!("{out}: {e}"))?;
            println!("recorded {} items to {out}", rec.items.len());
            let clean = rec.items.contains(&Item::Exit(0));
            if !clean {
                eprintln!("the session failed: this recording is not live proof");
            }
            Ok(clean)
        }
        _ => Err("usage: manifests|eligible <dir> | verify <manifest> <rec> | live <manifest> <model> <prompt> | record <manifest> <out> <model> <prompt>".into()),
    }
}

/// Run one real session through the same plumbing, capture raw lines, redact, return.
fn record(m: &Manifest, model: &str, prompt: &str) -> Result<Recording, String> {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    policy::dispatch_gate(m).map_err(|e| format!("dispatch blocked: {e:?}"))?;
    policy::model_gate(m, Some(model)).map_err(|e| format!("model blocked: {e:?}"))?;
    let argv = Manifest::expand(&m.start_argv, Some(model), prompt, "");
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    knobler_providers::adapter::scrub_command(&mut cmd, &m.env_strip);
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", argv[0]))?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    let err_thread = std::thread::spawn(move || {
        BufReader::new(stderr)
            .lines()
            .map_while(Result::ok)
            .collect::<Vec<_>>()
    });
    let mut items = Vec::new();
    for line in BufReader::new(child.stdout.take().ok_or("no stdout")?)
        .lines()
        .map_while(Result::ok)
    {
        items.push(Item::Line(
            knobler_providers::classify::Stream::Stdout,
            line,
        ));
    }
    for line in err_thread.join().unwrap_or_default() {
        items.push(Item::Line(
            knobler_providers::classify::Stream::Stderr,
            line,
        ));
    }
    let code = child
        .wait()
        .map_err(|e| e.to_string())?
        .code()
        .unwrap_or(-1);
    items.push(Item::Exit(code));
    let version = Adapter::live(m.clone()).capabilities().version;
    let recorded_at = Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    Ok(Recording {
        adapter: m.id.clone(),
        cli_version: version,
        origin: "recorded".into(),
        recorded_at,
        model: Some(model.into()),
        prompt: prompt.into(),
        items,
    }
    .redacted())
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

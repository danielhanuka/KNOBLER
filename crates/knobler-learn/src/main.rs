//! Offline technology-intelligence cycle.
//!
//! ```text
//! knobler-learn cycle --root DIR --scenario DIR [--now UNIX]
//! ```
//!
//! The scenario holds `catalog.txt` and `steps/<n>/<pin-id>.body`. Each step is
//! a conditional poll. Nothing here opens a socket or spends a provider quota.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use knobler_learn::intel::{
    Intel, IntelError, NoReplay, Pin, PinCatalog, ScriptedPage, ScriptedTransport, SourceKind,
    sha256_hex,
};

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() == Some("router-ab") {
        return router_ab();
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", error.hebrew());
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), IntelError> {
    let mut args = env::args().skip(1);
    if args.next().as_deref() != Some("cycle") {
        return Err(IntelError::Validation("catalog"));
    }
    let mut root = None;
    let mut scenario = None;
    let mut now = None;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(IntelError::Validation("catalog"))?;
        match flag.as_str() {
            "--root" => root = Some(PathBuf::from(value)),
            "--scenario" => scenario = Some(PathBuf::from(value)),
            "--now" => {
                now = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| IntelError::Validation("catalog"))?,
                );
            }
            _ => return Err(IntelError::Validation("catalog")),
        }
    }
    let root = root.ok_or(IntelError::Validation("catalog"))?;
    let scenario = scenario.ok_or(IntelError::Validation("catalog"))?;
    let now = now.unwrap_or(1_796_515_200);
    let catalog = load_catalog(&scenario.join("catalog.txt"))?;
    let mut intel = Intel::create(&root, catalog)?;
    let mut carried: Vec<(String, Vec<u8>)> = Vec::new();
    let mut steps: Vec<_> = fs::read_dir(scenario.join("steps"))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    steps.sort();
    for step in &steps {
        for pin in intel.catalog().pins() {
            let path = step.join(format!("{}.body", pin.id));
            if path.is_file() {
                let body = fs::read(&path)?;
                if let Some(slot) = carried.iter_mut().find(|(id, _)| id == &pin.id) {
                    slot.1 = body;
                } else {
                    carried.push((pin.id.clone(), body));
                }
            }
        }
        let mut transport = ScriptedTransport::default();
        for pin in intel.catalog().pins() {
            let body = carried
                .iter()
                .find(|(id, _)| id == &pin.id)
                .map(|(_, body)| body.clone())
                .ok_or(IntelError::Validation("catalog"))?;
            let digest = sha256_hex(&body);
            transport.pages.insert(
                pin.url.clone(),
                ScriptedPage {
                    etag: format!("\"{}\"", &digest[..16]),
                    body,
                },
            );
        }
        let report = intel.run_cycle(&transport, &NoReplay, now)?;
        println!("POLLED {}", report.polled);
        println!("BASELINED {}", report.baselined);
        println!("NOT_MODIFIED {}", report.not_modified);
        println!("ALERTS {}", report.alerts_queued);
        if !report.errors.is_empty() {
            return Err(IntelError::Transport {
                code: "status",
                detail: report.errors[0].code.into(),
            });
        }
        for change in &report.changes {
            println!(
                "CHANGE {} {} {} {}",
                change.pin_id,
                change.token_before,
                change.token_after,
                change.evidence_sha256.as_deref().unwrap_or("-")
            );
            println!("HEBREW");
            print!("{}", change.hebrew);
            println!("END");
        }
    }
    let brief = intel.weekly_brief(now)?;
    println!("BRIEF {}", brief.week);
    print!("{}", brief.text);
    println!("END");
    println!("PENDING_ALERTS {}", intel.phone_alerts().len());
    Ok(())
}

fn load_catalog(path: &std::path::Path) -> Result<PinCatalog, IntelError> {
    let text = fs::read_to_string(path)?;
    let mut pins = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 10 {
            return Err(IntelError::Validation("catalog"));
        }
        let optional = |index: usize| {
            let value = fields[index];
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        };
        pins.push(Pin {
            id: fields[0].to_string(),
            kind: SourceKind::parse(fields[1]).ok_or(IntelError::Validation("catalog"))?,
            url: fields[2].to_string(),
            decision_id: optional(3),
            license: optional(4),
            commit: optional(5),
            version: optional(6),
            protocol: optional(7),
            package: optional(8),
            provider: optional(9),
        });
    }
    PinCatalog::new(pins)
}

/// `knobler-learn router-ab OUTCOMES.tsv BASELINE.tsv ZERO_COST_ADAPTERS` where BASELINE.tsv has
/// `family<TAB>adapter` lines and the adapters are comma separated. Offline replay only.
fn router_ab() -> ExitCode {
    use knobler_learn::router::{BenchConfig, evaluate, parse_tasks};
    let args: Vec<String> = env::args().skip(2).collect();
    if args.len() != 3 {
        eprintln!("usage: knobler-learn router-ab OUTCOMES.tsv BASELINE.tsv ADAPTERS");
        return ExitCode::from(2);
    }
    let read = |p: &str| fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let result = (|| {
        let tasks = parse_tasks(&read(&args[0])?)?;
        let baselines = read(&args[1])?
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(f, a)| (f.to_string(), a.to_string()))
            .collect();
        let adapters: Vec<String> = args[2].split(',').map(str::to_string).collect();
        Ok::<_, String>(evaluate(&tasks, &baselines, &adapters, &BenchConfig::default()))
    })();
    match result {
        Ok(report) => {
            println!("{}", report.render());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

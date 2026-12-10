//! `knobler-mcp-client`: KNOBLER's pinned MCP client for external tool servers over stdio.
//!
//! Connects using pinned MCP `2026-07-28` (`server/discover`) or compatibility `2025-11-25`
//! (`initialize`), optionally gates outbound tool calls through `knobler-policy` and
//! `knobler-store`, and tags every returned tool output as tainted with provenance.

use std::{
    collections::BTreeSet,
    env,
    path::PathBuf,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

use knobler_mcp::{McpClient, PeerInfo, PolicyConfig, StdioTransport};
use knobler_proto::{Object, Value, Wire};
use knobler_store::Store;
use knoblerd::iso;

enum Action {
    Discover,
    ListTools,
    CallTool { name: String, args_json: Option<String> },
    Probe,
}

struct Options {
    name: String,
    mode: String,
    store: Option<PathBuf>,
    policy: Option<PathBuf>,
    now: Option<u64>,
    tainted: bool,
    action: Action,
    command: Vec<String>,
}

fn usage() -> ExitCode {
    eprintln!(
        "שימוש: {} [--name ID] [--mode auto|2026-07-28|2025-11-25] [--store DIR --policy FILE] [--now SECS] [--tainted] <discover|list-tools|call-tool NAME [JSON_ARGS]|probe> -- <CMD> [ARGS...]",
        iso("knobler-mcp-client")
    );
    ExitCode::from(64)
}

fn parse_args() -> Option<Options> {
    let raw: Vec<String> = env::args().skip(1).collect();
    let sep = raw.iter().position(|arg| arg == "--")?;
    let head = &raw[..sep];
    let command = raw[sep + 1..].to_vec();
    if command.is_empty() {
        return None;
    }

    let mut name = "external".to_string();
    let mut mode = "auto".to_string();
    let mut store = None;
    let mut policy = None;
    let mut now = None;
    let mut tainted = false;
    let mut idx = 0usize;
    while idx < head.len() {
        match head[idx].as_str() {
            "--name" => {
                name = head.get(idx + 1)?.clone();
                idx += 2;
            }
            "--mode" => {
                mode = head.get(idx + 1)?.clone();
                idx += 2;
            }
            "--store" => {
                store = Some(PathBuf::from(head.get(idx + 1)?));
                idx += 2;
            }
            "--policy" => {
                policy = Some(PathBuf::from(head.get(idx + 1)?));
                idx += 2;
            }
            "--now" => {
                now = Some(head.get(idx + 1)?.parse().ok()?);
                idx += 2;
            }
            "--tainted" => {
                tainted = true;
                idx += 1;
            }
            "--help" | "-h" => return None,
            _ => break,
        }
    }
    let sub = head.get(idx)?.as_str();
    let action = match sub {
        "discover" if idx + 1 == head.len() => Action::Discover,
        "list-tools" if idx + 1 == head.len() => Action::ListTools,
        "probe" if idx + 1 == head.len() => Action::Probe,
        "call-tool" => {
            let tool_name = head.get(idx + 1)?.clone();
            let args_json = head.get(idx + 2).cloned();
            if idx + 3 < head.len() {
                return None;
            }
            Action::CallTool {
                name: tool_name,
                args_json,
            }
        }
        _ => return None,
    };
    if store.is_some() != policy.is_some() {
        return None;
    }
    Some(Options {
        name,
        mode,
        store,
        policy,
        now,
        tainted,
        action,
        command,
    })
}

fn connect<T: knobler_mcp::Transport>(
    client: &mut McpClient<T>,
    mode: &str,
) -> Result<(), String> {
    match mode {
        "auto" => client.connect_auto().map(|_| ()).map_err(|e| e.to_string()),
        "2026-07-28" => client
            .connect_stateless()
            .map(|_| ())
            .map_err(|e| e.to_string()),
        "2025-11-25" => client
            .connect_stateful()
            .map(|_| ())
            .map_err(|e| e.to_string()),
        other => Err(format!("unsupported --mode '{other}'")),
    }
}

fn main() -> ExitCode {
    let Some(options) = parse_args() else {
        return usage();
    };
    let arg_refs: Vec<&str> = options.command[1..].iter().map(String::as_str).collect();
    let transport = match StdioTransport::spawn(&options.command[0], &arg_refs) {
        Ok(t) => t,
        Err(err) => {
            eprintln!(
                "לא ניתן להפעיל את שרת ה-MCP החיצוני {} ({}). דבר לא השתנה.",
                iso(&options.command[0]),
                iso(err)
            );
            return ExitCode::from(1);
        }
    };
    let mut client = McpClient::new(
        transport,
        options.name.clone(),
        PeerInfo {
            name: "knobler-mcp-client".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
    );

    let exit_code = match options.action {
        Action::Probe => {
            let now = options.now.unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            });
            let status = client.probe(now);
            println!("{}", status.encode().to_json());
            if status.current_failure.is_none() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Action::Discover => match connect(&mut client, &options.mode) {
            Ok(()) => {
                let mut out = Object::new();
                out.insert(
                    "protocolVersion".into(),
                    client
                        .mode()
                        .map_or(Value::Null, |m| Value::String(m.version().into())),
                );
                out.insert(
                    "serverInfo".into(),
                    client
                        .server_info()
                        .map_or(Value::Null, PeerInfo::encode),
                );
                println!("{}", Value::Object(out).to_json());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("כשל בחיבור MCP: {}", iso(err));
                ExitCode::from(1)
            }
        },
        Action::ListTools => match connect(&mut client, &options.mode)
            .and_then(|()| client.list_tools().map_err(|e| e.to_string()))
        {
            Ok(tools) => {
                let mut out = Object::new();
                out.insert(
                    "tools".into(),
                    Value::Array(tools.iter().map(|t| t.encode()).collect()),
                );
                println!("{}", Value::Object(out).to_json());
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("כשל בקריאת רשימת כלים: {}", iso(err));
                ExitCode::from(1)
            }
        },
        Action::CallTool { name, args_json } => {
            let arguments = match args_json {
                None => Object::new(),
                Some(raw) => match Value::parse(&raw).and_then(|v| Object::decode(&v)) {
                    Ok(obj) => obj,
                    Err(err) => {
                        eprintln!("פרמטרי JSON לא תקינים ({}). דבר לא בוצע.", iso(err));
                        let _ = client.shutdown();
                        return ExitCode::from(64);
                    }
                },
            };
            if let Err(err) = connect(&mut client, &options.mode) {
                eprintln!("כשל בחיבור MCP: {}", iso(err));
                let _ = client.shutdown();
                return ExitCode::from(1);
            }
            let call_res = if let (Some(store_path), Some(policy_path)) =
                (&options.store, &options.policy)
            {
                let mut store = match Store::open(store_path) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("לא ניתן לפתוח יומן ביקורת ({}). דבר לא בוצע.", iso(err));
                        let _ = client.shutdown();
                        return ExitCode::from(1);
                    }
                };
                let cfg = match PolicyConfig::from_file(policy_path) {
                    Ok(c) => c,
                    Err(err) => {
                        eprintln!("לא ניתן לטעון מדיניות ({}). דבר לא בוצע.", iso(err));
                        let _ = client.shutdown();
                        return ExitCode::from(1);
                    }
                };
                let mut gate = cfg.into_gate(options.now);
                client.call_tool_under_policy(
                    &mut store,
                    &mut gate,
                    &name,
                    arguments,
                    &BTreeSet::new(),
                    1,
                    options.tainted,
                )
            } else {
                client.call_tool(&name, arguments)
            };
            match call_res {
                Ok(output) => {
                    let mut out = Object::new();
                    out.insert("tainted".into(), Value::Bool(output.tainted));
                    out.insert("provenance".into(), Value::String(output.provenance));
                    out.insert("result".into(), output.result.encode());
                    println!("{}", Value::Object(out).to_json());
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("קריאת הכלי נכשלה: {}", iso(err));
                    ExitCode::from(1)
                }
            }
        }
    };

    let _ = client.shutdown();
    exit_code
}

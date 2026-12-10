//! `knobler-mcp-server`: exposes KNOBLER tools as a policy-gated MCP server over stdio.
//!
//! Pinned to MCP `2026-07-28` (primary stateless core) with `2025-11-25` stateful stdio
//! compatibility. Every `tools/call` is authorized by `knobler-policy` and logged in
//! `knobler-store`'s hash-chained audit journal.

use std::{
    env, io,
    path::PathBuf,
    process::ExitCode,
};

use knobler_mcp::{McpServer, PolicyConfig};
use knobler_store::Store;
use knoblerd::iso;

struct Options {
    store: PathBuf,
    policy: PathBuf,
    now: Option<u64>,
}

fn usage() -> ExitCode {
    eprintln!(
        "שימוש: {} --store DIR --policy FILE [--now UNIX_SECS]",
        iso("knobler-mcp-server")
    );
    ExitCode::from(64)
}

fn parse_args() -> Option<Options> {
    let mut store = None;
    let mut policy = None;
    let mut now = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--store" => store = Some(PathBuf::from(args.next()?)),
            "--policy" => policy = Some(PathBuf::from(args.next()?)),
            "--now" => now = Some(args.next()?.parse().ok()?),
            "--help" | "-h" => return None,
            _ => return None,
        }
    }
    Some(Options {
        store: store?,
        policy: policy?,
        now,
    })
}

fn main() -> ExitCode {
    let Some(options) = parse_args() else {
        return usage();
    };
    let store = match Store::open(&options.store) {
        Ok(store) => store,
        Err(err) => {
            eprintln!(
                "לא ניתן לפתוח את יומן KNOBLER בנתיב {} ({}). השרת לא הופעל. בדקו את נתיב האחסון ותקינותו.",
                iso(options.store.display()),
                iso(err)
            );
            return ExitCode::from(1);
        }
    };
    let policy_config = match PolicyConfig::from_file(&options.policy) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!(
                "לא ניתן לטעון את קובץ המדיניות {} ({}). השרת לא הופעל. תקנו את קובץ ההרשאות.",
                iso(options.policy.display()),
                iso(err)
            );
            return ExitCode::from(1);
        }
    };
    let gate = policy_config.into_gate(options.now);
    let mut server = McpServer::with_default_tools(store, gate);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    if let Err(err) = server.serve_io(&mut reader, &mut writer) {
        eprintln!(
            "שגיאת קלט/פלט בשרת {} ({}). החיבור נסגר.",
            iso("knobler-mcp-server"),
            iso(err)
        );
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

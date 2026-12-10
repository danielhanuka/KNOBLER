//! `workspace.*` KCP family (MAC-04, MAC-08): terminals, files, search, Git, LSP.
//!
//! Workspaces are keyed by `project_id`, bound to a directory with
//! `workspace.open`, and owned by the daemon: closing a client connection
//! touches nothing here, so terminals and their scrollback survive it. The
//! family is local-socket only; web sessions are refused by the caller.

use std::{collections::BTreeMap, path::PathBuf};

use knobler_proto::{Object, Value};
use knobler_workspace::{
    Error, Result,
    files::{self, Watcher},
    git,
    lsp::Broker,
    pty,
    search::{self, Options},
};

const READ_CHUNK: usize = 48 * 1024;
const MAX_WRITE: usize = 64 * 1024;

struct Workspace {
    root: PathBuf,
    ptys: pty::Manager,
    watcher: Watcher,
    lsp: Broker,
}

#[derive(Default)]
pub struct Service {
    projects: BTreeMap<String, Workspace>,
}

pub fn handles(method: &str) -> bool {
    method.starts_with("workspace.")
}

fn text(v: impl Into<String>) -> Value {
    Value::String(v.into())
}
fn num(n: impl ToString) -> Value {
    Value::Number(n.to_string())
}
fn strings(items: Vec<String>) -> Value {
    Value::Array(items.into_iter().map(Value::String).collect())
}

struct Args<'a>(&'a Object);

impl Args<'_> {
    fn str(&self, key: &str) -> Result<&str> {
        match self.0.get(key) {
            Some(Value::String(s)) => Ok(s),
            _ => Err(Error::Invalid(format!("missing text field {key}"))),
        }
    }
    fn opt_str(&self, key: &str) -> Option<&str> {
        match self.0.get(key) {
            Some(Value::String(s)) => Some(s),
            _ => None,
        }
    }
    fn u64(&self, key: &str) -> Result<u64> {
        match self.0.get(key) {
            Some(Value::Number(n)) => n
                .parse()
                .map_err(|_| Error::Invalid(format!("bad number {key}"))),
            _ => Err(Error::Invalid(format!("missing number field {key}"))),
        }
    }
    fn opt_u64(&self, key: &str, default: u64) -> u64 {
        self.u64(key).unwrap_or(default)
    }
    fn bool(&self, key: &str) -> bool {
        matches!(self.0.get(key), Some(Value::Bool(true)))
    }
    fn list(&self, key: &str) -> Vec<String> {
        match self.0.get(key) {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| {
                    if let Value::String(s) = v {
                        Some(s.clone())
                    } else {
                        None
                    }
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl Service {
    pub fn call(&mut self, project: &str, method: &str, payload: &Object) -> Result<Object> {
        let args = Args(payload);
        let mut out = Object::new();
        if method == "workspace.open" {
            let root = PathBuf::from(args.str("root")?);
            if !root.is_absolute() || !root.is_dir() {
                return Err(Error::Invalid("root must be an absolute directory".into()));
            }
            let root = root.canonicalize()?;
            // Reopening the same root keeps terminals; a new root replaces the workspace.
            if self.projects.get(project).is_none_or(|w| w.root != root) {
                self.projects.insert(
                    project.to_owned(),
                    Workspace {
                        root: root.clone(),
                        ptys: pty::Manager::default(),
                        watcher: Watcher::default(),
                        lsp: Broker::new(root.clone()),
                    },
                );
            }
            out.insert("root".into(), text(root.to_string_lossy()));
            return Ok(out);
        }
        let ws = self
            .projects
            .get_mut(project)
            .ok_or_else(|| Error::NotFound("workspace is not open; call workspace.open".into()))?;
        match method {
            "workspace.pty.start" => {
                let cwd = knobler_workspace::confine(&ws.root, args.opt_str("cwd").unwrap_or(""))?;
                let id = ws.ptys.start(
                    &cwd,
                    &args.list("argv"),
                    args.opt_u64("rows", 24).clamp(1, 500) as u16,
                    args.opt_u64("cols", 80).clamp(1, 1000) as u16,
                )?;
                out.insert("id".into(), text(id));
            }
            "workspace.pty.write" => {
                let data = args.str("data")?;
                if data.len() > MAX_WRITE {
                    return Err(Error::Invalid("input too large".into()));
                }
                ws.ptys.write(args.str("id")?, data.as_bytes())?;
            }
            "workspace.pty.read" => {
                let limit =
                    (args.opt_u64("limit", READ_CHUNK as u64) as usize).clamp(1, READ_CHUNK);
                let chunk = ws
                    .ptys
                    .read(args.str("id")?, args.opt_u64("from", 0), limit)?;
                out.insert("text".into(), text(chunk.text));
                out.insert("next".into(), num(chunk.next));
                out.insert("start".into(), num(chunk.start));
                out.insert("exit".into(), chunk.exit.map_or(Value::Null, num));
            }
            "workspace.pty.resize" => ws.ptys.resize(
                args.str("id")?,
                args.u64("rows")?.clamp(1, 500) as u16,
                args.u64("cols")?.clamp(1, 1000) as u16,
            )?,
            "workspace.pty.list" => {
                let list = ws
                    .ptys
                    .list()
                    .into_iter()
                    .map(|i| {
                        let mut o = Object::new();
                        o.insert("id".into(), text(i.id));
                        o.insert("title".into(), text(i.title));
                        o.insert("pid".into(), num(i.pid));
                        o.insert("end".into(), num(i.end));
                        o.insert("exit".into(), i.exit.map_or(Value::Null, num));
                        Value::Object(o)
                    })
                    .collect();
                out.insert("terminals".into(), Value::Array(list));
            }
            "workspace.pty.close" => ws.ptys.close(args.str("id")?)?,
            "workspace.files.tree" => {
                let list = files::tree(&ws.root, args.opt_str("path").unwrap_or(""))?
                    .into_iter()
                    .map(|e| {
                        let mut o = Object::new();
                        o.insert("name".into(), text(e.name));
                        o.insert("dir".into(), Value::Bool(e.dir));
                        o.insert("size".into(), num(e.size));
                        Value::Object(o)
                    })
                    .collect();
                out.insert("entries".into(), Value::Array(list));
            }
            "workspace.files.watch" => {
                let changes = ws.watcher.poll(&ws.root);
                out.insert("baseline".into(), Value::Bool(changes.baseline));
                out.insert("created".into(), strings(changes.created));
                out.insert("modified".into(), strings(changes.modified));
                out.insert("removed".into(), strings(changes.removed));
            }
            "workspace.search" => {
                let (hits, truncated) = search::search(
                    &ws.root,
                    args.str("query")?,
                    &Options {
                        case_sensitive: args.bool("case_sensitive"),
                        max_hits: args.opt_u64("max", 200).clamp(1, 1000) as usize,
                    },
                )?;
                let hits = hits
                    .into_iter()
                    .map(|h| {
                        let mut o = Object::new();
                        o.insert("path".into(), text(h.path));
                        o.insert("line".into(), num(h.line));
                        o.insert("column".into(), num(h.column));
                        o.insert("text".into(), text(h.text));
                        Value::Object(o)
                    })
                    .collect();
                out.insert("hits".into(), Value::Array(hits));
                out.insert("truncated".into(), Value::Bool(truncated));
            }
            "workspace.git.status" => {
                let list = git::status(&ws.root)?
                    .into_iter()
                    .map(|s| {
                        let mut o = Object::new();
                        o.insert("path".into(), text(s.path));
                        o.insert("staged".into(), text(s.staged));
                        o.insert("unstaged".into(), text(s.unstaged));
                        Value::Object(o)
                    })
                    .collect();
                out.insert("files".into(), Value::Array(list));
            }
            "workspace.git.hunks" => {
                let list = git::hunks(&ws.root, args.str("path")?, args.bool("staged"))?
                    .into_iter()
                    .enumerate()
                    .map(|(index, h)| {
                        let mut o = Object::new();
                        o.insert("index".into(), num(index));
                        o.insert("header".into(), text(h.header));
                        o.insert("text".into(), text(h.text));
                        Value::Object(o)
                    })
                    .collect();
                out.insert("hunks".into(), Value::Array(list));
            }
            "workspace.git.stage_hunk" => {
                git::stage_hunk(&ws.root, args.str("path")?, args.u64("index")? as usize)?
            }
            "workspace.git.stage" => git::stage(&ws.root, args.str("path")?)?,
            "workspace.git.unstage" => git::unstage(&ws.root, args.str("path")?)?,
            "workspace.lsp.configure" => {
                ws.lsp.configure(args.str("ext")?, args.list("command"))?
            }
            "workspace.lsp.definition" => {
                let found = ws.lsp.definition(
                    args.str("path")?,
                    args.u64("line")?,
                    args.u64("character")?,
                )?;
                let list = found
                    .into_iter()
                    .map(|l| {
                        let mut o = Object::new();
                        o.insert("path".into(), text(l.path));
                        o.insert("line".into(), num(l.line));
                        o.insert("character".into(), num(l.character));
                        o.insert("source".into(), text(l.source));
                        Value::Object(o)
                    })
                    .collect();
                out.insert("locations".into(), Value::Array(list));
            }
            "workspace.lsp.diagnostics" => {
                out.insert(
                    "diagnostics".into(),
                    Value::Array(ws.lsp.diagnostics(args.str("path")?)?),
                );
            }
            _ => return Err(Error::Invalid("unknown workspace method".into())),
        }
        Ok(out)
    }
}

pub type Shared = std::sync::Arc<std::sync::Mutex<Service>>;

/// Answers a `workspace.*` envelope read from the local socket, or returns
/// `None` when the line is some other family. Uses its own lock, so a slow
/// language server never stalls the store.
pub fn intercept(service: &Shared, line: &str) -> Option<String> {
    use knobler_proto::{
        Command, ErrorData, ErrorKind, ErrorResponse, RpcError, SuccessResponse, Wire,
    };
    let value = Value::parse(line).ok()?;
    let command = Command::decode(&value).ok()?;
    if !handles(&command.method) {
        return None;
    }
    let params = &command.params;
    let well_formed = command.jsonrpc == "2.0"
        && params
            .schema
            .strip_prefix("0.")
            .is_some_and(|m| !m.is_empty() && m.bytes().all(|b| b.is_ascii_digit()))
        && !params.project_id.is_empty()
        && params.project_id.len() <= 4096
        && !params.op_id.is_empty()
        && params.op_id.len() <= 4096;
    let empty = Object::new();
    let outcome = if well_formed {
        match service.lock() {
            Ok(mut service) => service
                .call(
                    &params.project_id,
                    &command.method,
                    params.payload.as_ref().unwrap_or(&empty),
                )
                .map_err(|e| e.to_string()),
            Err(_) => Err("workspace service poisoned".into()),
        }
    } else {
        Err("malformed envelope".into())
    };
    let reply = match outcome {
        Ok(result) => SuccessResponse {
            jsonrpc: "2.0".into(),
            id: command.id,
            result,
        }
        .encode(),
        Err(detail) => {
            let kind = ErrorKind::Invalid;
            ErrorResponse {
                jsonrpc: "2.0".into(),
                id: command.id,
                error: RpcError {
                    code: crate::rpc::error_code(kind),
                    message: format!(
                        "{} {}",
                        crate::rpc::error_message(kind),
                        knoblerd::iso(detail)
                    ),
                    data: ErrorData {
                        kind,
                        current_rev: None,
                    },
                },
            }
            .encode()
        }
    };
    Some(reply.to_json())
}

//! Language-server broker: one stdio server per language, spoken to with
//! Content-Length framed JSON-RPC. Go-to-definition falls back to a lexical
//! declaration search when no server is configured or it cannot answer, and the
//! result says which source produced it.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

use knobler_proto::{Object, Value};

use crate::{Error, Result, confine, relative, skipped_dir};

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: String,
    /// 0-based, as in LSP.
    pub line: u64,
    pub character: u64,
    pub source: &'static str,
}

#[derive(Default)]
struct Inbox {
    responses: HashMap<i64, Value>,
    diagnostics: BTreeMap<String, Value>,
    closed: bool,
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    inbox: Arc<(Mutex<Inbox>, Condvar)>,
    next_id: i64,
    versions: HashMap<String, i64>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn number(n: impl ToString) -> Value {
    Value::Number(n.to_string())
}

fn string(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn obj(items: Vec<(&str, Value)>) -> Value {
    Value::Object(
        items
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect::<Object>(),
    )
}

fn uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn from_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(String::from_utf8(out).ok()?))
}

fn send(stdin: &mut ChildStdin, message: &Value) -> Result<()> {
    let body = message.to_json();
    write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    stdin.flush()?;
    Ok(())
}

fn reader_loop(stdout: impl Read, inbox: Arc<(Mutex<Inbox>, Condvar)>) {
    let mut reader = BufReader::new(stdout);
    loop {
        let mut length = None;
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    inbox.0.lock().unwrap().closed = true;
                    inbox.1.notify_all();
                    return;
                }
                Ok(_) => {}
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.strip_prefix("Content-Length:") {
                length = value.trim().parse::<usize>().ok();
            }
        }
        let Some(length) = length.filter(|l| *l <= 64 << 20) else {
            continue;
        };
        let mut body = vec![0u8; length];
        if reader.read_exact(&mut body).is_err() {
            inbox.0.lock().unwrap().closed = true;
            inbox.1.notify_all();
            return;
        }
        let Ok(Value::Object(message)) = Value::parse(&String::from_utf8_lossy(&body)) else {
            continue;
        };
        let mut state = inbox.0.lock().unwrap();
        match (message.get("id"), message.get("method")) {
            (Some(Value::Number(id)), None) => {
                if let Ok(id) = id.parse::<i64>() {
                    state.responses.insert(id, Value::Object(message));
                }
            }
            (None, Some(Value::String(method))) if method == "textDocument/publishDiagnostics" => {
                if let Some(Value::Object(params)) = message.get("params") {
                    if let (Some(Value::String(u)), Some(d)) =
                        (params.get("uri"), params.get("diagnostics"))
                    {
                        state.diagnostics.insert(u.clone(), d.clone());
                    }
                }
            }
            _ => {}
        }
        drop(state);
        inbox.1.notify_all();
    }
}

impl Server {
    fn spawn(root: &Path, argv: &[String]) -> Result<Self> {
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| Error::Unavailable(format!("language server {}: {e}", argv[0])))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let inbox: Arc<(Mutex<Inbox>, Condvar)> = Arc::default();
        let thread_inbox = inbox.clone();
        thread::spawn(move || reader_loop(stdout, thread_inbox));
        let mut server = Self {
            child,
            stdin,
            inbox,
            next_id: 0,
            versions: HashMap::new(),
        };
        let root_uri = uri(&root.canonicalize()?);
        server.request(
            "initialize",
            obj(vec![
                ("processId", number(std::process::id())),
                ("rootUri", string(&root_uri)),
                (
                    "capabilities",
                    obj(vec![(
                        "textDocument",
                        obj(vec![(
                            "definition",
                            obj(vec![("linkSupport", Value::Bool(false))]),
                        )]),
                    )]),
                ),
            ]),
            REQUEST_TIMEOUT * 3,
        )?;
        server.notify("initialized", obj(vec![]))?;
        Ok(server)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        send(
            &mut self.stdin,
            &obj(vec![
                ("jsonrpc", string("2.0")),
                ("method", string(method)),
                ("params", params),
            ]),
        )
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        send(
            &mut self.stdin,
            &obj(vec![
                ("jsonrpc", string("2.0")),
                ("id", number(id)),
                ("method", string(method)),
                ("params", params),
            ]),
        )?;
        let deadline = Instant::now() + timeout;
        let (lock, cvar) = &*self.inbox;
        let mut state = lock.lock().unwrap();
        loop {
            if let Some(Value::Object(mut response)) = state.responses.remove(&id) {
                if response.contains_key("error") {
                    return Err(Error::Unavailable(format!(
                        "{method} refused by the language server"
                    )));
                }
                return Ok(response.remove("result").unwrap_or(Value::Null));
            }
            if state.closed {
                return Err(Error::Unavailable("language server exited".into()));
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Unavailable(format!("{method} timed out")));
            }
            state = cvar.wait_timeout(state, deadline - now).unwrap().0;
        }
    }

    fn sync_document(&mut self, path: &Path, language: &str) -> Result<String> {
        let text = fs::read_to_string(path)?;
        let u = uri(path);
        let version = self.versions.get(&u).copied().unwrap_or(0) + 1;
        self.versions.insert(u.clone(), version);
        if version == 1 {
            self.notify(
                "textDocument/didOpen",
                obj(vec![(
                    "textDocument",
                    obj(vec![
                        ("uri", string(&u)),
                        ("languageId", string(language)),
                        ("version", number(version)),
                        ("text", Value::String(text)),
                    ]),
                )]),
            )?;
        } else {
            self.notify(
                "textDocument/didChange",
                obj(vec![
                    (
                        "textDocument",
                        obj(vec![("uri", string(&u)), ("version", number(version))]),
                    ),
                    (
                        "contentChanges",
                        Value::Array(vec![obj(vec![("text", Value::String(text))])]),
                    ),
                ]),
            )?;
        }
        Ok(u)
    }
}

/// Declaration keywords for the lexical fallback.
const DECLARATIONS: &[&str] = &[
    "fn",
    "struct",
    "enum",
    "trait",
    "type",
    "const",
    "static",
    "mod",
    "union",
    "def",
    "class",
    "function",
    "func",
    "interface",
    "let",
    "var",
    "protocol",
    "extension",
];

pub struct Broker {
    root: PathBuf,
    commands: BTreeMap<String, Vec<String>>,
    servers: HashMap<String, Server>,
}

fn language_of(ext: &str) -> &'static str {
    match ext {
        "rs" => "rust",
        "py" => "python",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" | "mjs" => "javascript",
        "go" => "go",
        "swift" => "swift",
        _ => "plaintext",
    }
}

fn default_command(ext: &str) -> Option<Vec<String>> {
    let argv: &[&str] = match ext {
        "rs" => &["rust-analyzer"],
        "py" => &["pyright-langserver", "--stdio"],
        "ts" | "tsx" | "js" | "jsx" => &["typescript-language-server", "--stdio"],
        "go" => &["gopls"],
        "swift" => &["sourcekit-lsp"],
        _ => return None,
    };
    Some(argv.iter().map(|s| (*s).to_owned()).collect())
}

impl Broker {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            commands: BTreeMap::new(),
            servers: HashMap::new(),
        }
    }

    /// Overrides the server command for a file extension; restarts it on next use.
    pub fn configure(&mut self, ext: &str, argv: Vec<String>) -> Result<()> {
        if argv.is_empty() || ext.is_empty() {
            return Err(Error::Invalid("extension and command required".into()));
        }
        self.servers.remove(ext);
        self.commands.insert(ext.to_owned(), argv);
        Ok(())
    }

    fn server(&mut self, ext: &str) -> Result<&mut Server> {
        if !self.servers.contains_key(ext) {
            let argv = self
                .commands
                .get(ext)
                .cloned()
                .or_else(|| default_command(ext))
                .ok_or_else(|| Error::Unavailable("no language server for this file".into()))?;
            let server = Server::spawn(&self.root, &argv)?;
            self.servers.insert(ext.to_owned(), server);
        }
        Ok(self.servers.get_mut(ext).unwrap())
    }

    fn drop_if_dead(&mut self, ext: &str) {
        if self
            .servers
            .get(ext)
            .is_some_and(|s| s.inbox.0.lock().unwrap().closed)
        {
            self.servers.remove(ext);
        }
    }

    /// Go-to-definition at 0-based `line`/`character` of `rel`.
    pub fn definition(&mut self, rel: &str, line: u64, character: u64) -> Result<Vec<Location>> {
        let path = confine(&self.root, rel)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_owned();
        let via_server = self.lsp_definition(&path, &ext, line, character);
        self.drop_if_dead(&ext);
        match via_server {
            Ok(found) if !found.is_empty() => Ok(found),
            _ => lexical_definition(&self.root, &path, line, character),
        }
    }

    fn lsp_definition(
        &mut self,
        path: &Path,
        ext: &str,
        line: u64,
        character: u64,
    ) -> Result<Vec<Location>> {
        let root = self.root.clone();
        let server = self.server(ext)?;
        let u = server.sync_document(path, language_of(ext))?;
        let result = server.request(
            "textDocument/definition",
            obj(vec![
                ("textDocument", obj(vec![("uri", string(&u))])),
                (
                    "position",
                    obj(vec![
                        ("line", number(line)),
                        ("character", number(character)),
                    ]),
                ),
            ]),
            REQUEST_TIMEOUT,
        )?;
        let items = match result {
            Value::Array(items) => items,
            Value::Null => Vec::new(),
            single => vec![single],
        };
        let mut found = Vec::new();
        for item in items {
            let Value::Object(item) = item else { continue };
            // Location or LocationLink.
            let target = item.get("uri").or_else(|| item.get("targetUri"));
            let range = item
                .get("range")
                .or_else(|| item.get("targetSelectionRange"));
            let (Some(Value::String(target)), Some(Value::Object(range))) = (target, range) else {
                continue;
            };
            let Some(Value::Object(start)) = range.get("start") else {
                continue;
            };
            let num = |key: &str| match start.get(key) {
                Some(Value::Number(n)) => n.parse().unwrap_or(0),
                _ => 0,
            };
            let Some(path) = from_uri(target) else {
                continue;
            };
            // Targets outside the project (std library, registry sources) are shown by absolute path.
            let shown =
                relative(&root, &path).unwrap_or_else(|| path.to_string_lossy().into_owned());
            found.push(Location {
                path: shown,
                line: num("line"),
                character: num("character"),
                source: "lsp",
            });
        }
        Ok(found)
    }

    /// Latest diagnostics published by the server for `rel` (empty if none yet).
    pub fn diagnostics(&mut self, rel: &str) -> Result<Vec<Value>> {
        let path = confine(&self.root, rel)?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_owned();
        let result = (|| {
            let server = self.server(&ext)?;
            let u = server.sync_document(&path, language_of(&ext))?;
            // Servers publish asynchronously after a sync; give them a short window.
            let deadline = Instant::now() + Duration::from_millis(1500);
            let (lock, cvar) = &*server.inbox;
            let mut state = lock.lock().unwrap();
            while !state.diagnostics.contains_key(&u) && Instant::now() < deadline {
                state = cvar
                    .wait_timeout(state, Duration::from_millis(100))
                    .unwrap()
                    .0;
            }
            Ok(match state.diagnostics.get(&u) {
                Some(Value::Array(items)) => items.clone(),
                _ => Vec::new(),
            })
        })();
        self.drop_if_dead(&ext);
        result
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The identifier covering `character` (a character index) in `line`.
pub fn word_at(line: &str, character: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut at = character.min(chars.len());
    if at == chars.len() || !is_word(chars[at]) {
        if at > 0 && is_word(chars[at - 1]) {
            at -= 1;
        } else {
            return None;
        }
    }
    let (mut a, mut b) = (at, at);
    while a > 0 && is_word(chars[a - 1]) {
        a -= 1;
    }
    while b < chars.len() && is_word(chars[b]) {
        b += 1;
    }
    Some(chars[a..b].iter().collect())
}

/// Finds `keyword NAME` declarations of the identifier under the cursor,
/// current file first, then the rest of the project.
pub fn lexical_definition(
    root: &Path,
    file: &Path,
    line: u64,
    character: u64,
) -> Result<Vec<Location>> {
    let text = fs::read_to_string(file)?;
    let current = text.lines().nth(line as usize).unwrap_or("");
    let word = word_at(current, character as usize)
        .ok_or_else(|| Error::Invalid("no identifier at this position".into()))?;
    let mut found = Vec::new();
    let mut files = vec![file.to_path_buf()];
    collect_files(root, &mut files, 4000);
    let mut seen = std::collections::HashSet::new();
    files.retain(|p| seen.insert(p.clone()));
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for (index, content) in text.lines().enumerate() {
            if let Some(column) = declaration_column(content, &word) {
                let shown =
                    relative(root, &path).unwrap_or_else(|| path.to_string_lossy().into_owned());
                found.push(Location {
                    path: shown,
                    line: index as u64,
                    character: column as u64,
                    source: "lexical",
                });
            }
        }
        if found.len() >= 20 {
            break;
        }
    }
    Ok(found)
}

fn declaration_column(line: &str, word: &str) -> Option<usize> {
    let tokens: Vec<(usize, &str)> = {
        let mut out = Vec::new();
        let mut start = None;
        for (i, c) in line
            .char_indices()
            .chain(std::iter::once((line.len(), ' ')))
        {
            match (is_word(c), start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    out.push((s, &line[s..i]));
                    start = None;
                }
                _ => {}
            }
        }
        out
    };
    tokens.windows(2).find_map(|pair| {
        (DECLARATIONS.contains(&pair[0].1) && pair[1].1 == word)
            .then(|| line[..pair[1].0].chars().count())
    })
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, limit: usize) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut items: Vec<_> = read.flatten().collect();
    items.sort_by_key(|i| i.file_name());
    for item in items {
        if out.len() >= limit {
            return;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let Ok(meta) = fs::symlink_metadata(item.path()) else {
            continue;
        };
        if meta.is_dir() {
            if !skipped_dir(&name) {
                collect_files(&item.path(), out, limit);
            }
        } else if meta.is_file() && meta.len() < (1 << 20) {
            out.push(item.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_and_declaration_matching() {
        assert_eq!(
            word_at("let x = compute(1);", 10).as_deref(),
            Some("compute")
        );
        assert_eq!(word_at("a + b", 1), Some("a".into()));
        assert_eq!(
            declaration_column("pub async fn compute(x: u8)", "compute"),
            Some(13)
        );
        assert_eq!(declaration_column("compute(1)", "compute"), None);
    }

    #[test]
    fn uri_round_trip() {
        let p = Path::new("/tmp/a b/é.rs");
        assert_eq!(from_uri(&uri(p)).as_deref(), Some(p));
    }

    #[test]
    fn lexical_fallback_resolves_across_files() {
        let dir = std::env::temp_dir().join(format!("kw-lsp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), "pub fn compute() -> u8 { 1 }\n").unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() {\n    compute();\n}\n").unwrap();
        let mut broker = Broker::new(dir.clone());
        broker
            .configure("rs", vec!["/nonexistent-lsp".into()])
            .unwrap();
        let found = broker.definition("src/main.rs", 1, 6).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].path.as_str(), found[0].line, found[0].source),
            ("src/lib.rs", 0, "lexical")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

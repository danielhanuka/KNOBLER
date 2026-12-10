//! Rebuildable repository index: files, content hashes, symbols and an
//! inverted term index used to rank excerpts for a step.
//!
//! The index is a cache. It can be deleted at any time and rebuilt from the
//! working tree; a rebuild yields the same [`RepoIndex::digest`] for the same
//! content. [`RepoIndex::refresh`] keeps a warm index current by re-reading
//! only files whose size or modification time changed, and pack building
//! re-hashes every excerpted file, so a stale entry can never leak into a
//! pack unnoticed.
//!
//! Never indexed: symbolic links (they could leave the root), version
//! control and build directories, and files whose names look like secrets
//! (`.env*`, keys, certificates, credential files). The secret egress guard
//! (SEC-13) still scans every pack at the dispatch boundary.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::digest::{FieldHasher, sha256_hex};
use crate::symbols::{Symbol, extract};
use crate::terms::{add_word, term_counts, words};

const SKIP_DIRS: &[&str] = &[
    ".build", ".git", ".hg", ".jj", ".knobler", ".next", ".svn", ".venv", "DerivedData", "Pods",
    "__pycache__", "build", "dist", "node_modules", "target",
];

const BINARY_EXT: &[&str] = &[
    "a", "bin", "bmp", "class", "db", "dll", "dylib", "exe", "gif", "gz", "heic", "icns", "ico",
    "jar", "jpeg", "jpg", "mov", "mp3", "mp4", "o", "otf", "pdf", "png", "rlib", "so", "sqlite",
    "tar", "tgz", "ttf", "wasm", "webp", "woff", "woff2", "xz", "zip", "zst",
];

/// File names that may hold credentials and are never indexed.
pub fn secret_like(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".env"
        || lower.starts_with(".env.")
        || lower.starts_with("id_rsa")
        || lower.starts_with("id_ed25519")
        || lower.starts_with("id_ecdsa")
        || lower.starts_with("credentials")
        || matches!(lower.as_str(), ".netrc" | ".npmrc" | ".pypirc" | ".git-credentials")
        || [".pem", ".key", ".p12", ".pfx", ".keychain", ".keychain-db", ".mobileprovision"]
            .iter()
            .any(|ext| lower.ends_with(ext))
}

/// Index limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexOptions {
    /// Larger files are hashed but not tokenized or excerpted.
    pub max_file_bytes: u64,
    /// Most frequent distinct terms kept per file.
    pub max_terms_per_file: usize,
    /// Worker threads for (re)analysis; 0 means the available parallelism.
    pub threads: usize,
}

impl Default for IndexOptions {
    fn default() -> Self {
        Self {
            max_file_bytes: 512 * 1024,
            max_terms_per_file: 4000,
            threads: 0,
        }
    }
}

/// One indexed file. `mtime_ns` is only a cache key; the digest covers
/// paths and content hashes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    /// Path relative to the root, `/`-separated.
    pub path: String,
    pub size: u64,
    pub mtime_ns: u128,
    pub sha256: String,
    pub lines: u32,
    /// UTF-8 text within the size limit (only text files are ranked).
    pub text: bool,
    pub symbols: Vec<Symbol>,
}

/// What a refresh changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshStats {
    pub unchanged: usize,
    pub changed: usize,
    pub added: usize,
    pub removed: usize,
}

/// Entries the walk left out, by reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skipped {
    pub symlinks: usize,
    pub non_utf8_names: usize,
    pub secret_like: usize,
    pub unreadable: usize,
}

/// Why an indexed file could not be read for a pack.
#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    /// The file's content no longer matches the index: refresh first.
    Stale(String),
    /// Binary or over the size limit.
    NotText(String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "read failed: {e}"),
            Self::Stale(p) => write!(f, "index is stale for {p}"),
            Self::NotText(p) => write!(f, "{p} is not indexed text"),
        }
    }
}

struct Analyzed {
    entry: FileEntry,
    terms: Vec<(String, u16)>,
}

struct Walked {
    rel: String,
    abs: PathBuf,
    size: u64,
    mtime_ns: u128,
}

/// The repository index.
pub struct RepoIndex {
    root: PathBuf,
    opts: IndexOptions,
    files: Vec<FileEntry>,
    file_terms: Vec<Vec<(u32, u16)>>,
    vocab: Vec<String>,
    vocab_ids: HashMap<String, u32>,
    postings: Vec<Vec<(u32, u16)>>,
    symbol_map: HashMap<String, Vec<(u32, u32)>>,
    text_files: u32,
    skipped: Skipped,
    digest: String,
}

fn mtime_ns(meta: &Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos())
}

fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i > 0 => name[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn walk(root: &Path, skipped: &mut Skipped) -> io::Result<Vec<Walked>> {
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if rel.is_empty() => return Err(e),
            Err(_) => {
                skipped.unreadable += 1;
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                skipped.unreadable += 1;
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                skipped.non_utf8_names += 1;
                continue;
            };
            let Ok(meta) = entry.path().symlink_metadata() else {
                skipped.unreadable += 1;
                continue;
            };
            let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if meta.file_type().is_symlink() {
                skipped.symlinks += 1;
            } else if meta.is_dir() {
                if !SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((entry.path(), child_rel));
                }
            } else if meta.is_file() {
                if secret_like(&name) {
                    skipped.secret_like += 1;
                    continue;
                }
                out.push(Walked {
                    rel: child_rel,
                    abs: entry.path(),
                    size: meta.len(),
                    mtime_ns: mtime_ns(&meta),
                });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

fn hash_stream(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub(crate) fn count_lines(text: &str) -> u32 {
    let n = text.bytes().filter(|&b| b == b'\n').count()
        + usize::from(!text.is_empty() && !text.ends_with('\n'));
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn analyze(w: &Walked, opts: &IndexOptions) -> io::Result<Analyzed> {
    let mut entry = FileEntry {
        path: w.rel.clone(),
        size: w.size,
        mtime_ns: w.mtime_ns,
        sha256: String::new(),
        lines: 0,
        text: false,
        symbols: Vec::new(),
    };
    let ext = extension(&w.rel);
    if w.size > opts.max_file_bytes {
        entry.sha256 = hash_stream(&w.abs)?;
        return Ok(Analyzed { entry, terms: Vec::new() });
    }
    let bytes = fs::read(&w.abs)?;
    entry.size = bytes.len() as u64;
    entry.sha256 = sha256_hex(&bytes);
    let binary = BINARY_EXT.contains(&ext.as_str()) || bytes.iter().take(8192).any(|&b| b == 0);
    let text = if binary { None } else { std::str::from_utf8(&bytes).ok() };
    let Some(text) = text else {
        return Ok(Analyzed { entry, terms: Vec::new() });
    };
    entry.text = true;
    entry.lines = count_lines(text);
    entry.symbols = extract(&ext, text);
    let mut counts = term_counts(text);
    for word in words(&w.rel.replace(['/', '.', '-'], " ")) {
        add_word(&word, &mut counts, 3);
    }
    let mut terms: Vec<(String, u32)> = counts.into_iter().collect();
    if terms.len() > opts.max_terms_per_file {
        terms.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        terms.truncate(opts.max_terms_per_file);
        terms.sort_by(|a, b| a.0.cmp(&b.0));
    }
    let terms = terms
        .into_iter()
        .map(|(t, c)| (t, u16::try_from(c).unwrap_or(u16::MAX)))
        .collect();
    Ok(Analyzed { entry, terms })
}

fn analyze_all(items: &[&Walked], opts: &IndexOptions) -> Vec<Option<Analyzed>> {
    let threads = if opts.threads == 0 {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    } else {
        opts.threads
    };
    if threads <= 1 || items.len() < 64 {
        return items.iter().map(|w| analyze(w, opts).ok()).collect();
    }
    let chunk = items.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|w| analyze(w, opts).ok()).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '%' => out.push_str("%25"),
            '\t' => out.push_str("%09"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("%09", "\t").replace("%0A", "\n").replace("%0D", "\r").replace("%25", "%")
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("context index: {msg}"))
}

const SAVE_HEADER: &str = "knobler-context-index 1";

impl RepoIndex {
    /// Builds the index from scratch.
    pub fn build(root: &Path, opts: IndexOptions) -> io::Result<Self> {
        let mut index = Self::empty(root, opts);
        index.refresh()?;
        Ok(index)
    }

    fn empty(root: &Path, opts: IndexOptions) -> Self {
        Self {
            root: root.to_path_buf(),
            opts,
            files: Vec::new(),
            file_terms: Vec::new(),
            vocab: Vec::new(),
            vocab_ids: HashMap::new(),
            postings: Vec::new(),
            symbol_map: HashMap::new(),
            text_files: 0,
            skipped: Skipped::default(),
            digest: FieldHasher::new("knobler-context-index/1").finish(),
        }
    }

    fn intern(&mut self, term: String) -> u32 {
        if let Some(&id) = self.vocab_ids.get(&term) {
            return id;
        }
        let id = u32::try_from(self.vocab.len()).unwrap_or(u32::MAX);
        self.vocab.push(term.clone());
        self.vocab_ids.insert(term, id);
        id
    }

    /// Brings the index up to date with the working tree. Files whose size
    /// and modification time are unchanged are not re-read.
    pub fn refresh(&mut self) -> io::Result<RefreshStats> {
        let mut skipped = Skipped::default();
        let walked = walk(&self.root, &mut skipped)?;
        let mut stats = RefreshStats::default();
        let old: HashMap<&str, usize> = self
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| (f.path.as_str(), i))
            .collect();
        let mut reuse: Vec<Option<usize>> = Vec::with_capacity(walked.len());
        let mut todo: Vec<&Walked> = Vec::new();
        for w in &walked {
            match old.get(w.rel.as_str()) {
                Some(&i) if self.files[i].size == w.size && self.files[i].mtime_ns == w.mtime_ns => {
                    stats.unchanged += 1;
                    reuse.push(Some(i));
                }
                Some(_) => {
                    stats.changed += 1;
                    reuse.push(None);
                    todo.push(w);
                }
                None => {
                    stats.added += 1;
                    reuse.push(None);
                    todo.push(w);
                }
            }
        }
        stats.removed = self.files.len() - stats.unchanged - stats.changed;
        if stats.changed == 0 && stats.added == 0 && stats.removed == 0 {
            self.skipped = skipped;
            return Ok(stats);
        }
        let mut fresh = Vec::with_capacity(todo.len());
        for batch in todo.chunks(1024) {
            for analyzed in analyze_all(batch, &self.opts) {
                match analyzed {
                    Some(a) => {
                        let ids = a.terms.into_iter().map(|(t, c)| (self.intern(t), c)).collect();
                        fresh.push(Some((a.entry, ids)));
                    }
                    None => fresh.push(None),
                }
            }
        }
        let mut fresh = fresh.into_iter();
        let mut files = Vec::with_capacity(walked.len());
        let mut file_terms = Vec::with_capacity(walked.len());
        for slot in reuse {
            match slot {
                Some(i) => {
                    files.push(self.files[i].clone());
                    file_terms.push(std::mem::take(&mut self.file_terms[i]));
                }
                None => match fresh.next().flatten() {
                    Some((entry, ids)) => {
                        files.push(entry);
                        file_terms.push(ids);
                    }
                    None => skipped.unreadable += 1,
                },
            }
        }
        self.files = files;
        self.file_terms = file_terms;
        self.skipped = skipped;
        self.rebuild_derived();
        Ok(stats)
    }

    fn rebuild_derived(&mut self) {
        let mut postings: Vec<Vec<(u32, u16)>> = vec![Vec::new(); self.vocab.len()];
        let mut symbol_map: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
        let mut hasher = FieldHasher::new("knobler-context-index/1");
        let mut text_files = 0u32;
        for (fi, (file, terms)) in self.files.iter().zip(&self.file_terms).enumerate() {
            let fi = u32::try_from(fi).unwrap_or(u32::MAX);
            hasher.field("path", file.path.as_bytes());
            hasher.field("sha256", file.sha256.as_bytes());
            text_files += u32::from(file.text);
            for &(tid, tf) in terms {
                postings[tid as usize].push((fi, tf));
            }
            for (si, sym) in file.symbols.iter().enumerate() {
                symbol_map
                    .entry(sym.name.to_lowercase())
                    .or_default()
                    .push((fi, u32::try_from(si).unwrap_or(u32::MAX)));
            }
        }
        self.postings = postings;
        self.symbol_map = symbol_map;
        self.text_files = text_files;
        self.digest = hasher.finish();
    }

    /// Repository-state digest: SHA-256 over every indexed path and content
    /// hash in path order.
    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn options(&self) -> &IndexOptions {
        &self.opts
    }

    /// Indexed files in path order.
    pub fn files(&self) -> &[FileEntry] {
        &self.files
    }

    /// Index of `path` in [`Self::files`].
    pub fn position(&self, path: &str) -> Option<usize> {
        self.files.binary_search_by(|f| f.path.as_str().cmp(path)).ok()
    }

    pub fn text_files(&self) -> u32 {
        self.text_files
    }

    pub fn skipped(&self) -> Skipped {
        self.skipped
    }

    /// `(file position, term frequency)` for `term`, in file order.
    pub fn postings(&self, term: &str) -> &[(u32, u16)] {
        self.vocab_ids
            .get(term)
            .map_or(&[], |&id| self.postings[id as usize].as_slice())
    }

    /// `(file position, symbol position)` of symbols named `name`
    /// (case-insensitive), in file order.
    pub fn symbols_named(&self, name: &str) -> &[(u32, u32)] {
        self.symbol_map
            .get(&name.to_lowercase())
            .map_or(&[], Vec::as_slice)
    }

    /// Reads an indexed text file and checks it still matches the index.
    pub fn read_verified(&self, position: usize) -> Result<String, ReadError> {
        let file = &self.files[position];
        if !file.text {
            return Err(ReadError::NotText(file.path.clone()));
        }
        let mut abs = self.root.clone();
        abs.extend(file.path.split('/'));
        let bytes = fs::read(&abs).map_err(ReadError::Io)?;
        if sha256_hex(&bytes) != file.sha256 {
            return Err(ReadError::Stale(file.path.clone()));
        }
        String::from_utf8(bytes).map_err(|_| ReadError::Stale(file.path.clone()))
    }

    /// Writes the index to `path` (a cache; safe to delete).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut out = String::new();
        out.push_str(SAVE_HEADER);
        out.push('\n');
        out.push_str(&format!("D\t{}\n", self.digest));
        for (file, terms) in self.files.iter().zip(&self.file_terms) {
            out.push_str(&format!(
                "F\t{}\t{}\t{}\t{}\t{}\t{}\n",
                escape(&file.path),
                file.size,
                file.mtime_ns,
                file.sha256,
                file.lines,
                u8::from(file.text)
            ));
            for s in &file.symbols {
                out.push_str(&format!("S\t{}\t{}\t{}\t{}\n", escape(&s.kind), s.line, s.end, escape(&s.name)));
            }
            if !terms.is_empty() {
                let mut sorted: Vec<(&str, u16)> =
                    terms.iter().map(|&(t, c)| (self.vocab[t as usize].as_str(), c)).collect();
                sorted.sort_unstable();
                out.push('T');
                for (t, c) in sorted {
                    out.push_str(&format!("\t{t} {c}"));
                }
                out.push('\n');
            }
        }
        let tmp = path.with_extension("tmp");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&tmp, out)?;
        fs::rename(&tmp, path)
    }

    /// Loads a saved index for `root`. Any inconsistency is an error; the
    /// caller then rebuilds with [`Self::build`]. Call [`Self::refresh`]
    /// afterwards to pick up changes made since the save.
    pub fn load(root: &Path, path: &Path, opts: IndexOptions) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        if lines.next() != Some(SAVE_HEADER) {
            return Err(bad("unknown header"));
        }
        let stored = lines
            .next()
            .and_then(|l| l.strip_prefix("D\t"))
            .ok_or_else(|| bad("missing digest"))?
            .to_owned();
        let mut index = Self::empty(root, opts);
        let num = |s: Option<&str>| -> io::Result<u128> {
            s.and_then(|v| v.parse().ok()).ok_or_else(|| bad("bad number"))
        };
        for line in lines {
            let mut fields = line.split('\t');
            match fields.next() {
                Some("F") => {
                    let path = unescape(fields.next().ok_or_else(|| bad("path"))?);
                    let size = u64::try_from(num(fields.next())?).map_err(|_| bad("size"))?;
                    let mtime_ns = num(fields.next())?;
                    let sha256 = fields.next().ok_or_else(|| bad("sha"))?.to_owned();
                    let lines = u32::try_from(num(fields.next())?).map_err(|_| bad("lines"))?;
                    let text = fields.next() == Some("1");
                    if index.files.last().is_some_and(|f| f.path >= path) {
                        return Err(bad("files out of order"));
                    }
                    index.files.push(FileEntry { path, size, mtime_ns, sha256, lines, text, symbols: Vec::new() });
                    index.file_terms.push(Vec::new());
                }
                Some("S") => {
                    let kind = unescape(fields.next().ok_or_else(|| bad("kind"))?);
                    let line = u32::try_from(num(fields.next())?).map_err(|_| bad("line"))?;
                    let end = u32::try_from(num(fields.next())?).map_err(|_| bad("end"))?;
                    let name = unescape(fields.next().ok_or_else(|| bad("name"))?);
                    index
                        .files
                        .last_mut()
                        .ok_or_else(|| bad("symbol before file"))?
                        .symbols
                        .push(Symbol { name, kind, line, end });
                }
                Some("T") => {
                    if index.file_terms.is_empty() {
                        return Err(bad("terms before file"));
                    }
                    let mut ids = Vec::new();
                    for pair in fields {
                        let (t, c) = pair.split_once(' ').ok_or_else(|| bad("term"))?;
                        let c: u16 = c.parse().map_err(|_| bad("term count"))?;
                        ids.push((index.intern(t.to_owned()), c));
                    }
                    *index.file_terms.last_mut().ok_or_else(|| bad("terms"))? = ids;
                }
                _ => return Err(bad("unknown record")),
            }
        }
        index.rebuild_derived();
        if index.digest != stored {
            return Err(bad("digest mismatch"));
        }
        Ok(index)
    }
}

/// Lowercase term frequencies of a file as a map (testing and diagnostics).
pub fn file_terms(index: &RepoIndex, position: usize) -> BTreeMap<String, u16> {
    index.file_terms[position]
        .iter()
        .map(|&(t, c)| (index.vocab[t as usize].clone(), c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "knobler-context-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn build_refresh_save_load() {
        let root = temp_dir("index");
        write(&root, "src/lib.rs", "pub fn parse_goal() {}\n");
        write(&root, "src/goal.rs", "pub struct Goal;\n");
        write(&root, ".env", "TOKEN=x\n");
        write(&root, "target/debug/x.rs", "fn hidden() {}\n");
        write(&root, "img.png", "\0\0\0");
        let mut index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let paths: Vec<&str> = index.files().iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["img.png", "src/goal.rs", "src/lib.rs"]);
        assert_eq!(index.skipped().secret_like, 1);
        assert_eq!(index.text_files(), 2);
        assert_eq!(index.symbols_named("PARSE_GOAL").len(), 1);
        assert!(!index.postings("goal").is_empty());
        let first = index.digest().to_owned();

        let cache = root.join(".knobler/index.txt");
        index.save(&cache).unwrap();
        let loaded = RepoIndex::load(&root, &cache, IndexOptions::default()).unwrap();
        assert_eq!(loaded.digest(), first);
        assert_eq!(loaded.postings("goal"), index.postings("goal"));

        let stats = index.refresh().unwrap();
        assert_eq!(stats, RefreshStats { unchanged: 3, ..RefreshStats::default() });
        write(&root, "src/goal.rs", "pub struct Goal { id: u32 }\n");
        write(&root, "src/new.rs", "fn n() {}\n");
        let stats = index.refresh().unwrap();
        assert_eq!((stats.changed, stats.added, stats.removed), (1, 1, 0));
        assert_ne!(index.digest(), first);
        let rebuilt = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        assert_eq!(rebuilt.digest(), index.digest());
        fs::remove_file(root.join("src/new.rs")).unwrap();
        assert_eq!(index.refresh().unwrap().removed, 1);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn stale_read_is_detected() {
        let root = temp_dir("stale");
        write(&root, "a.rs", "fn a() {}\n");
        let index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        assert!(index.read_verified(0).is_ok());
        write(&root, "a.rs", "fn b() {}\n");
        assert!(matches!(index.read_verified(0), Err(ReadError::Stale(_))));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn corrupt_cache_is_refused() {
        let root = temp_dir("corrupt");
        write(&root, "a.rs", "fn a() {}\n");
        let index = RepoIndex::build(&root, IndexOptions::default()).unwrap();
        let cache = root.join("c.txt");
        index.save(&cache).unwrap();
        let text = fs::read_to_string(&cache).unwrap().replace("a.rs", "b.rs");
        fs::write(&cache, text).unwrap();
        assert!(RepoIndex::load(&root, &cache, IndexOptions::default()).is_err());
        fs::remove_dir_all(&root).unwrap();
    }
}

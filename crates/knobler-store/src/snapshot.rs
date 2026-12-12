use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};

use crate::{Error, Hash, Result, Store, cas, verify};

const JOURNAL: &str = "journal.sqlite3";
const ATTACHMENTS: &str = "attachments";
const MANIFEST: &str = "manifest.txt";
const HARNESS: &str = "harness";
const HARNESS_MANIFEST: &str = "harness-manifest.txt";
const MEMORY: &str = "memory.sqlite3";
/// Version line of a journal-only export. Restore rejects any other version
/// for this layout.
pub const EXPORT_FORMAT: &str = "KNOBLER export v1";
/// Journal, attachments, harness trees and the memory database.
pub const EXPORT_FORMAT_V2: &str = "KNOBLER export v2";
/// Credential classes that are never exported because they live only in the
/// Keychain or Secure Enclave of the original machine.
const ALWAYS_REPAIR: [&str; 2] = ["provider-sign-ins", "device-keys"];
/// Upper bound on manifest size read during restore.
const MAX_MANIFEST: u64 = 16 * 1024 * 1024;
const MAX_HARNESS_FILES: usize = 4096;
const MAX_HARNESS_FILE: u64 = 1024 * 1024;
const MAX_CANONICAL: u64 = 1024 * 1024;
const MAX_MEMORY: u64 = 512 * 1024 * 1024;
const MAX_DEPTH: usize = 16;

/// Content inventory of a data root or an export. Equal inventories mean equal
/// event counts, an equal hash-chain head and equal attachment sets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Inventory {
    pub events: i64,
    pub head_hash: Hash,
    /// Referenced attachments, sorted by content hash, with their byte sizes.
    pub attachments: Vec<(Hash, u64)>,
    /// Credentials the owner must re-pair after restore. The export holds none of them.
    pub re_pair: Vec<String>,
}

/// One regular file under `harness/` (`global/…`, `project/…` or `state/…`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BundleFile {
    pub path: String,
    pub sha256: Hash,
    pub bytes: u64,
}

/// Parsed `manifest.txt` of an export directory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExportManifest {
    pub format: String,
    pub journal_sha256: Hash,
    pub inventory: Inventory,
    /// Lowercase SHA-256 of `harness-manifest.txt`. For a bundle built from the
    /// effective manifest, this is the registry digest. Absent in export v1.
    pub harness_digest: Option<String>,
    pub harness_manifest_bytes: Option<u64>,
    pub harness_files: Vec<BundleFile>,
    pub memory_sha256: Option<Hash>,
    pub memory_bytes: Option<u64>,
}

/// Harness trees and memory database included in an export v2 archive.
///
/// `canonical` is the effective harness manifest text. Export records the
/// SHA-256 of those exact bytes. `memory` is the SQLite file the memory crate
/// opens; the archive stores an online backup, not the live WAL.
pub struct Bundle<'a> {
    pub global: &'a Path,
    pub project: &'a Path,
    pub state: &'a Path,
    pub canonical: &'a str,
    pub memory: &'a Path,
}

impl ExportManifest {
    fn render(&self) -> String {
        if self.format == EXPORT_FORMAT_V2 {
            self.render_v2()
        } else {
            self.render_v1()
        }
    }

    fn render_v1(&self) -> String {
        let inv = &self.inventory;
        let mut text = format!(
            "{}\nsha256 {JOURNAL} {}\nevents {}\nhead {}\n",
            self.format,
            cas::name(&self.journal_sha256),
            inv.events,
            cas::name(&inv.head_hash)
        );
        for (hash, size) in &inv.attachments {
            text.push_str(&format!("attachment {} {size}\n", cas::name(hash)));
        }
        for item in &inv.re_pair {
            text.push_str(&format!("re-pair {item}\n"));
        }
        text.push_str("credentials 0\n");
        text
    }

    fn render_v2(&self) -> String {
        let inv = &self.inventory;
        let digest = self.harness_digest.as_deref().unwrap_or("");
        let canonical_bytes = self.harness_manifest_bytes.unwrap_or(0);
        let memory_hash = self.memory_sha256.unwrap_or([0; 32]);
        let memory_bytes = self.memory_bytes.unwrap_or(0);
        let mut text = format!(
            "{}\nsha256 {JOURNAL} {}\nevents {}\nhead {}\n",
            self.format,
            cas::name(&self.journal_sha256),
            inv.events,
            cas::name(&inv.head_hash)
        );
        for (hash, size) in &inv.attachments {
            text.push_str(&format!("attachment {} {size}\n", cas::name(hash)));
        }
        for file in &self.harness_files {
            text.push_str(&format!(
                "harness {} {} {}\n",
                file.path,
                cas::name(&file.sha256),
                file.bytes
            ));
        }
        text.push_str(&format!(
            "harness-manifest {digest} {canonical_bytes}\nmemory {} {memory_bytes}\n",
            cas::name(&memory_hash)
        ));
        for item in &inv.re_pair {
            text.push_str(&format!("re-pair {item}\n"));
        }
        text.push_str("credentials 0\n");
        text
    }

    /// Read and parse an export's manifest without trusting it.
    pub fn read(export: &Path) -> Result<Self> {
        let path = export.join(MANIFEST);
        if !fs::symlink_metadata(&path)?.is_file() || fs::metadata(&path)?.len() > MAX_MANIFEST {
            return Err(Error::Integrity("archive manifest"));
        }
        let text = String::from_utf8(fs::read(&path)?)
            .map_err(|_| Error::Integrity("archive manifest"))?;
        let bad = || Error::Integrity("archive manifest");
        let mut lines = text.lines();
        let format = lines.next().ok_or_else(bad)?.to_owned();
        let manifest = if format == EXPORT_FORMAT {
            parse_v1(format, &mut lines)?
        } else if format == EXPORT_FORMAT_V2 {
            parse_v2(format, &mut lines)?
        } else {
            return Err(Error::Integrity("archive version"));
        };
        if lines.next().is_some() || manifest.render() != text {
            return Err(bad());
        }
        Ok(manifest)
    }
}

fn parse_v1(format: String, lines: &mut std::str::Lines<'_>) -> Result<ExportManifest> {
    let bad = || Error::Integrity("archive manifest");
    let journal_sha256 = parse_hash(&field(lines.next(), &format!("sha256 {JOURNAL} "))?)?;
    let events = field(lines.next(), "events ")?.parse().map_err(|_| bad())?;
    let head_hash = parse_hash(&field(lines.next(), "head ")?)?;
    let (attachments, re_pair, terminated) = finish_v1(lines)?;
    if !terminated {
        return Err(bad());
    }
    Ok(v1_manifest(
        format,
        journal_sha256,
        events,
        head_hash,
        attachments,
        re_pair,
    ))
}

/// Attachments (hash, size), re-pair lines, and whether the manifest was terminated.
type ManifestTail = (Vec<(Hash, u64)>, Vec<String>, bool);

fn finish_v1(lines: &mut std::str::Lines<'_>) -> Result<ManifestTail> {
    let bad = || Error::Integrity("archive manifest");
    let mut attachments = Vec::new();
    let mut re_pair = Vec::new();
    let mut terminated = false;
    for line in lines.by_ref() {
        if terminated {
            return Err(bad());
        }
        if let Some(rest) = line.strip_prefix("attachment ") {
            if !re_pair.is_empty() {
                return Err(bad());
            }
            let (hash, size) = split_hash_size(rest)?;
            attachments.push((hash, size));
        } else if let Some(item) = line.strip_prefix("re-pair ") {
            re_pair.push(item.to_owned());
        } else if line == "credentials 0" {
            terminated = true;
        } else {
            return Err(bad());
        }
    }
    Ok((attachments, re_pair, terminated))
}

fn parse_v2(format: String, lines: &mut std::str::Lines<'_>) -> Result<ExportManifest> {
    let bad = || Error::Integrity("archive manifest");
    let journal_sha256 = parse_hash(&field(lines.next(), &format!("sha256 {JOURNAL} "))?)?;
    let events = field(lines.next(), "events ")?.parse().map_err(|_| bad())?;
    let head_hash = parse_hash(&field(lines.next(), "head ")?)?;
    let mut attachments = Vec::new();
    let mut harness_files = Vec::new();
    let mut harness_digest = None;
    let mut harness_manifest_bytes = None;
    let mut memory_sha256 = None;
    let mut memory_bytes = None;
    let mut re_pair = Vec::new();
    let mut terminated = false;
    for line in lines.by_ref() {
        if terminated {
            return Err(bad());
        }
        if let Some(rest) = line.strip_prefix("attachment ") {
            if !harness_files.is_empty() || harness_digest.is_some() || !re_pair.is_empty() {
                return Err(bad());
            }
            let (hash, size) = split_hash_size(rest)?;
            attachments.push((hash, size));
        } else if let Some(rest) = line.strip_prefix("harness ") {
            if harness_digest.is_some() || !re_pair.is_empty() {
                return Err(bad());
            }
            let (path, rest) = rest.split_once(' ').ok_or_else(bad)?;
            if !valid_harness_path(path) {
                return Err(bad());
            }
            if harness_files
                .last()
                .is_some_and(|prev: &BundleFile| prev.path.as_str() >= path)
            {
                return Err(bad());
            }
            let (hash, size) = split_hash_size(rest)?;
            if size > MAX_HARNESS_FILE {
                return Err(bad());
            }
            harness_files.push(BundleFile {
                path: path.to_owned(),
                sha256: hash,
                bytes: size,
            });
        } else if let Some(rest) = line.strip_prefix("harness-manifest ") {
            if harness_digest.is_some() || !re_pair.is_empty() {
                return Err(bad());
            }
            let (digest, size) = rest.split_once(' ').ok_or_else(bad)?;
            if !is_lower_hex(digest) {
                return Err(bad());
            }
            let size: u64 = size.parse().map_err(|_| bad())?;
            if size == 0 || size > MAX_CANONICAL {
                return Err(bad());
            }
            harness_digest = Some(digest.to_owned());
            harness_manifest_bytes = Some(size);
        } else if let Some(rest) = line.strip_prefix("memory ") {
            if harness_digest.is_none() || memory_sha256.is_some() || !re_pair.is_empty() {
                return Err(bad());
            }
            let (hash, size) = split_hash_size(rest)?;
            if size == 0 || size > MAX_MEMORY {
                return Err(bad());
            }
            memory_sha256 = Some(hash);
            memory_bytes = Some(size);
        } else if let Some(item) = line.strip_prefix("re-pair ") {
            if memory_sha256.is_none() {
                return Err(bad());
            }
            re_pair.push(item.to_owned());
        } else if line == "credentials 0" {
            if memory_sha256.is_none() {
                return Err(bad());
            }
            terminated = true;
        } else {
            return Err(bad());
        }
    }
    if !terminated || harness_files.len() > MAX_HARNESS_FILES {
        return Err(bad());
    }
    let mut manifest = v1_manifest(
        format,
        journal_sha256,
        events,
        head_hash,
        attachments,
        re_pair,
    );
    manifest.harness_digest = harness_digest;
    manifest.harness_manifest_bytes = harness_manifest_bytes;
    manifest.harness_files = harness_files;
    manifest.memory_sha256 = memory_sha256;
    manifest.memory_bytes = memory_bytes;
    Ok(manifest)
}

fn v1_manifest(
    format: String,
    journal_sha256: Hash,
    events: i64,
    head_hash: Hash,
    attachments: Vec<(Hash, u64)>,
    re_pair: Vec<String>,
) -> ExportManifest {
    ExportManifest {
        format,
        journal_sha256,
        inventory: Inventory {
            events,
            head_hash,
            attachments,
            re_pair,
        },
        harness_digest: None,
        harness_manifest_bytes: None,
        harness_files: Vec::new(),
        memory_sha256: None,
        memory_bytes: None,
    }
}

fn field(line: Option<&str>, key: &str) -> Result<String> {
    line.and_then(|value| value.strip_prefix(key))
        .map(str::to_owned)
        .ok_or_else(|| Error::Integrity("archive manifest"))
}

fn split_hash_size(rest: &str) -> Result<(Hash, u64)> {
    let bad = || Error::Integrity("archive manifest");
    let (hash, size) = rest.split_once(' ').ok_or_else(bad)?;
    if size.contains(' ') {
        return Err(bad());
    }
    Ok((parse_hash(hash)?, size.parse().map_err(|_| bad())?))
}

fn parse_hash(hex: &str) -> Result<Hash> {
    let bad = || Error::Integrity("archive manifest");
    if !is_lower_hex(hex) {
        return Err(bad());
    }
    let mut hash = [0u8; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
    }
    Ok(hash)
}

fn is_lower_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_harness_path(path: &str) -> bool {
    let mut parts = path.split('/');
    let Some(root) = parts.next() else {
        return false;
    };
    if !matches!(root, "global" | "project" | "state") {
        return false;
    }
    let mut rest = 0usize;
    for part in parts {
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.contains(['\\', '\0', ' '])
            || part.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return false;
        }
        rest += 1;
        if rest > MAX_DEPTH {
            return false;
        }
    }
    rest >= 1 && path.len() <= 1024
}

struct HarnessSource {
    rel: String,
    source: PathBuf,
}

impl Store {
    /// Content inventory of this data root (counts, chain head, attachments, re-pair list).
    pub fn inventory(&self) -> Result<Inventory> {
        inventory(&self.db, &self.attachments)
    }

    /// Export a consistent journal snapshot (SQLite online backup API) and its
    /// referenced objects to a new directory with a versioned manifest.
    pub fn export(&self, destination: &Path) -> Result<ExportManifest> {
        let parent = empty_parent(destination)?;
        let staged = tempfile::tempdir_in(parent)?;
        let inventory = stage_store(&self.db, &self.attachments, staged.path(), None)?;
        let journal = file_sha256(&staged.path().join(JOURNAL))?;
        write_manifest(
            staged.path(),
            &v1_manifest(
                EXPORT_FORMAT.to_owned(),
                journal,
                inventory.events,
                inventory.head_hash,
                inventory.attachments,
                inventory.re_pair,
            ),
        )?;
        publish_dir(staged.path(), destination)?;
        ExportManifest::read(destination)
    }

    /// Export the journal, its attachments, the harness trees and a consistent
    /// backup of the memory database. Format version is [`EXPORT_FORMAT_V2`].
    pub fn export_bundle(&self, destination: &Path, bundle: Bundle<'_>) -> Result<ExportManifest> {
        reject_overlap(destination, bundle.global)?;
        reject_overlap(destination, bundle.project)?;
        reject_overlap(destination, bundle.state)?;
        reject_overlap(destination, bundle.memory)?;
        let parent = empty_parent(destination)?;
        let staged = tempfile::tempdir_in(parent)?;
        let inventory = stage_store(&self.db, &self.attachments, staged.path(), None)?;
        let (files, digest, canonical_bytes, memory_hash, memory_bytes) =
            install_bundle(staged.path(), &bundle)?;
        let journal = file_sha256(&staged.path().join(JOURNAL))?;
        let mut manifest = v1_manifest(
            EXPORT_FORMAT_V2.to_owned(),
            journal,
            inventory.events,
            inventory.head_hash,
            inventory.attachments,
            inventory.re_pair,
        );
        manifest.harness_digest = Some(digest);
        manifest.harness_manifest_bytes = Some(canonical_bytes);
        manifest.harness_files = files;
        manifest.memory_sha256 = Some(memory_hash);
        manifest.memory_bytes = Some(memory_bytes);
        write_manifest(staged.path(), &manifest)?;
        publish_dir(staged.path(), destination)?;
        ExportManifest::read(destination)
    }

    /// Restore a verified export into a new directory or an existing empty directory.
    /// Any corruption, version mismatch or unexpected file rejects the whole archive
    /// and leaves `destination` untouched.
    pub fn restore(snapshot: &Path, destination: &Path) -> Result<Self> {
        let manifest = ExportManifest::read(snapshot)?;
        let v2 = manifest.format == EXPORT_FORMAT_V2;
        expect_layout(snapshot, v2)?;
        let journal = snapshot.join(JOURNAL);
        let attachments = snapshot.join(ATTACHMENTS);
        if file_sha256(&journal)? != manifest.journal_sha256 {
            return Err(Error::Integrity("archive journal checksum"));
        }
        if v2 {
            verify_bundle(snapshot, &manifest)?;
        }
        let source = Connection::open_with_flags(journal, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if inventory(&source, &attachments)? != manifest.inventory {
            return Err(Error::Integrity("archive inventory"));
        }
        let parent = empty_parent(destination)?;
        let staged = tempfile::tempdir_in(parent)?;
        stage_store(
            &source,
            &attachments,
            staged.path(),
            Some(&manifest.inventory),
        )?;
        if v2 {
            place_bundle(snapshot, staged.path(), &manifest)?;
        }
        drop(source);
        publish_dir(staged.path(), destination)?;
        let store = Self::open(destination)?;
        if store.inventory()? != manifest.inventory {
            return Err(Error::Integrity("restored inventory"));
        }
        Ok(store)
    }
}

fn write_manifest(dir: &Path, manifest: &ExportManifest) -> Result<()> {
    let mut file = File::create(dir.join(MANIFEST))?;
    file.write_all(manifest.render().as_bytes())?;
    file.sync_all()?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn empty_parent(destination: &Path) -> Result<&Path> {
    if destination.exists() && fs::read_dir(destination)?.next().is_some() {
        return Err(Error::Invalid("snapshot destination is not empty"));
    }
    Ok(destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new(".")))
}

fn reject_overlap(destination: &Path, source: &Path) -> Result<()> {
    if destination.starts_with(source) || source.starts_with(destination) {
        return Err(Error::Invalid("snapshot destination overlaps a source"));
    }
    Ok(())
}

fn expect_layout(snapshot: &Path, v2: bool) -> Result<()> {
    let mut names = Vec::new();
    for entry in fs::read_dir(snapshot)? {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.file_type().is_symlink() {
            return Err(Error::Integrity("archive layout"));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Integrity("archive layout"))?;
        names.push(name);
    }
    names.sort();
    let expected: &[&str] = if v2 {
        &[
            ATTACHMENTS,
            HARNESS,
            HARNESS_MANIFEST,
            JOURNAL,
            MANIFEST,
            MEMORY,
        ]
    } else {
        &[ATTACHMENTS, JOURNAL, MANIFEST]
    };
    if names
        .iter()
        .map(String::as_str)
        .ne(expected.iter().copied())
    {
        return Err(Error::Integrity("archive layout"));
    }
    if !fs::symlink_metadata(snapshot.join(JOURNAL))?.is_file()
        || !fs::symlink_metadata(snapshot.join(ATTACHMENTS))?.is_dir()
    {
        return Err(Error::Integrity("archive layout"));
    }
    Ok(())
}

fn file_sha256(path: &Path) -> Result<Hash> {
    let mut digest = Sha256::new();
    io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(digest.finalize().into())
}

fn inventory(db: &Connection, attachments: &Path) -> Result<Inventory> {
    let (events, head_hash) = crate::head(db)?;
    let mut statement = db.prepare(
        "SELECT DISTINCT attachment FROM journal WHERE attachment IS NOT NULL ORDER BY attachment",
    )?;
    let hashes = statement
        .query_map([], |row| row.get::<_, Hash>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut objects = Vec::with_capacity(hashes.len());
    for hash in hashes {
        let meta = fs::symlink_metadata(attachments.join(cas::name(&hash)))?;
        if !meta.is_file() {
            return Err(Error::Integrity("attachment file type"));
        }
        objects.push((hash, meta.len()));
    }
    // Devices still paired at the end of history must be re-paired: their keys
    // stay in the original machine's Keychain or Secure Enclave.
    let mut statement = db.prepare(
        "SELECT 'device:' || entity_id FROM journal AS j
         WHERE kind='device.pair' AND NOT EXISTS (SELECT 1 FROM journal AS later
             WHERE later.entity_id=j.entity_id AND later.kind='device.revoke' AND later.seq>j.seq)
         GROUP BY entity_id ORDER BY entity_id",
    )?;
    let mut re_pair: Vec<String> = ALWAYS_REPAIR.iter().map(|s| (*s).to_owned()).collect();
    re_pair.extend(
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?,
    );
    if re_pair.iter().any(|item| item.contains(['\n', '\r'])) {
        return Err(Error::Invalid("re-pair entry"));
    }
    Ok(Inventory {
        events,
        head_hash,
        attachments: objects,
        re_pair,
    })
}

fn stage_store(
    source: &Connection,
    attachments: &Path,
    staged: &Path,
    restoring: Option<&Inventory>,
) -> Result<Inventory> {
    let staged_objects = staged.join(ATTACHMENTS);
    fs::create_dir_all(&staged_objects)?;
    let db_path = staged.join(JOURNAL);
    let mut target = Connection::open(&db_path)?;
    let snapshot = source.unchecked_transaction()?;
    // Pin a read snapshot so backup steps cannot restart when another writer commits.
    crate::head(&snapshot)?;
    Backup::new(&snapshot, &mut target)?.run_to_completion(128, Duration::from_millis(5), None)?;
    snapshot.commit()?;

    let (_, objects) = verify(&target, attachments, |_| Ok(()))?;
    if let Some(expected) = restoring {
        if fs::read_dir(attachments)?.count() != objects.len()
            || expected.attachments.len() != objects.len()
        {
            return Err(Error::Integrity("archive attachment inventory"));
        }
    }
    for hash in objects {
        let name = cas::name(&hash);
        let input = attachments.join(&name);
        if !fs::symlink_metadata(&input)?.is_file() {
            return Err(Error::Integrity("attachment file type"));
        }
        let mut file = File::create(staged_objects.join(&name))?;
        io::copy(&mut File::open(input)?, &mut file)?;
        file.sync_all()?;
        cas::verify(&staged_objects, &hash)?;
    }
    drop(target);
    let mut store = Store::open(staged)?;
    store.rebuild_indexes()?;
    // Switch the staged database back to a stand-alone main file before publishing.
    store
        .db
        .query_row("PRAGMA journal_mode=DELETE", [], |_| Ok(()))?;
    let inventory = store.inventory()?;
    drop(store);
    File::open(&db_path)?.sync_all()?;
    File::open(&staged_objects)?.sync_all()?;
    File::open(staged)?.sync_all()?;
    Ok(inventory)
}

fn publish_dir(staged: &Path, destination: &Path) -> Result<()> {
    let parent = empty_parent(destination)?;
    File::open(staged)?.sync_all()?;
    fs::rename(staged, destination)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

fn install_bundle(
    staged: &Path,
    bundle: &Bundle<'_>,
) -> Result<(Vec<BundleFile>, String, u64, Hash, u64)> {
    let canonical = bundle.canonical.as_bytes();
    if canonical.is_empty() || canonical.len() as u64 > MAX_CANONICAL {
        return Err(Error::Invalid("harness manifest"));
    }
    let mut sources = Vec::new();
    collect_tree(bundle.global, "global", &mut sources)?;
    collect_tree(bundle.project, "project", &mut sources)?;
    collect_tree(bundle.state, "state", &mut sources)?;
    sources.sort_by(|a, b| a.rel.cmp(&b.rel));
    if sources.len() > MAX_HARNESS_FILES {
        return Err(Error::Invalid("harness file count"));
    }
    let harness_root = staged.join(HARNESS);
    fs::create_dir(&harness_root)?;
    for part in ["global", "project", "state"] {
        fs::create_dir(harness_root.join(part))?;
    }
    let mut files = Vec::with_capacity(sources.len());
    for item in &sources {
        let dest = harness_root.join(&item.rel);
        fs::create_dir_all(dest.parent().unwrap_or(&harness_root))?;
        let (hash, bytes) = copy_hashed(&item.source, &dest, MAX_HARNESS_FILE, "archive harness")?;
        files.push(BundleFile {
            path: item.rel.clone(),
            sha256: hash,
            bytes,
        });
    }
    let manifest_path = staged.join(HARNESS_MANIFEST);
    {
        let mut file = File::create(&manifest_path)?;
        file.write_all(canonical)?;
        file.sync_all()?;
    }
    let digest_bytes = file_sha256(&manifest_path)?;
    if file_len(&manifest_path)? != canonical.len() as u64 {
        return Err(Error::Integrity("archive harness"));
    }
    let (memory_hash, memory_bytes) =
        backup_sqlite(bundle.memory, &staged.join(MEMORY), MAX_MEMORY)?;
    File::open(&harness_root)?.sync_all()?;
    File::open(staged)?.sync_all()?;
    Ok((
        files,
        cas::name(&digest_bytes),
        canonical.len() as u64,
        memory_hash,
        memory_bytes,
    ))
}

fn backup_sqlite(source_path: &Path, dest: &Path, limit: u64) -> Result<(Hash, u64)> {
    let meta = fs::symlink_metadata(source_path)?;
    if !meta.is_file() {
        return Err(Error::Invalid("memory database"));
    }
    let source = Connection::open_with_flags(source_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    source.busy_timeout(Duration::from_secs(5))?;
    let snapshot = source.unchecked_transaction()?;
    let mut target = Connection::open(dest)?;
    Backup::new(&snapshot, &mut target)?.run_to_completion(128, Duration::from_millis(5), None)?;
    snapshot.commit()?;
    target.query_row("PRAGMA journal_mode=DELETE", [], |_| Ok(()))?;
    let check: String = target.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    if check != "ok" {
        return Err(Error::Integrity("archive memory"));
    }
    drop(target);
    let size = file_len(dest)?;
    if size == 0 || size > limit {
        return Err(Error::Integrity("archive memory"));
    }
    Ok((file_sha256(dest)?, size))
}

fn collect_tree(root: &Path, prefix: &str, out: &mut Vec<HarnessSource>) -> Result<()> {
    let meta = fs::symlink_metadata(root)?;
    if !meta.is_dir() {
        return Err(Error::Invalid("harness root"));
    }
    walk(root, prefix, 0, out)
}

fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<HarnessSource>) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::Invalid("harness path too deep"));
    }
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Invalid("harness file name"))?;
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains(['/', '\\'])
            || name.chars().any(char::is_control)
        {
            return Err(Error::Invalid("harness file name"));
        }
        let rel = format!("{prefix}/{name}");
        if !valid_harness_path(&rel) {
            return Err(Error::Invalid("harness file name"));
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.file_type().is_symlink() {
            return Err(Error::Integrity("harness file type"));
        }
        if meta.is_dir() {
            walk(&entry.path(), &rel, depth + 1, out)?;
        } else if meta.is_file() {
            if meta.len() > MAX_HARNESS_FILE || out.len() >= MAX_HARNESS_FILES {
                return Err(Error::Invalid("harness file count"));
            }
            out.push(HarnessSource {
                rel,
                source: entry.path(),
            });
        } else {
            return Err(Error::Integrity("harness file type"));
        }
    }
    Ok(())
}

fn verify_bundle(snapshot: &Path, manifest: &ExportManifest) -> Result<()> {
    let found = harness_files(&snapshot.join(HARNESS))?;
    let listed: Vec<&str> = manifest
        .harness_files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    if found != listed {
        return Err(Error::Integrity("archive harness"));
    }
    for file in &manifest.harness_files {
        let path = snapshot.join(HARNESS).join(&file.path);
        expect_hashed(
            &path,
            &file.sha256,
            file.bytes,
            MAX_HARNESS_FILE,
            "archive harness",
        )?;
    }
    let canonical = manifest
        .harness_manifest_bytes
        .ok_or(Error::Integrity("archive harness"))?;
    let digest = manifest
        .harness_digest
        .as_deref()
        .ok_or(Error::Integrity("archive harness"))?;
    let path = snapshot.join(HARNESS_MANIFEST);
    let hash = expect_hashed(
        &path,
        &parse_hash(digest)?,
        canonical,
        MAX_CANONICAL,
        "archive harness",
    )?;
    if cas::name(&hash) != digest {
        return Err(Error::Integrity("archive harness"));
    }
    let memory_hash = manifest
        .memory_sha256
        .ok_or(Error::Integrity("archive memory"))?;
    let memory_bytes = manifest
        .memory_bytes
        .ok_or(Error::Integrity("archive memory"))?;
    expect_hashed(
        &snapshot.join(MEMORY),
        &memory_hash,
        memory_bytes,
        MAX_MEMORY,
        "archive memory",
    )?;
    Ok(())
}

fn harness_files(root: &Path) -> Result<Vec<String>> {
    if !fs::symlink_metadata(root)?.is_dir() {
        return Err(Error::Integrity("archive harness"));
    }
    let mut found = Vec::new();
    for part in ["global", "project", "state"] {
        let dir = root.join(part);
        if !fs::symlink_metadata(&dir)?.is_dir() {
            return Err(Error::Integrity("archive harness"));
        }
        collect_rel(&dir, part, &mut found)?;
    }
    // Anything else directly under harness/ is unexpected.
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Integrity("archive harness"))?;
        if !matches!(name.as_str(), "global" | "project" | "state") {
            return Err(Error::Integrity("archive harness"));
        }
    }
    found.sort();
    Ok(found)
}

fn collect_rel(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<()> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| Error::Integrity("archive harness"))?;
        let rel = format!("{prefix}/{name}");
        if !valid_harness_path(&rel) {
            return Err(Error::Integrity("archive harness"));
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.file_type().is_symlink() {
            return Err(Error::Integrity("harness file type"));
        }
        if meta.is_dir() {
            collect_rel(&entry.path(), &rel, out)?;
        } else if meta.is_file() {
            out.push(rel);
        } else {
            return Err(Error::Integrity("harness file type"));
        }
    }
    Ok(())
}

fn place_bundle(snapshot: &Path, staged: &Path, manifest: &ExportManifest) -> Result<()> {
    let harness_root = staged.join(HARNESS);
    fs::create_dir(&harness_root)?;
    for part in ["global", "project", "state"] {
        fs::create_dir(harness_root.join(part))?;
    }
    for file in &manifest.harness_files {
        let dest = harness_root.join(&file.path);
        fs::create_dir_all(dest.parent().unwrap_or(&harness_root))?;
        copy_expected(
            &snapshot.join(HARNESS).join(&file.path),
            &dest,
            &file.sha256,
            file.bytes,
            MAX_HARNESS_FILE,
            "archive harness",
        )?;
    }
    copy_expected(
        &snapshot.join(HARNESS_MANIFEST),
        &staged.join(HARNESS_MANIFEST),
        &parse_hash(manifest.harness_digest.as_deref().unwrap_or(""))?,
        manifest.harness_manifest_bytes.unwrap_or(0),
        MAX_CANONICAL,
        "archive harness",
    )?;
    copy_expected(
        &snapshot.join(MEMORY),
        &staged.join(MEMORY),
        &manifest.memory_sha256.unwrap_or([0; 32]),
        manifest.memory_bytes.unwrap_or(0),
        MAX_MEMORY,
        "archive memory",
    )?;
    File::open(&harness_root)?.sync_all()?;
    File::open(staged)?.sync_all()?;
    Ok(())
}

fn expect_hashed(
    path: &Path,
    hash: &Hash,
    size: u64,
    limit: u64,
    detail: &'static str,
) -> Result<Hash> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() != size || size > limit {
        return Err(Error::Integrity(detail));
    }
    let got = file_sha256(path)?;
    if &got != hash {
        return Err(Error::Integrity(detail));
    }
    Ok(got)
}

fn copy_expected(
    src: &Path,
    dest: &Path,
    hash: &Hash,
    size: u64,
    limit: u64,
    detail: &'static str,
) -> Result<()> {
    let (got, bytes) = copy_hashed(src, dest, limit, detail)?;
    if &got != hash || bytes != size {
        return Err(Error::Integrity(detail));
    }
    Ok(())
}

fn copy_hashed(src: &Path, dest: &Path, limit: u64, detail: &'static str) -> Result<(Hash, u64)> {
    let meta = fs::symlink_metadata(src)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(Error::Integrity(detail));
    }
    let mut input = File::open(src)?;
    let mut output = File::create(dest)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = input.read(&mut buf)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > limit {
            return Err(Error::Integrity(detail));
        }
        hasher.update(&buf[..read]);
        output.write_all(&buf[..read])?;
    }
    if total != meta.len() {
        return Err(Error::Integrity(detail));
    }
    output.sync_all()?;
    Ok((hasher.finalize().into(), total))
}

fn file_len(path: &Path) -> Result<u64> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(Error::Integrity("archive layout"));
    }
    Ok(meta.len())
}

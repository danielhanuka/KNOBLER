//! Runtime catalog for the shared provider-adapter kit.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use knobler_proto::{BillingPath, ProviderHealth, Wire};
use knobler_providers::{
    Provider,
    adapter::{Adapter, scrub_command},
    manifest::Manifest,
    policy,
};

/// Where Homebrew and manual installs put binaries. launchd gives a LaunchAgent only
/// `/usr/bin:/bin:/usr/sbin:/sbin`, so these are searched after `PATH`.
pub const FALLBACK_BIN_DIRS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

/// How long a local runtime may take to list its models before it counts as unreachable.
const LIST_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub adapter: String,
    pub model: Option<String>,
}

include!(concat!(env!("OUT_DIR"), "/adapters.rs"));

pub struct Entry {
    pub manifest: Manifest,
    pub health: ProviderHealth,
    pub version: String,
    pub eligible: bool,
    pub detail: Option<String>,
}

#[derive(Default)]
pub struct Catalog {
    pub entries: BTreeMap<String, Entry>,
}

impl Catalog {
    pub fn load() -> Self {
        let mut catalog = Self::default();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let fallbacks = FALLBACK_BIN_DIRS.map(PathBuf::from);
        for mut manifest in manifests() {
            resolve_binary(&mut manifest, &path, &fallbacks);
            let id = manifest.id.clone();
            if catalog.entries.contains_key(&id) {
                continue;
            }
            let adapter = Adapter::live(manifest.clone());
            let health = adapter.health();
            let version = adapter.capabilities().version;
            let eligible = policy::dispatch_gate(&manifest).is_ok()
                && manifest.billing.path == BillingPath::Included
                && manifest.live == "verified"
                && health.healthy
                // Login state is not inferred from the presence of credential files.
                // Until a provider establishes a no-auth mode, it is not offered.
                && no_auth_verified(&manifest);
            let detail = health.detail.clone().or_else(|| {
                (!eligible).then(|| "adapter verification or authentication is incomplete".into())
            });
            catalog.entries.insert(
                id,
                Entry {
                    manifest,
                    health,
                    version,
                    eligible,
                    detail,
                },
            );
        }
        catalog
    }

    pub fn select(&self, raw: &str) -> Result<Selection, SelectionError> {
        let (adapter, model) = raw
            .split_once(':')
            .map_or((raw, None), |(adapter, model)| (adapter, Some(model)));
        let Some(entry) = self.entries.get(adapter) else {
            return Err(SelectionError::Unknown);
        };
        if !entry.eligible {
            return Err(SelectionError::Ineligible);
        }
        if model.is_none()
            && entry
                .manifest
                .start_argv
                .iter()
                .any(|argument| argument == "{model}")
        {
            return Err(SelectionError::InvalidModel);
        }
        if model.is_some_and(str::is_empty) {
            return Err(SelectionError::InvalidModel);
        }
        if let Some(model) = model {
            if policy::model_gate(&entry.manifest, Some(model)).is_err() {
                return Err(SelectionError::Ineligible);
            }
        }
        Ok(Selection {
            adapter: adapter.to_owned(),
            model: model.map(str::to_owned),
        })
    }

    /// The entry for a stored or planned choice, only while it is still eligible.
    pub fn recheck(&self, selection: &Selection) -> Result<&Entry, SelectionError> {
        let raw = selection.model.as_deref().map_or_else(
            || selection.adapter.clone(),
            |model| format!("{}:{model}", selection.adapter),
        );
        self.select(&raw)?;
        self.entries
            .get(&selection.adapter)
            .ok_or(SelectionError::Unknown)
    }

    pub fn status_values(&self) -> Vec<knobler_proto::Value> {
        self.entries
            .values()
            .map(|entry| {
                // A runtime's server can stop or start while the daemon runs: probe it now.
                let live = entry.eligible.then(|| self.probe(&entry.manifest.id));
                let unreachable = matches!(live, Some(None));
                let eligible = entry.eligible && !unreachable;
                let mut value = knobler_proto::Object::new();
                value.insert("id".into(), entry.manifest.id.clone().encode());
                value.insert("eligible".into(), knobler_proto::Value::Bool(eligible));
                let state = if unreachable {
                    "unavailable"
                } else {
                    entry_state(entry)
                };
                value.insert("state".into(), state.to_owned().encode());
                let (version, detail) = match live {
                    Some(Some(version)) => (version, entry.detail.clone()),
                    Some(None) => (String::new(), Some("server is unreachable".into())),
                    None => (entry.version.clone(), entry.detail.clone()),
                };
                value.insert("version".into(), version.encode());
                if let Some(detail) = detail {
                    value.insert("detail".into(), detail.encode());
                }
                if Path::new(&entry.manifest.binary).is_absolute() {
                    value.insert("path".into(), entry.manifest.binary.clone().encode());
                }
                knobler_proto::Value::Object(value)
            })
            .collect()
    }

    /// Whether an eligible adapter can take a request now, probed fresh. `ollama --version` exits
    /// 0 when no server answers and only says so in a warning, which then is the version line.
    pub fn reachable(&self, id: &str) -> bool {
        self.probe(id).is_some()
    }

    /// The version a fresh probe of an eligible, reachable adapter reports.
    fn probe(&self, id: &str) -> Option<String> {
        let adapter = self.adapter(id)?;
        let version = adapter.capabilities().version;
        (adapter.health().healthy && !version.starts_with("Warning:")).then_some(version)
    }

    /// Whether the runtime holds the selected model. Only Ollama keeps models on this machine;
    /// every other adapter answers `Some(true)`. `None` means the list could not be read.
    pub fn model_installed(&self, selection: &Selection) -> Option<bool> {
        let (Some(entry), Some(model)) = (self.entries.get(&selection.adapter), &selection.model)
        else {
            return Some(true);
        };
        if entry.manifest.id != "ollama" {
            return Some(true);
        }
        let mut command = Command::new(&entry.manifest.binary);
        command.arg("list");
        scrub_command(&mut command, &entry.manifest.env_strip);
        let listed = output_within(command, LIST_TIMEOUT)?;
        // `NAME ID SIZE MODIFIED`; a name without a tag means `:latest`.
        let tagged = if model
            .rsplit('/')
            .next()
            .is_some_and(|last| last.contains(':'))
        {
            model.clone()
        } else {
            format!("{model}:latest")
        };
        Some(
            listed
                .lines()
                .skip(1)
                .filter_map(|line| line.split_whitespace().next())
                .any(|name| name == tagged),
        )
    }

    pub fn adapter(&self, id: &str) -> Option<Adapter> {
        let entry = self.entries.get(id)?;
        entry
            .eligible
            .then(|| Adapter::live(entry.manifest.clone()))
    }
}

/// Point the manifest's commands at the absolute path of its binary: the first executable of that
/// name in `path`, then in `fallbacks`. Relative `PATH` entries are ignored. A binary found
/// nowhere keeps its bare name, and its probe reports the failure.
pub fn resolve_binary(manifest: &mut Manifest, path: &OsStr, fallbacks: &[PathBuf]) {
    let name = manifest.binary.clone();
    if name.contains('/') {
        return;
    }
    let Some(found) = std::env::split_paths(path)
        .chain(fallbacks.iter().cloned())
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&name))
        .find(|candidate| {
            fs::metadata(candidate)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
    else {
        return;
    };
    let found = found.to_string_lossy().into_owned();
    let argvs = [&mut manifest.version_argv, &mut manifest.start_argv]
        .into_iter()
        .chain(manifest.resume_argv.as_mut());
    for argv in argvs {
        if let Some(first) = argv.first_mut().filter(|first| **first == name) {
            first.clone_from(&found);
        }
    }
    manifest.binary = found;
}

/// Standard output of a command that succeeds within `limit`; otherwise it is killed.
fn output_within(mut command: Command, limit: Duration) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        let read = stdout.read_to_string(&mut text).map(|_| text);
        let _ = sender.send(read);
    });
    let text = receiver.recv_timeout(limit).ok().and_then(Result::ok);
    if text.is_none() {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    text.filter(|_| status.success())
}

fn entry_state(entry: &Entry) -> &'static str {
    if !entry.health.healthy {
        "unavailable"
    } else if entry.eligible {
        "eligible"
    } else if entry.manifest.live != "verified" {
        "unverified"
    } else if !no_auth_verified(&entry.manifest) {
        "auth_unverified"
    } else {
        "billing_blocked"
    }
}

fn no_auth_verified(manifest: &Manifest) -> bool {
    manifest.auth_modes.len() == 1 && manifest.auth_modes[0] == "none"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionError {
    Unknown,
    Ineligible,
    InvalidModel,
}

pub fn selection_file(root: &Path) -> PathBuf {
    root.join("adapter-selection")
}

/// The stored choice, unvalidated: eligibility is checked at every use, so a choice that stopped
/// being eligible is refused instead of being replaced silently. A damaged file reads as an
/// unknown adapter for the same reason.
pub fn load_selection(path: &Path) -> Option<Selection> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => String::new(),
    };
    let parsed = knobler_proto::Value::parse(text.trim()).ok();
    let object = parsed.as_ref().and_then(|value| value.as_object().ok());
    let field = |name: &str| {
        object
            .and_then(|object| object.get(name))
            .and_then(|value| String::decode(value).ok())
            .filter(|text| !text.is_empty())
    };
    Some(Selection {
        adapter: field("adapter").unwrap_or_default(),
        model: field("model"),
    })
}

pub fn save_selection(path: &Path, selection: &Selection) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut object = knobler_proto::Object::new();
    object.insert("adapter".into(), selection.adapter.clone().encode());
    if let Some(model) = &selection.model {
        object.insert("model".into(), model.clone().encode());
    }
    let temporary = path.with_extension("tmp");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&temporary)?;
    use std::io::Write;
    writeln!(file, "{}", knobler_proto::Value::Object(object).to_json())?;
    file.sync_all()?;
    fs::rename(temporary, path)
}

/// The embedded manifests, parsed only (no version probe): the credential guard needs their
/// declared credential paths.
pub fn embedded_manifests() -> Vec<Manifest> {
    EMBEDDED_MANIFESTS
        .iter()
        .filter_map(|json| Manifest::parse(json).ok())
        .collect()
}

/// The repository's `adapters/*.json`, embedded at build time, then any manifest installed in
/// `adapters/` beside the executable. Nothing is read relative to the working directory: loading a
/// manifest runs its version probe.
fn manifests() -> Vec<Manifest> {
    let mut found: Vec<Manifest> = EMBEDDED_MANIFESTS
        .iter()
        .filter_map(|json| Manifest::parse(json).ok())
        .collect();
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|parent| parent.join("adapters")));
    if let Some(Ok(entries)) = beside.map(fs::read_dir) {
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect();
        paths.sort();
        found.extend(paths.iter().filter_map(|path| Manifest::load(path).ok()));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binary_outside_the_launchd_path_is_found_in_a_fallback_directory() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir.path().join("ollama");
        fs::write(&binary, "#!/bin/sh\necho 'ollama version is 1.0'\n").unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        let mut manifest = embedded_manifests()
            .into_iter()
            .find(|manifest| manifest.id == "ollama")
            .unwrap();
        // The test machine may have a real one on the system path, so use another name.
        let name = "knobler-test-runtime";
        fs::rename(&binary, dir.path().join(name)).unwrap();
        manifest.binary = name.into();
        manifest.version_argv[0] = name.into();
        manifest.start_argv[0] = name.into();
        let launchd = OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin");
        resolve_binary(&mut manifest, launchd, &[dir.path().to_path_buf()]);
        let expected = dir.path().join(name).to_string_lossy().into_owned();
        assert_eq!(manifest.binary, expected);
        assert_eq!(manifest.start_argv[0], expected);
        let adapter = Adapter::live(manifest);
        assert!(adapter.health().healthy);
        assert_eq!(adapter.capabilities().version, "ollama version is 1.0");
        assert_eq!(FALLBACK_BIN_DIRS, ["/opt/homebrew/bin", "/usr/local/bin"]);
    }
}

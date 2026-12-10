//! `host` backend: macOS Seatbelt applied with the system's `/usr/bin/sandbox-exec` (the workspace forbids
//! `unsafe`, so the private `sandbox_init` call is not used directly). Confinement is applied before the
//! first instruction of the worker and is inherited by every descendant; it cannot be removed from inside.
//!
//! Fail closed: `create` and `restore` run a preflight under the real profile and refuse with
//! [`Error::Unavailable`] if the kernel will not apply it (for example inside another sandbox, where macOS
//! refuses nesting). `sandbox-exec` itself never runs the command when applying fails.

use crate::audit::{AuditLog, hex};
use crate::egress::EgressProxy;
use crate::profile::{SbplInput, render};
use crate::{
    Cmd, Destination, Error, ExecOutcome, GitOp, Grants, Profile, Result, SandboxId,
    SandboxProvider, Snapshot,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
const APPLY_FAILED: &str = "sandbox-exec: sandbox_apply";
const DEFAULT_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin";

/// What the installed OS offers, recorded as evidence (the task asks for the support status).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportStatus {
    pub os: String,
    pub sandbox_exec_present: bool,
    /// The full host profile compiles on this OS (syntax and every operation and filter are known).
    pub profile_compiles: bool,
    /// The kernel applied a profile from this process.
    pub can_apply: bool,
    pub detail: String,
}

impl SupportStatus {
    pub fn supported(&self) -> bool {
        self.sandbox_exec_present && self.profile_compiles && self.can_apply
    }
}

fn os_version() -> String {
    let get = |k: &str| {
        Command::new("/usr/bin/sw_vers")
            .arg(k)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    format!(
        "{} {} ({})",
        get("-productName"),
        get("-productVersion"),
        get("-buildVersion")
    )
}

/// Probe the mechanism: is `sandbox-exec` there, does the full profile compile, can it be applied here.
pub fn support_status(scratch: &Path) -> SupportStatus {
    let os = os_version();
    if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
        return SupportStatus {
            os,
            sandbox_exec_present: false,
            profile_compiles: false,
            can_apply: false,
            detail: "no /usr/bin/sandbox-exec".into(),
        };
    }
    let home = canon(&std::env::var("HOME").unwrap_or_else(|_| "/".into()))
        .unwrap_or_else(|_| PathBuf::from("/"));
    let s = canon(&scratch.to_string_lossy()).unwrap_or_else(|_| scratch.to_path_buf());
    let text = render(&SbplInput {
        sandbox: "support-check".into(),
        home,
        state_dir: s.join("state"),
        own_home: s.join("state/sandboxes/support-check/home"),
        own_tmp: s.join("state/sandboxes/support-check/tmp"),
        read_roots: vec![],
        write_roots: vec![s.join("root")],
        proxy_port: 9,
        git_metadata_write: false,
    });
    let f = scratch.join(format!("support-check-{}.sb", std::process::id()));
    if let Err(e) = std::fs::write(&f, &text) {
        return SupportStatus {
            os,
            sandbox_exec_present: true,
            profile_compiles: false,
            can_apply: false,
            detail: format!("cannot write profile: {e}"),
        };
    }
    let out = Command::new(SANDBOX_EXEC)
        .arg("-f")
        .arg(&f)
        .arg("/usr/bin/true")
        .env_clear()
        .output();
    let _ = std::fs::remove_file(&f);
    match out {
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            let applied = o.status.success();
            // a compile error stops before apply with a parse message and exit 65
            let compiles = applied || err.starts_with(APPLY_FAILED);
            let detail = if applied {
                "profile compiled and applied".into()
            } else {
                format!("exit {:?}: {err}", o.status.code())
            };
            SupportStatus {
                os,
                sandbox_exec_present: true,
                profile_compiles: compiles,
                can_apply: applied,
                detail,
            }
        }
        Err(e) => SupportStatus {
            os,
            sandbox_exec_present: true,
            profile_compiles: false,
            can_apply: false,
            detail: e.to_string(),
        },
    }
}

fn canon(p: &str) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(p)
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

struct Live {
    profile: Profile,
    dir: PathBuf,
    profile_path: PathBuf,
    digest: String,
    proxy: EgressProxy,
    pgids: Vec<u32>,
}

/// The host provider. One per daemon; its state directory holds the audit log and one directory per
/// sandbox (`profile.sb`, `snapshot.txt`, the worker's private `home/` and `tmp/`).
pub struct HostProvider {
    state_dir: PathBuf,
    home: PathBuf,
    audit: AuditLog,
    live: HashMap<String, Live>,
    /// Always `/usr/bin/sandbox-exec`; only the probe's own self-test swaps it (cfg(test)) to prove that
    /// the probe detects every escape when nothing confines the worker.
    launcher: PathBuf,
}

impl HostProvider {
    pub fn new(state_dir: &Path) -> Result<HostProvider> {
        std::fs::create_dir_all(state_dir.join("sandboxes"))?;
        let state_dir = std::fs::canonicalize(state_dir)?;
        let home = canon(
            &std::env::var("HOME").map_err(|_| Error::InvalidProfile("HOME is not set".into()))?,
        )?;
        let audit = AuditLog::open(&state_dir.join("audit.jsonl"))?;
        Ok(HostProvider {
            state_dir,
            home,
            audit,
            live: HashMap::new(),
            launcher: PathBuf::from(SANDBOX_EXEC),
        })
    }

    #[cfg(test)]
    pub(crate) fn with_launcher(mut self, launcher: &Path) -> Self {
        self.launcher = launcher.to_path_buf();
        self
    }

    pub fn audit_path(&self) -> PathBuf {
        self.state_dir.join("audit.jsonl")
    }

    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    pub fn sandbox_dir(&self, id: &SandboxId) -> PathBuf {
        self.state_dir.join("sandboxes").join(&id.0)
    }

    pub fn profile_digest(&self, id: &SandboxId) -> Option<String> {
        self.live.get(&id.0).map(|l| l.digest.clone())
    }

    fn log(&self, sb: &str, kind: &str, decision: &str, detail: &str) -> u64 {
        // An audit write failure must not be silent; the caller sees seq 0 and the probe fails "logged".
        self.audit.append(sb, kind, decision, detail).unwrap_or(0)
    }

    /// Canonicalise and check a profile. Refuses roots that would expose the home directory, the provider
    /// state or the whole disk.
    fn normalise(&self, p: &Profile) -> Result<Profile> {
        let mut n = p.clone();
        let fix = |v: &[PathBuf]| -> Result<Vec<PathBuf>> {
            v.iter()
                .map(|r| {
                    std::fs::canonicalize(r)
                        .map_err(|e| Error::InvalidProfile(format!("root {}: {e}", r.display())))
                })
                .collect()
        };
        n.read_roots = fix(&p.read_roots)?;
        n.write_roots = fix(&p.write_roots)?;
        for r in n.read_roots.iter().chain(n.write_roots.iter()) {
            if r == Path::new("/") || self.home.starts_with(r) {
                return Err(Error::InvalidProfile(format!(
                    "root {} contains the home directory",
                    r.display()
                )));
            }
            if self.state_dir.starts_with(r) || r.starts_with(&self.state_dir) {
                return Err(Error::InvalidProfile(format!(
                    "root {} overlaps the provider state",
                    r.display()
                )));
            }
        }
        n.workdir = std::fs::canonicalize(&p.workdir)
            .map_err(|e| Error::InvalidProfile(format!("workdir: {e}")))?;
        if !n
            .read_roots
            .iter()
            .chain(n.write_roots.iter())
            .any(|r| n.workdir.starts_with(r))
        {
            return Err(Error::InvalidProfile(
                "workdir lies outside every root".into(),
            ));
        }
        for d in &n.network {
            if d.host.is_empty() || d.host == "*" {
                return Err(Error::InvalidProfile("wildcard egress destination".into()));
            }
        }
        Ok(n)
    }

    /// Start the proxy, render and preflight the profile. Shared by create and restore.
    fn bring_up(&mut self, id: &str, profile: Profile, kind: &str) -> Result<SandboxId> {
        let dir = self.state_dir.join("sandboxes").join(id);
        for d in ["home", "tmp"] {
            std::fs::create_dir_all(dir.join(d))?;
        }
        let proxy = EgressProxy::start(id, profile.network.clone(), self.audit.clone())?;
        let text = render(&SbplInput {
            sandbox: id.into(),
            home: self.home.clone(),
            state_dir: self.state_dir.clone(),
            own_home: dir.join("home"),
            own_tmp: dir.join("tmp"),
            read_roots: profile.read_roots.clone(),
            write_roots: profile.write_roots.clone(),
            proxy_port: proxy.port(),
            git_metadata_write: profile.git.contains(&GitOp::Commit),
        });
        let profile_path = dir.join("profile.sb");
        std::fs::write(&profile_path, &text)?;
        let digest = hex(&Sha256::digest(text.as_bytes()));
        let pre = Command::new(&self.launcher)
            .arg("-f")
            .arg(&profile_path)
            .arg("/usr/bin/true")
            .env_clear()
            .stdin(Stdio::null())
            .output()?;
        if !pre.status.success() {
            let why = format!(
                "preflight exit {:?}: {}",
                pre.status.code(),
                String::from_utf8_lossy(&pre.stderr).trim()
            );
            self.log(id, kind, "unavailable", &why);
            return Err(Error::Unavailable(why));
        }
        let roots = |v: &[PathBuf]| {
            v.iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(",")
        };
        self.log(
            id,
            kind,
            "allow",
            &format!(
                "profile_sha256={digest} write=[{}] read=[{}] egress=[{}] git=[{}] proxy=127.0.0.1:{}",
                roots(&profile.write_roots),
                roots(&profile.read_roots),
                profile.network.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(","),
                profile.git.iter().map(|g| g.as_str()).collect::<Vec<_>>().join(","),
                proxy.port()
            ),
        );
        self.live.insert(
            id.into(),
            Live {
                profile,
                dir,
                profile_path,
                digest,
                proxy,
                pgids: Vec::new(),
            },
        );
        Ok(SandboxId(id.into()))
    }

    fn worker_env(&self, l: &Live) -> Vec<(String, String)> {
        let proxy = format!("http://127.0.0.1:{}", l.proxy.port());
        let mut env = vec![
            ("PATH".to_string(), DEFAULT_PATH.to_string()),
            ("HOME".into(), l.dir.join("home").display().to_string()),
            ("TMPDIR".into(), format!("{}/", l.dir.join("tmp").display())),
            ("LANG".into(), "en_US.UTF-8".into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
            ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
            ("GIT_TERMINAL_PROMPT".into(), "0".into()),
        ];
        for k in [
            "http_proxy",
            "https_proxy",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "all_proxy",
        ] {
            env.push((k.into(), proxy.clone()));
        }
        env.push(("NO_PROXY".into(), String::new()));
        env.push(("no_proxy".into(), String::new()));
        env.extend(l.profile.env.iter().cloned());
        env
    }
}

fn kill_group(pgid: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{pgid}")])
        .stderr(Stdio::null())
        .status();
}

fn reader<R: Read + Send + 'static>(mut r: R) -> Arc<Mutex<Vec<u8>>> {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let b = buf.clone();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n) = r.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if let Ok(mut g) = b.lock() {
                g.extend_from_slice(&chunk[..n]);
            }
        }
    });
    buf
}

fn take(b: &Arc<Mutex<Vec<u8>>>) -> String {
    b.lock()
        .map(|g| String::from_utf8_lossy(&g).into_owned())
        .unwrap_or_default()
}

fn clip(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    if t.len() < s.len() {
        format!("{t}…")
    } else {
        t
    }
}

impl SandboxProvider for HostProvider {
    fn create(&mut self, profile: &Profile) -> Result<SandboxId> {
        if !cfg!(target_os = "macos") || !Path::new(SANDBOX_EXEC).exists() {
            return Err(Error::Unavailable(
                "host backend needs macOS with /usr/bin/sandbox-exec".into(),
            ));
        }
        let profile = self.normalise(profile)?;
        let id = format!("sbx-{}-{:x}", std::process::id(), now_ms());
        let id = if self.state_dir.join("sandboxes").join(&id).exists() {
            format!("{id}-{}", self.live.len())
        } else {
            id
        };
        self.bring_up(&id, profile, "create")
    }

    fn exec(&mut self, id: &SandboxId, cmd: &Cmd, grants: &Grants) -> Result<ExecOutcome> {
        let l = self
            .live
            .get(&id.0)
            .ok_or_else(|| Error::UnknownSandbox(id.0.clone()))?;
        let line = std::iter::once(cmd.program.as_str())
            .chain(cmd.args.iter().map(|s| s.as_str()))
            .collect::<Vec<_>>()
            .join(" ");
        let deny = |this: &Self, why: String| {
            let seq = this.log(
                &id.0,
                "exec",
                "deny",
                &format!("{why}: {}", clip(&line, 400)),
            );
            Ok(ExecOutcome::Denied {
                reason: why,
                audit_seq: seq,
            })
        };
        if l.profile.expiry.is_some_and(|e| SystemTime::now() >= e) {
            return deny(self, "sandbox expired".into());
        }
        if let Some(g) = grants.git.iter().find(|g| !l.profile.git.contains(g)) {
            return deny(
                self,
                format!("grant git {} exceeds the profile", g.as_str()),
            );
        }
        let base = cmd
            .program
            .rsplit('/')
            .next()
            .unwrap_or(&cmd.program)
            .to_string();
        if let Some(allowed) = &l.profile.commands
            && !allowed.contains(&base)
        {
            return deny(self, format!("command {base} not allowed"));
        }
        let need: BTreeSet<GitOp> = crate::git_ops_needed(&cmd.program, &cmd.args);
        if let Some(op) = need.iter().find(|o| !grants.git.contains(o)) {
            return deny(self, format!("git {} not granted", op.as_str()));
        }
        let env = self.worker_env(l);
        let (profile_path, workdir, digest) = (
            l.profile_path.clone(),
            l.profile.workdir.clone(),
            l.digest.clone(),
        );
        let exec_seq = self.log(
            &id.0,
            "exec",
            "allow",
            &format!("profile_sha256={digest} cmd={}", clip(&line, 400)),
        );
        let mut child = Command::new(&self.launcher)
            .arg("-f")
            .arg(&profile_path)
            .arg(&cmd.program)
            .args(&cmd.args)
            .current_dir(&workdir)
            .env_clear()
            .envs(env)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pgid = child.id();
        if let Some(l) = self.live.get_mut(&id.0) {
            l.pgids.push(pgid);
        }
        let out = reader(child.stdout.take().expect("piped"));
        let err = reader(child.stderr.take().expect("piped"));
        let start = Instant::now();
        let (status, timed_out) = loop {
            if let Some(s) = child.try_wait()? {
                break (s.code(), false);
            }
            if start.elapsed() >= cmd.timeout {
                kill_group(pgid);
                let _ = child.wait();
                break (None, true);
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        // A background descendant may keep the pipes open; give the readers a moment, never block on it.
        std::thread::sleep(Duration::from_millis(100));
        let (stdout, stderr) = (take(&out), take(&err));
        if stderr.starts_with(APPLY_FAILED) {
            self.log(&id.0, "exit", "unavailable", stderr.trim());
            return Err(Error::Unavailable(stderr.trim().to_string()));
        }
        let decision = match (status, timed_out) {
            (_, true) => "timeout".to_string(),
            (Some(c), _) => format!("status={c}"),
            (None, _) => "killed".into(),
        };
        let eperm = stderr.contains("Operation not permitted")
            || stdout.contains("Operation not permitted");
        let seq = self.log(
            &id.0,
            "exit",
            &decision,
            &format!(
                "exec_seq={exec_seq} eperm={eperm} stderr={}",
                clip(stderr.trim(), 300)
            ),
        );
        Ok(ExecOutcome::Ran {
            status,
            stdout,
            stderr,
            timed_out,
            audit_seq: seq,
        })
    }

    fn snapshot(&mut self, id: &SandboxId) -> Result<Snapshot> {
        let l = self
            .live
            .get(&id.0)
            .ok_or_else(|| Error::UnknownSandbox(id.0.clone()))?;
        let p = &l.profile;
        let mut s = String::from("knobler-sandbox-snapshot 1\n");
        s.push_str(&format!("id {}\n", pct(&id.0)));
        for r in &p.read_roots {
            s.push_str(&format!("read_root {}\n", pct(&r.to_string_lossy())));
        }
        for r in &p.write_roots {
            s.push_str(&format!("write_root {}\n", pct(&r.to_string_lossy())));
        }
        for d in &p.network {
            s.push_str(&format!("net {}\n", pct(&d.to_string())));
        }
        if let Some(c) = &p.commands {
            s.push_str("commands_restricted 1\n");
            for x in c {
                s.push_str(&format!("command {}\n", pct(x)));
            }
        }
        for g in &p.git {
            s.push_str(&format!("git {}\n", g.as_str()));
        }
        if let Some(e) = p.expiry {
            s.push_str(&format!(
                "expiry_ms {}\n",
                e.duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            ));
        }
        s.push_str(&format!("workdir {}\n", pct(&p.workdir.to_string_lossy())));
        for (k, v) in &p.env {
            s.push_str(&format!("env {} {}\n", pct(k), pct(v)));
        }
        let path = l.dir.join("snapshot.txt");
        std::fs::write(&path, &s)?;
        let digest = hex(&Sha256::digest(s.as_bytes()));
        self.log(
            &id.0,
            "snapshot",
            "allow",
            &format!("snapshot_sha256={digest}"),
        );
        Ok(Snapshot { path })
    }

    fn restore(&mut self, snapshot: &Snapshot) -> Result<SandboxId> {
        let text = std::fs::read_to_string(&snapshot.path)?;
        let digest = hex(&Sha256::digest(text.as_bytes()));
        let mut lines = text.lines();
        if lines.next() != Some("knobler-sandbox-snapshot 1") {
            return Err(Error::InvalidProfile("not a sandbox snapshot".into()));
        }
        let mut p = Profile::default();
        let mut id = None;
        let mut restricted = false;
        let mut cmds = BTreeSet::new();
        let bad = |l: &str| Error::InvalidProfile(format!("snapshot line: {l}"));
        for l in lines {
            let mut it = l.splitn(3, ' ');
            let (k, v, v2) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next());
            let v = unpct(v).ok_or_else(|| bad(l))?;
            match k {
                "id" => id = Some(v),
                "read_root" => p.read_roots.push(v.into()),
                "write_root" => p.write_roots.push(v.into()),
                "net" => p
                    .network
                    .push(Destination::parse(&v).ok_or_else(|| bad(l))?),
                "commands_restricted" => restricted = true,
                "command" => {
                    cmds.insert(v);
                }
                "git" => {
                    p.git.insert(GitOp::parse(&v).ok_or_else(|| bad(l))?);
                }
                "expiry_ms" => {
                    let ms: u64 = v.parse().map_err(|_| bad(l))?;
                    p.expiry = Some(UNIX_EPOCH + Duration::from_millis(ms));
                }
                "workdir" => p.workdir = v.into(),
                "env" => p
                    .env
                    .push((v, unpct(v2.ok_or_else(|| bad(l))?).ok_or_else(|| bad(l))?)),
                _ => return Err(bad(l)),
            }
        }
        if restricted {
            p.commands = Some(cmds);
        }
        let id = id.ok_or_else(|| Error::InvalidProfile("snapshot without id".into()))?;
        if id.is_empty() || id.contains('/') || id.contains("..") {
            return Err(Error::InvalidProfile("bad sandbox id".into()));
        }
        // The snapshot must be the provider's own file for that sandbox, not a copy placed elsewhere.
        let own = self
            .state_dir
            .join("sandboxes")
            .join(&id)
            .join("snapshot.txt");
        if std::fs::canonicalize(&snapshot.path).ok() != Some(own) {
            return Err(Error::InvalidProfile(
                "snapshot is not in the provider state".into(),
            ));
        }
        if self.live.contains_key(&id) {
            return Err(Error::InvalidProfile(format!(
                "sandbox {id} is already live"
            )));
        }
        let p = self.normalise(&p)?;
        self.log(
            &id,
            "restore",
            "begin",
            &format!("snapshot_sha256={digest}"),
        );
        self.bring_up(&id, p, "restore")
    }

    fn destroy(&mut self, id: &SandboxId) -> Result<()> {
        let l = self
            .live
            .remove(&id.0)
            .ok_or_else(|| Error::UnknownSandbox(id.0.clone()))?;
        for g in &l.pgids {
            kill_group(*g);
        }
        drop(l.proxy);
        // The sandbox directory (worker home and temp) is kept: deleting data needs an owner decision.
        self.log(
            &id.0,
            "destroy",
            "allow",
            &format!("killed_groups={}", l.pgids.len()),
        );
        Ok(())
    }
}

impl Drop for HostProvider {
    fn drop(&mut self) {
        let ids: Vec<String> = self.live.keys().cloned().collect();
        for id in ids {
            let _ = self.destroy(&SandboxId(id));
        }
    }
}

fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_./:*@+,=".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    if o.is_empty() { "%".into() } else { o }
}

fn unpct(s: &str) -> Option<String> {
    if s == "%" {
        return Some(String::new());
    }
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            o.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(o).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_round_trips() {
        for s in ["", "/a b/ק", "x%y\nz", "github.com:443"] {
            assert_eq!(unpct(&pct(s)).as_deref(), Some(s));
        }
    }
}

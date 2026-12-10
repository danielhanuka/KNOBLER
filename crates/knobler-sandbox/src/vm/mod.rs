//! Linux VM backend (`vm` in docs/CONTRACTS.md).
//!
//! [`open_default`] is always the macOS host backend. [`open_portable`] returns this backend only when
//! the installed OS, RAM and a Linux runtime qualify; otherwise it returns the host and nothing here
//! runs. Qualification follows Apple container's requirements (Apple silicon, macOS 26+) plus an 8 GiB
//! RAM floor so a 1 GiB guest leaves memory for the Mac. The guest has no default route and no
//! passwordless sudo. Its HTTP(S) proxy is the provider's egress allowlist, reached through [`forward`].

mod container;
mod forward;
mod lima;
mod wait;

use crate::audit::{AuditLog, hex};
use crate::egress::EgressProxy;
use crate::host::HostProvider;
use crate::{
    Cmd, Destination, Error, ExecOutcome, GitOp, Grants, Profile, Result, SandboxId,
    SandboxProvider, Snapshot,
};
use forward::Door;
use lima::Instance;
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Apple container's pinned README: macOS 26 or later, Apple silicon.
pub const MIN_MACOS_MAJOR: u32 = 26;
/// One GiB is Apple container's default guest (`docs/resource-usage.md` at the pinned commit) and the
/// size this backend requests. The host must have 8 GiB so that reservation stays a fraction of RAM.
pub const MIN_RAM_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// OS, RAM and runtime measured on this machine. Printed into evidence; not a guess.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measurement {
    pub os_name: String,
    pub os_version: String,
    pub os_major: Option<u32>,
    pub arch: String,
    pub ram_bytes: u64,
    pub hypervisor: String,
    pub os_qualifies: bool,
    pub ram_qualifies: bool,
    pub container_cli: Option<PathBuf>,
    pub container_system_running: bool,
    pub limactl: Option<PathBuf>,
    pub portable_uses_vm: bool,
    pub detail: String,
}

impl fmt::Display for Measurement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "os={} version={} major={:?} arch={} ram_bytes={} hypervisor={} os_ok={} ram_ok={} container_cli={} container_running={} limactl={} portable_vm={} detail={}",
            self.os_name,
            self.os_version,
            self.os_major,
            self.arch,
            self.ram_bytes,
            self.hypervisor,
            self.os_qualifies,
            self.ram_qualifies,
            self.container_cli
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "absent".into()),
            self.container_system_running,
            self.limactl
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "absent".into()),
            self.portable_uses_vm,
            self.detail
        )
    }
}

pub fn qualifies(major: Option<u32>, arch: &str, ram_bytes: u64, runtime: bool) -> bool {
    major.is_some_and(|m| m >= MIN_MACOS_MAJOR)
        && matches!(arch, "aarch64" | "arm64")
        && ram_bytes >= MIN_RAM_BYTES
        && runtime
}

pub fn measure() -> Measurement {
    let os_name = if cfg!(target_os = "macos") {
        sw_vers("-productName")
    } else {
        std::env::consts::OS.to_string()
    };
    let os_version = if cfg!(target_os = "macos") {
        sw_vers("-productVersion")
    } else {
        String::new()
    };
    let os_major = major_of(&os_version);
    let uname = command_trim("uname", &["-m"]);
    let arch = if uname.is_empty() {
        std::env::consts::ARCH.to_string()
    } else {
        uname
    };
    let arch_ok = matches!(arch.as_str(), "aarch64" | "arm64")
        || matches!(std::env::consts::ARCH, "aarch64" | "arm64");
    let ram_bytes = sysctl("hw.memsize")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let hypervisor = sysctl("kern.hv_support").unwrap_or_else(|| "absent".into());
    let container_cli = which("container").or_else(|| existing("/usr/local/bin/container"));
    let container_system_running = container_cli
        .as_deref()
        .is_some_and(container::system_running);
    let limactl = which("limactl").or_else(|| existing("/opt/homebrew/bin/limactl"));
    let os_qualifies =
        cfg!(target_os = "macos") && arch_ok && os_major.is_some_and(|m| m >= MIN_MACOS_MAJOR);
    let ram_qualifies = ram_bytes >= MIN_RAM_BYTES;
    let runtime = container_system_running || limactl.is_some();
    let portable_uses_vm = os_qualifies && ram_qualifies && runtime;
    let detail = if portable_uses_vm && container_system_running {
        "portable workloads use the Apple container guest".into()
    } else if portable_uses_vm {
        "portable workloads use the Lima vz guest; Apple container is not running".into()
    } else if !os_qualifies {
        format!("OS does not qualify (need macOS {MIN_MACOS_MAJOR}+ on Apple silicon)")
    } else if !ram_qualifies {
        format!("RAM {ram_bytes} is below {MIN_RAM_BYTES}")
    } else {
        "no Linux VM runtime (container system is not running and limactl is absent)".into()
    };
    Measurement {
        os_name,
        os_version,
        os_major,
        arch,
        ram_bytes,
        hypervisor,
        os_qualifies,
        ram_qualifies,
        container_cli,
        container_system_running,
        limactl,
        portable_uses_vm,
        detail,
    }
}

/// The host backend. Stays the default whether or not a Linux guest is available.
pub fn open_default(state_dir: &Path) -> Result<Provider> {
    Ok(Provider::Host(HostProvider::new(state_dir)?))
}

/// Linux guest for a portable workload when [`measure`] says this Mac qualifies; otherwise the host.
pub fn open_portable(state_dir: &Path) -> Result<Provider> {
    if measure().portable_uses_vm {
        Ok(Provider::Vm(VmProvider::new(state_dir)?))
    } else {
        open_default(state_dir)
    }
}

pub enum Provider {
    Host(HostProvider),
    Vm(VmProvider),
}

impl SandboxProvider for Provider {
    fn create(&mut self, profile: &Profile) -> Result<SandboxId> {
        match self {
            Provider::Host(p) => p.create(profile),
            Provider::Vm(p) => p.create(profile),
        }
    }
    fn exec(&mut self, id: &SandboxId, cmd: &Cmd, grants: &Grants) -> Result<ExecOutcome> {
        match self {
            Provider::Host(p) => p.exec(id, cmd, grants),
            Provider::Vm(p) => p.exec(id, cmd, grants),
        }
    }
    fn snapshot(&mut self, id: &SandboxId) -> Result<Snapshot> {
        match self {
            Provider::Host(p) => p.snapshot(id),
            Provider::Vm(p) => p.snapshot(id),
        }
    }
    fn restore(&mut self, snapshot: &Snapshot) -> Result<SandboxId> {
        match self {
            Provider::Host(p) => p.restore(snapshot),
            Provider::Vm(p) => p.restore(snapshot),
        }
    }
    fn destroy(&mut self, id: &SandboxId) -> Result<()> {
        match self {
            Provider::Host(p) => p.destroy(id),
            Provider::Vm(p) => p.destroy(id),
        }
    }
}

enum RuntimeKind {
    Container,
    Lima,
}

struct Live {
    profile: Profile,
    dir: PathBuf,
    digest: String,
    proxy: EgressProxy,
    door: Door,
    instance: Option<Instance>,
    container_name: Option<String>,
    gateway: String,
    mounts: Vec<(PathBuf, String, bool)>,
    guest_workdir: String,
    kind: RuntimeKind,
}

pub struct VmProvider {
    state_dir: PathBuf,
    home: PathBuf,
    audit: AuditLog,
    live: HashMap<String, Live>,
    lima: Option<PathBuf>,
    /// Short directory. Lima puts a Unix socket under it, and the path must stay under 104 bytes.
    lima_home: PathBuf,
    container_bin: Option<PathBuf>,
    prefer_container: bool,
}

impl VmProvider {
    pub fn new(state_dir: &Path) -> Result<VmProvider> {
        std::fs::create_dir_all(state_dir.join("sandboxes"))?;
        let state_dir = std::fs::canonicalize(state_dir)?;
        let home = std::fs::canonicalize(
            std::env::var("HOME").map_err(|_| Error::InvalidProfile("HOME is not set".into()))?,
        )?;
        let m = measure();
        if m.limactl.is_none() && !m.container_system_running {
            return Err(Error::Unavailable(
                "no Linux VM runtime: container system is not running and limactl is absent".into(),
            ));
        }
        let audit = AuditLog::open(&state_dir.join("audit.jsonl"))?;
        Ok(VmProvider {
            state_dir,
            home,
            audit,
            live: HashMap::new(),
            lima: m.limactl,
            lima_home: std::env::temp_dir().join(format!("k{:x}", std::process::id())),
            container_bin: m.container_cli,
            prefer_container: m.container_system_running,
        })
    }

    pub fn audit_path(&self) -> PathBuf {
        self.state_dir.join("audit.jsonl")
    }

    /// Lima rejects instance names whose `ssh.sock` path would reach UNIX_PATH_MAX.
    fn instance_name(&self) -> String {
        format!(
            "v{:x}{:03x}",
            self.live.len() & 0xf,
            (now_ms() as u32) & 0xfff
        )
    }

    fn log(&self, sb: &str, kind: &str, decision: &str, detail: &str) -> u64 {
        self.audit.append(sb, kind, decision, detail).unwrap_or(0)
    }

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
        if n.write_roots.is_empty() {
            return Err(Error::InvalidProfile(
                "a Linux guest needs a write root to mount".into(),
            ));
        }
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

    fn bring_up(&mut self, id: &str, profile: Profile, kind: &str) -> Result<SandboxId> {
        let m = measure();
        if !m.os_qualifies || !m.ram_qualifies {
            let why = format!("this Mac does not qualify: {m}");
            self.log(id, kind, "unavailable", &why);
            return Err(Error::Unavailable(why));
        }
        let mounts = mount_map(&profile);
        let guest_workdir = translate(&profile.workdir, &mounts)?;
        let dir = self.state_dir.join("sandboxes").join(id);
        std::fs::create_dir_all(&dir)?;
        let proxy = EgressProxy::start(id, profile.network.clone(), self.audit.clone())?;
        let door = Door::start(SocketAddr::from(([127, 0, 0, 1], proxy.port())))?;
        let digest = profile_digest(&profile);
        let (instance, container_name, gateway, runtime) = if self.prefer_container {
            match self.boot_container(id, &mounts, door.port()) {
                Ok((name, gw)) => (None, Some(name), gw, RuntimeKind::Container),
                Err(e) => {
                    self.log(id, kind, "unavailable", &e.to_string());
                    return Err(e);
                }
            }
        } else {
            match self.boot_lima(id, &dir, &mounts) {
                Ok((inst, gw)) => (Some(inst), None, gw, RuntimeKind::Lima),
                Err(e) => {
                    self.log(id, kind, "unavailable", &e.to_string());
                    return Err(e);
                }
            }
        };
        self.log(
            id,
            kind,
            "allow",
            &format!(
                "profile_sha256={digest} guest_workdir={guest_workdir} gateway={gateway} proxy_door={} write=[{}]",
                door.port(),
                mounts
                    .iter()
                    .filter(|(_, _, w)| *w)
                    .map(|(h, g, _)| format!("{}->{g}", h.display()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        );
        self.live.insert(
            id.into(),
            Live {
                profile,
                dir,
                digest,
                proxy,
                door,
                instance,
                container_name,
                gateway,
                mounts,
                guest_workdir,
                kind: runtime,
            },
        );
        Ok(SandboxId(id.into()))
    }

    fn boot_lima(
        &self,
        id: &str,
        dir: &Path,
        mounts: &[(PathBuf, String, bool)],
    ) -> Result<(Instance, String)> {
        let bin = self
            .lima
            .as_ref()
            .ok_or_else(|| Error::Unavailable("limactl is absent".into()))?;
        let home = &self.lima_home;
        let yaml = dir.join("lima.yaml");
        std::fs::write(&yaml, lima::config_yaml(mounts))?;
        let instance = lima::start(bin, home, id, &yaml)?;
        let report = self.preflight_lima(&instance)?;
        Ok((instance, report))
    }

    fn preflight_lima(&self, instance: &Instance) -> Result<String> {
        let script = r#"
echo UNAME $(uname -s)
echo SUDO $(sudo -n true >/dev/null 2>&1 && echo yes || echo no)
echo ROUTE4
ip -4 route show default || true
echo ROUTE6
ip -6 route show default 2>/dev/null || true
echo NAMESERVER $(awk '/^nameserver /{print $2; exit}' /etc/resolv.conf)
echo END
"#;
        let mut last = String::new();
        for _ in 0..25 {
            let finished = instance.shell(
                &["sh".into(), "-c".into(), script.into()],
                Duration::from_secs(30),
            )?;
            last = format!("{}\n{}", finished.stdout, finished.stderr);
            let sudo_no = last.lines().any(|l| l.trim() == "SUDO no");
            let linux = last.lines().any(|l| l.trim() == "UNAME Linux");
            let (route4, route6) = route_blocks(&last);
            if linux && sudo_no && route4.is_empty() && route6.is_empty() {
                let gw =
                    nameserver(&finished.stdout).or_else(|| gateway_from_link(&finished.stdout));
                return gw.ok_or_else(|| {
                    Error::Unavailable(format!(
                        "guest has no gateway address: {}",
                        clip(&finished.stdout)
                    ))
                });
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        Err(Error::Unavailable(format!(
            "guest preflight failed (need Linux, no sudo, no default route): {}",
            clip(&last)
        )))
    }

    fn boot_container(
        &self,
        id: &str,
        mounts: &[(PathBuf, String, bool)],
        _door: u16,
    ) -> Result<(String, String)> {
        let bin = self
            .container_bin
            .as_ref()
            .ok_or_else(|| Error::Unavailable("container CLI is absent".into()))?;
        let mounted: Vec<(PathBuf, &str, bool)> = mounts
            .iter()
            .map(|(host, guest, writable)| (host.clone(), guest.as_str(), *writable))
            .collect();
        let plan = container::plan(id, &mounted);
        let net = run_bin(bin, &plan.network_args, Duration::from_secs(60))?;
        if !net.status.success()
            && !net.stderr.contains("already exists")
            && !net.stdout.contains("already exists")
        {
            return Err(Error::Unavailable(format!(
                "container network create: {}",
                clip(&format!("{}{}", net.stderr, net.stdout))
            )));
        }
        let run = run_bin(bin, &plan.run_args, Duration::from_secs(180))?;
        if !run.status.success() {
            let _ = run_bin(
                bin,
                &["delete".into(), "--force".into(), id.into()],
                Duration::from_secs(30),
            );
            return Err(Error::Unavailable(format!(
                "container run: {}",
                clip(&format!("{}{}", run.stderr, run.stdout))
            )));
        }
        let inspect = run_bin(
            bin,
            &[
                "exec".into(),
                id.into(),
                "sh".into(),
                "-c".into(),
                "uname -s; ip -4 route; ip -6 route 2>/dev/null || true".into(),
            ],
            Duration::from_secs(30),
        )?;
        if !inspect.stdout.contains("Linux") {
            return Err(Error::Unavailable(format!(
                "container guest is not Linux: {}",
                clip(&inspect.stdout)
            )));
        }
        let gw = gateway_from_link(&inspect.stdout).ok_or_else(|| {
            Error::Unavailable(format!(
                "container guest has no gateway: {}",
                clip(&inspect.stdout)
            ))
        })?;
        Ok((id.to_string(), gw))
    }
}

impl SandboxProvider for VmProvider {
    fn create(&mut self, profile: &Profile) -> Result<SandboxId> {
        let profile = self.normalise(profile)?;
        let id = self.instance_name();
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
            let seq = this.log(&id.0, "exec", "deny", &format!("{why}: {}", clip(&line)));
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
        let proxy = format!("http://{}:{}", l.gateway, l.door.port());
        let workdir = l.guest_workdir.clone();
        let env = l.profile.env.clone();
        let digest = l.digest.clone();
        let proxy_port = l.proxy.port();
        let nmounts = l.mounts.len();
        let script = wrapper(&proxy, &workdir, &env, &guest_body(cmd));
        let exec_seq = self.log(
            &id.0,
            "exec",
            "allow",
            &format!(
                "profile_sha256={digest} proxy={proxy_port} mounts={nmounts} cmd={}",
                clip(&line)
            ),
        );
        let finished = match &l.kind {
            RuntimeKind::Lima => {
                let inst = l
                    .instance
                    .as_ref()
                    .ok_or_else(|| Error::Unavailable("lima instance missing".into()))?;
                inst.shell(&["sh".into(), "-c".into(), script], cmd.timeout)
            }
            RuntimeKind::Container => {
                let bin = self
                    .container_bin
                    .as_ref()
                    .ok_or_else(|| Error::Unavailable("container CLI is absent".into()))?;
                let name = l.container_name.clone().unwrap_or_default();
                run_bin(
                    bin,
                    &[
                        "exec".into(),
                        "--workdir".into(),
                        workdir,
                        "--env".into(),
                        format!("http_proxy={proxy}"),
                        "--env".into(),
                        format!("https_proxy={proxy}"),
                        "--env".into(),
                        format!("HTTP_PROXY={proxy}"),
                        "--env".into(),
                        format!("HTTPS_PROXY={proxy}"),
                        name,
                        "sh".into(),
                        "-c".into(),
                        script,
                    ],
                    cmd.timeout,
                )
            }
        };
        let finished = match finished {
            Ok(f) => f,
            Err(Error::Unavailable(why)) if why.contains("timed out") => {
                let seq = self.log(&id.0, "exit", "timeout", &clip(&why));
                return Ok(ExecOutcome::Ran {
                    status: None,
                    stdout: String::new(),
                    stderr: why,
                    timed_out: true,
                    audit_seq: seq,
                });
            }
            Err(e) => return Err(e),
        };
        let decision = format!("status={}", finished.status.code().unwrap_or(-1));
        let seq = self.log(
            &id.0,
            "exit",
            &decision,
            &format!(
                "exec_seq={exec_seq} stderr={}",
                clip(finished.stderr.trim())
            ),
        );
        Ok(ExecOutcome::Ran {
            status: finished.status.code(),
            stdout: finished.stdout,
            stderr: finished.stderr,
            timed_out: false,
            audit_seq: seq,
        })
    }

    fn snapshot(&mut self, id: &SandboxId) -> Result<Snapshot> {
        let l = self
            .live
            .get(&id.0)
            .ok_or_else(|| Error::UnknownSandbox(id.0.clone()))?;
        let text = encode_snapshot(id, &l.profile);
        let path = l.dir.join("snapshot.txt");
        std::fs::write(&path, &text)?;
        let digest = hex(&Sha256::digest(text.as_bytes()));
        self.log(
            id.0.as_str(),
            "snapshot",
            "allow",
            &format!("snapshot_sha256={digest}"),
        );
        Ok(Snapshot { path })
    }

    fn restore(&mut self, snapshot: &Snapshot) -> Result<SandboxId> {
        let text = std::fs::read_to_string(&snapshot.path)?;
        let profile = decode_snapshot(&text)?;
        let id = self.instance_name();
        self.bring_up(&id, profile, "restore")
    }

    fn destroy(&mut self, id: &SandboxId) -> Result<()> {
        let Some(live) = self.live.remove(&id.0) else {
            return Err(Error::UnknownSandbox(id.0.clone()));
        };
        if let Some(name) = &live.container_name
            && let Some(bin) = &self.container_bin
        {
            let _ = run_bin(
                bin,
                &["delete".into(), "--force".into(), name.clone()],
                Duration::from_secs(30),
            );
            let _ = run_bin(
                bin,
                &["network".into(), "delete".into(), format!("knobler-{name}")],
                Duration::from_secs(30),
            );
        }
        drop(live);
        self.log(&id.0, "destroy", "allow", "stopped");
        Ok(())
    }
}

fn mount_map(p: &Profile) -> Vec<(PathBuf, String, bool)> {
    let mut mounts = Vec::new();
    for (i, r) in p.write_roots.iter().enumerate() {
        mounts.push((r.clone(), format!("/mnt/knobler/w{i}"), true));
    }
    for (i, r) in p.read_roots.iter().enumerate() {
        if p.write_roots
            .iter()
            .any(|w| r.starts_with(w) || w.starts_with(r))
        {
            continue;
        }
        mounts.push((r.clone(), format!("/mnt/knobler/r{i}"), false));
    }
    mounts
}

fn translate(path: &Path, mounts: &[(PathBuf, String, bool)]) -> Result<String> {
    let mut best: Option<(&Path, &str)> = None;
    for (host, guest, _) in mounts {
        if path.starts_with(host)
            && best
                .map(|(h, _)| host.components().count() > h.components().count())
                .unwrap_or(true)
        {
            best = Some((host, guest));
        }
    }
    let Some((host, guest)) = best else {
        return Err(Error::InvalidProfile(format!(
            "path {} is not inside a mounted root",
            path.display()
        )));
    };
    let rel = path.strip_prefix(host).unwrap_or(Path::new(""));
    let mut out = guest.to_string();
    for c in rel.components() {
        if let std::path::Component::Normal(s) = c {
            out.push('/');
            out.push_str(&s.to_string_lossy());
        }
    }
    Ok(out)
}

fn guest_body(cmd: &Cmd) -> String {
    let sh = cmd
        .program
        .rsplit('/')
        .next()
        .unwrap_or(cmd.program.as_str())
        == "sh";
    if sh && cmd.args.first().map(String::as_str) == Some("-c") {
        return cmd.args.get(1).cloned().unwrap_or_default();
    }
    let mut s = String::from("exec");
    s.push(' ');
    s.push_str(&sh_quote(&cmd.program));
    for a in &cmd.args {
        s.push(' ');
        s.push_str(&sh_quote(a));
    }
    s
}

fn wrapper(proxy: &str, workdir: &str, env: &[(String, String)], body: &str) -> String {
    let mut s = String::new();
    s.push_str(
        "if sudo -n true >/dev/null 2>&1; then echo 'sudo still available' >&2; exit 99; fi\n",
    );
    s.push_str("if ip -4 route show default 2>/dev/null | grep -q .; then echo 'default route present' >&2; exit 99; fi\n");
    s.push_str("if ip -6 route show default 2>/dev/null | grep -q .; then echo 'default route present' >&2; exit 99; fi\n");
    for key in [
        "http_proxy",
        "https_proxy",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "all_proxy",
    ] {
        s.push_str(&format!("export {key}={}\n", sh_quote(proxy)));
    }
    s.push_str("export NO_PROXY=\nexport no_proxy=\n");
    for (k, v) in env {
        if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            s.push_str(&format!("export {k}={}\n", sh_quote(v)));
        }
    }
    s.push_str(&format!("cd {}\n", sh_quote(workdir)));
    s.push_str(body);
    s.push('\n');
    s
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn profile_digest(p: &Profile) -> String {
    let mut s = String::new();
    for r in &p.write_roots {
        s.push_str(&r.to_string_lossy());
        s.push('\n');
    }
    for d in &p.network {
        s.push_str(&d.to_string());
        s.push('\n');
    }
    hex(&Sha256::digest(s.as_bytes()))
}

fn encode_snapshot(id: &SandboxId, p: &Profile) -> String {
    let mut s = String::from("knobler-sandbox-vm-snapshot 1\n");
    s.push_str(&format!("id {}\n", id.0));
    for r in &p.read_roots {
        s.push_str(&format!("read {}\n", r.display()));
    }
    for r in &p.write_roots {
        s.push_str(&format!("write {}\n", r.display()));
    }
    for d in &p.network {
        s.push_str(&format!("net {d}\n"));
    }
    if let Some(c) = &p.commands {
        s.push_str("commands_restricted 1\n");
        for x in c {
            s.push_str(&format!("command {x}\n"));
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
    s.push_str(&format!("workdir {}\n", p.workdir.display()));
    for (k, v) in &p.env {
        s.push_str(&format!("env {k} {v}\n"));
    }
    s
}

fn decode_snapshot(text: &str) -> Result<Profile> {
    let mut lines = text.lines();
    if lines.next() != Some("knobler-sandbox-vm-snapshot 1") {
        return Err(Error::InvalidProfile("not a vm snapshot".into()));
    }
    let mut p = Profile::default();
    let mut restricted = false;
    let mut cmds = BTreeSet::new();
    for l in lines {
        let Some((k, v)) = l.split_once(' ') else {
            continue;
        };
        match k {
            "read" => p.read_roots.push(PathBuf::from(v)),
            "write" => p.write_roots.push(PathBuf::from(v)),
            "net" => {
                p.network.push(
                    Destination::parse(v)
                        .ok_or_else(|| Error::InvalidProfile(format!("net {v}")))?,
                );
            }
            "commands_restricted" => restricted = true,
            "command" => {
                cmds.insert(v.to_string());
            }
            "git" => {
                if let Some(op) = GitOp::parse(v) {
                    p.git.insert(op);
                }
            }
            "expiry_ms" => {
                if let Ok(ms) = v.parse::<u64>() {
                    p.expiry = Some(UNIX_EPOCH + Duration::from_millis(ms));
                }
            }
            "workdir" => p.workdir = PathBuf::from(v),
            "env" => {
                if let Some((ek, ev)) = v.split_once(' ') {
                    p.env.push((ek.to_string(), ev.to_string()));
                }
            }
            _ => {}
        }
    }
    if restricted {
        p.commands = Some(cmds);
    }
    Ok(p)
}

fn route_blocks(text: &str) -> (String, String) {
    fn block(text: &str, start: &str, end: &[&str]) -> String {
        let mut on = false;
        let mut out = String::new();
        for line in text.lines() {
            if line.trim() == start {
                on = true;
                continue;
            }
            if on && end.iter().any(|e| line.trim() == *e || line.starts_with(e)) {
                break;
            }
            if on && !line.trim().is_empty() {
                out.push_str(line.trim());
                out.push('\n');
            }
        }
        out
    }
    (
        block(text, "ROUTE4", &["ROUTE6", "END", "UNAME", "SUDO"]),
        block(
            text,
            "ROUTE6",
            &["END", "UNAME", "SUDO", "ROUTE4", "NAMESERVER", "LINK"],
        ),
    )
}

fn nameserver(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let ip = l.trim().strip_prefix("NAMESERVER ")?.trim();
        ip.parse::<std::net::Ipv4Addr>().ok()?;
        Some(ip.to_string())
    })
}

fn gateway_from_link(text: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some("default") && parts.next() == Some("via") {
            return parts.next().map(|s| s.to_string());
        }
    }
    // Link route only, after the default is gone: "192.168.5.0/24 dev eth0 ...".
    for line in text.lines() {
        let Some(cidr) = line.split_whitespace().next() else {
            continue;
        };
        let Some((addr, "24")) = cidr.split_once('/') else {
            continue;
        };
        let Some(prefix) = addr.strip_suffix(".0") else {
            continue;
        };
        return Some(format!("{prefix}.2"));
    }
    None
}

fn run_bin(bin: &Path, args: &[String], timeout: Duration) -> Result<wait::Finished> {
    let mut cmd = Command::new(bin);
    cmd.args(args).stdin(std::process::Stdio::null());
    wait::finish(&mut cmd, timeout)
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn clip(s: &str) -> String {
    let t: String = s.chars().take(500).collect();
    if t.chars().count() < s.chars().count() {
        format!("{t}…")
    } else {
        t
    }
}

fn sw_vers(flag: &str) -> String {
    command_trim("/usr/bin/sw_vers", &[flag])
}

fn sysctl(key: &str) -> Option<String> {
    let s = command_trim("/usr/sbin/sysctl", &["-n", key]);
    if s.is_empty() { None } else { Some(s) }
}

fn command_trim(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn major_of(version: &str) -> Option<u32> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())?
        .parse()
        .ok()
}

fn which(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}

fn existing(path: &str) -> Option<PathBuf> {
    let p = PathBuf::from(path);
    p.is_file().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualification_bounds() {
        let eight = MIN_RAM_BYTES;
        assert!(qualifies(Some(26), "arm64", eight, true));
        assert!(qualifies(Some(27), "aarch64", eight + 1, true));
        assert!(!qualifies(Some(25), "arm64", eight, true));
        assert!(!qualifies(Some(27), "x86_64", eight, true));
        assert!(!qualifies(Some(27), "arm64", eight - 1, true));
        assert!(!qualifies(Some(27), "arm64", eight, false));
        assert_eq!(major_of("27.2.1"), Some(27));
        assert_eq!(major_of(""), None);
    }

    #[test]
    fn lima_yaml_mounts_only_granted_roots() {
        let root = PathBuf::from("/tmp/knobler-work");
        let y = lima::config_yaml(&[(root.clone(), "/mnt/knobler/w0".into(), true)]);
        assert!(y.contains("/tmp/knobler-work"));
        assert!(y.contains("/mnt/knobler/w0"));
        assert!(y.contains("vmType: vz"));
        assert!(y.contains("memory: 1GiB"));
        assert!(y.contains("90-cloud-init-users"));
        assert!(!y.contains("location: \"~\""));
        assert!(!y.contains("/Users/"));
        assert!(y.contains("writable: true"));
    }

    #[test]
    fn container_plan_drops_caps_and_keeps_mounts_inside_roots() {
        let p = container::plan(
            "abc",
            &[(Path::new("/tmp/knobler-work"), "/mnt/knobler/w0", true)],
        );
        assert_eq!(p.network_args[0], "network");
        assert!(p.network_args.iter().any(|a| a == "--internal"));
        assert!(p.network_args.iter().any(|a| a == "knobler-abc"));
        let joined = p.run_args.join(" ");
        assert!(joined.contains("--memory 1G"));
        assert!(joined.contains("--cap-drop ALL"));
        assert!(joined.contains("type=bind,source=/tmp/knobler-work,target=/mnt/knobler/w0"));
        assert!(!joined.contains("/Users/"));
        assert!(joined.contains("sleep infinity"));
    }

    #[test]
    fn home_root_is_refused_before_any_guest_boots() {
        let m = measure();
        if !m.portable_uses_vm {
            eprintln!("skip home-root check; no runtime: {m}");
            return;
        }
        let scratch = std::env::temp_dir().join(format!("knobler-vm-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).unwrap();
        let mut prov = VmProvider::new(&scratch.join("state")).unwrap();
        let home = std::fs::canonicalize(std::env::var("HOME").unwrap()).unwrap();
        let profile = Profile {
            write_roots: vec![home.clone()],
            workdir: home,
            ..Profile::default()
        };
        match prov.create(&profile) {
            Err(Error::InvalidProfile(why)) => assert!(why.contains("home"), "{why}"),
            other => panic!("expected InvalidProfile, got {other:?}"),
        }
        let lima_home = scratch.join("state/lima");
        assert!(
            !lima_home.exists() || std::fs::read_dir(&lima_home).unwrap().next().is_none(),
            "a refused profile must not create a guest"
        );
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn gateway_parse_uses_link_when_default_is_gone() {
        let text = "192.168.5.0/24 dev eth0 proto dhcp scope link src 192.168.5.15\n";
        assert_eq!(gateway_from_link(text).as_deref(), Some("192.168.5.2"));
        let with = "default via 192.168.64.1 dev eth0\n";
        assert_eq!(gateway_from_link(with).as_deref(), Some("192.168.64.1"));
        assert_eq!(
            nameserver("NAMESERVER 192.168.5.2\n").as_deref(),
            Some("192.168.5.2")
        );
        assert_eq!(nameserver("NAMESERVER \n"), None);
    }
}

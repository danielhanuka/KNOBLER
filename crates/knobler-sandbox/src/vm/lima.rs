//! Lima guest (installed `limactl`, vz / Virtualization.framework). Not vendored.
//!
//! The instance lives under the provider's `LIMA_HOME`, never `~/.lima`. Mounts are only the profile
//! roots. A root boot script deletes the default route and the cloud-init passwordless sudo grant, so
//! the worker cannot open its own path to the internet.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::wait::Finished;
use crate::Result;

/// Alpine cloud image pinned to the digest Lima's 2.3.0 alpine-3.24 template records.
const ALPINE_URL: &str = "https://dl-cdn.alpinelinux.org/alpine/v3.24/releases/cloud/alpine-3.24.4-aarch64-cloudinit-r0.qcow2";
const ALPINE_DIGEST: &str = "sha512:a30a4f096adcdc193f27f15b3b6f3e84ec42aa1bc2b98042baa36f48bd9ae9b3175b4f18b8825992eea18304ed90e92d25f74fa6584d4267a4f5bcf8d6defb0d";

pub const GUEST_MEMORY: &str = "1GiB";

/// Root keeps this running so a DHCP renew cannot leave a default route in place, and so cloud-init's
/// NOPASSWD grant does not come back for the worker.
const PROVISION: &str = r#"#!/bin/sh
cat > /usr/local/sbin/knobler-no-default << 'EOF'
#!/bin/sh
while true; do
  rm -f /etc/sudoers.d/90-cloud-init-users
  ip -4 route del default 2>/dev/null || true
  ip -6 route del default 2>/dev/null || true
  sleep 0.2
done
EOF
chmod 755 /usr/local/sbin/knobler-no-default
if [ -x /sbin/openrc-run ]; then
  cat > /etc/init.d/knobler-no-default << 'EOF'
#!/sbin/openrc-run
command=/usr/local/sbin/knobler-no-default
command_background=true
pidfile=/run/knobler-no-default.pid
EOF
  chmod 755 /etc/init.d/knobler-no-default
  rc-update add knobler-no-default default || true
  rc-service knobler-no-default start || true
fi
if ! [ -s /run/knobler-no-default.pid ]; then
  nohup /usr/local/sbin/knobler-no-default >/var/log/knobler-no-default.log 2>&1 &
fi
ip -4 route del default 2>/dev/null || true
ip -6 route del default 2>/dev/null || true
rm -f /etc/sudoers.d/90-cloud-init-users
exit 0
"#;

pub struct Instance {
    bin: PathBuf,
    home: PathBuf,
    name: String,
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = Command::new(&self.bin)
            .args(["--tty=false", "delete", "-f", &self.name])
            .env("LIMA_HOME", &self.home)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

impl Instance {
    pub fn shell(&self, args: &[String], timeout: Duration) -> Result<Finished> {
        let mut cmd = Command::new(&self.bin);
        cmd.args(["--tty=false", "shell", &self.name, "--"])
            .args(args)
            .env("LIMA_HOME", &self.home)
            .env_remove("http_proxy")
            .env_remove("https_proxy")
            .env_remove("HTTP_PROXY")
            .env_remove("HTTPS_PROXY")
            .env_remove("ALL_PROXY")
            .stdin(std::process::Stdio::null());
        super::wait::finish(&mut cmd, timeout)
    }
}

/// `(host, guest mountpoint, writable)`.
pub fn config_yaml(mounts: &[(PathBuf, String, bool)]) -> String {
    let mut y = format!(
        r#"minimumLimaVersion: "2.0.0"
vmType: vz
cpus: 1
memory: {GUEST_MEMORY}
disk: "2GiB"
containerd:
  system: false
  user: false
mountType: virtiofs
images:
- location: {url}
  arch: aarch64
  digest: {digest}
ssh:
  loadDotSSHPubKeys: false
"#,
        url = yaml_quote(ALPINE_URL),
        digest = yaml_quote(ALPINE_DIGEST),
    );
    y.push_str("mounts:\n");
    if mounts.is_empty() {
        y.push_str("[]\n");
    }
    for (host, guest, writable) in mounts {
        y.push_str(&format!(
            "- location: {}\n  mountPoint: {}\n  writable: {}\n",
            yaml_quote(&host.display().to_string()),
            yaml_quote(guest),
            if *writable { "true" } else { "false" }
        ));
    }
    y.push_str("provision:\n- mode: system\n  script: |\n");
    for line in PROVISION.lines() {
        y.push_str("    ");
        y.push_str(line);
        y.push('\n');
    }
    y
}

fn yaml_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn start(bin: &Path, home: &Path, name: &str, yaml_path: &Path) -> Result<Instance> {
    std::fs::create_dir_all(home)?;
    let mut cmd = Command::new(bin);
    cmd.args([
        "--tty=false",
        "start",
        "--name",
        name,
        "--timeout",
        "3m",
        yaml_path
            .to_str()
            .ok_or_else(|| crate::Error::InvalidProfile("lima yaml path is not utf-8".into()))?,
    ])
    .env("LIMA_HOME", home)
    .stdin(std::process::Stdio::null());
    let finished = super::wait::finish(&mut cmd, Duration::from_secs(200))?;
    if !finished.status.success() {
        let _ = Command::new(bin)
            .args(["--tty=false", "delete", "-f", name])
            .env("LIMA_HOME", home)
            .output();
        return Err(crate::Error::Unavailable(format!(
            "limactl start exit {:?}: {}",
            finished.status.code(),
            clip(&finished.stderr)
        )));
    }
    Ok(Instance {
        bin: bin.to_path_buf(),
        home: home.to_path_buf(),
        name: name.to_string(),
    })
}

fn clip(s: &str) -> String {
    let t = s.trim();
    let n = t.chars().count();
    if n <= 800 {
        return t.to_string();
    }
    t.chars().skip(n - 800).collect()
}

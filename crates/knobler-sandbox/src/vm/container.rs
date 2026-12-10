//! Apple `container` command lines (apache-2.0, pinned in `KNOBLER-3-UPSTREAM.md`).
//!
//! Selected only when `container system status` reports the service running. The guest is attached to
//! an `--internal` network (host-only, macOS 26+) and a 1 GiB memory cap, with bind mounts limited to
//! the profile roots. This driver is not the one exercised on a machine that has no `container` CLI.

use std::path::Path;
use std::process::Command;

pub const IMAGE: &str = "alpine:3.24";
pub const MEMORY: &str = "1G";

pub struct Plan {
    pub network_args: Vec<String>,
    pub run_args: Vec<String>,
}

/// `mounts` entries are `(host path, guest path, writable)`.
pub fn plan(id: &str, mounts: &[(impl AsRef<Path>, &str, bool)]) -> Plan {
    let network_name = format!("knobler-{id}");
    let network_args = vec![
        "network".into(),
        "create".into(),
        "--internal".into(),
        network_name.clone(),
    ];
    let mut run_args = vec![
        "run".into(),
        "-d".into(),
        "--name".into(),
        id.into(),
        "--cpus".into(),
        "1".into(),
        "--memory".into(),
        MEMORY.into(),
        "--network".into(),
        network_name.clone(),
        "--user".into(),
        "65534:65534".into(),
        "--cap-drop".into(),
        "ALL".into(),
    ];
    for (host, guest, writable) in mounts {
        let mut spec = format!(
            "type=bind,source={},target={guest}",
            host.as_ref().display()
        );
        if !writable {
            spec.push_str(",readonly");
        }
        run_args.push("--mount".into());
        run_args.push(spec);
    }
    run_args.push(IMAGE.into());
    run_args.push("sleep".into());
    run_args.push("infinity".into());
    Plan {
        network_args,
        run_args,
    }
}

pub fn system_running(bin: &Path) -> bool {
    let Ok(out) = Command::new(bin).args(["system", "status"]).output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .to_ascii_lowercase();
    text.contains("running") && !text.contains("not running") && !text.contains("stopped")
}

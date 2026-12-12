//! Daemon binary checks that need no client. Also makes `cargo test` build the
//! `knoblerd` binary that the `kn` acceptance test drives.

use std::{fs, os::unix::fs::PermissionsExt, process::Command};

const DAEMON: &str = env!("CARGO_BIN_EXE_knoblerd");

#[test]
fn prints_a_user_launch_agent() {
    let root = tempfile::tempdir().unwrap();
    let output = Command::new(DAEMON)
        .arg("--root")
        .arg(root.path())
        .arg("--print-launch-agent")
        .output()
        .unwrap();
    assert!(output.status.success());
    let plist = String::from_utf8(output.stdout).unwrap();
    assert!(plist.contains("<string>com.knobler.knoblerd</string>"));
    assert!(plist.contains("<key>KeepAlive</key>") && plist.contains("<key>RunAtLoad</key>"));
    // A crash is restarted; `kn service stop` (clean exit 0) is not undone by launchd.
    assert!(plist.contains("<key>SuccessfulExit</key>\n    <false/>"));
    assert!(plist.contains(&format!("<string>{}</string>", root.path().display())));
    assert!(plist.contains("<string>47833</string>"));
}

#[test]
fn refuses_a_data_root_other_users_can_read() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("root");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    let output = Command::new(DAEMON)
        .arg("--root")
        .arg(&root)
        .arg("--port")
        .arg("0")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(77));
    assert!(String::from_utf8_lossy(&output.stderr).contains("אינה פרטית"));
    assert!(!root.join("daemon.sock").exists(), "no endpoint is created");
}

#[test]
fn the_launch_agent_carries_every_lan_argument() {
    let root = tempfile::tempdir().unwrap();
    let run = |extra: &[&str]| {
        Command::new(DAEMON)
            .arg("--root")
            .arg(root.path())
            .args(extra)
            .arg("--print-launch-agent")
            .output()
            .unwrap()
    };
    let plain = String::from_utf8(run(&[]).stdout).unwrap();
    assert!(!plain.contains("--lan"), "no --lan, no listener argument");
    let output = run(&["--lan", "192.168.1.20:47834", "--lan", "[fd00::5]:47835"]);
    assert!(output.status.success());
    let plist = String::from_utf8(output.stdout).unwrap();
    assert_eq!(plist.matches("<string>--lan</string>").count(), 2);
    assert!(plist.contains("<string>192.168.1.20:47834</string>"));
    assert!(plist.contains("<string>[fd00::5]:47835</string>"));
    // A public, unspecified or portless address never reaches a plist.
    for bad in [
        "8.8.8.8:4000",
        "0.0.0.0:4000",
        "100.64.0.1:4000",
        "192.168.1.20:0",
    ] {
        let output = run(&["--lan", bad]);
        assert_eq!(output.status.code(), Some(77), "{bad}");
        assert!(output.stdout.is_empty(), "{bad}");
    }
}

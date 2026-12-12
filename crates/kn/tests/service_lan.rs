//! T113 acceptance: the approved LAN listener lives under the login service.
//! `launchctl` is replaced (KNOBLER_LAUNCHCTL) by a script that does what launchd
//! does with the plist: run `ProgramArguments` as written, and kill the job on
//! `bootout`. HOME is a temporary directory, so the owner's real agent is untouched.

use std::{
    fs,
    net::{IpAddr, TcpStream},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const KN: &str = env!("CARGO_BIN_EXE_kn");

const FAKE_LAUNCHCTL: &str = r#"#!/bin/bash
# bootstrap DOMAIN PLIST | bootout DOMAIN/LABEL
state="$FAKE_LAUNCHD_STATE"
echo "$@" >> "$state/calls"
case "$1" in
  bootout)
    [ -f "$state/pid" ] || exit 3
    kill "$(cat "$state/pid")" 2>/dev/null; rm -f "$state/pid"; exit 0 ;;
  bootstrap)
    [ -f "$state/pid" ] && exit 5
    args=$(python3 - "$3" <<'PY'
import plistlib, shlex, sys
print(" ".join(shlex.quote(a) for a in plistlib.load(open(sys.argv[1], "rb"))["ProgramArguments"]))
PY
)
    eval "nohup $args >>\"$state/daemon.out\" 2>>\"$state/daemon.err\" </dev/null &"
    echo $! > "$state/pid"; exit 0 ;;
esac
exit 64
"#;

/// `kn doctor` exits 1 for any ✗ line. These tests are about the phone listener, so a host whose
/// installed Ollama is not serving must not fail them: only faults outside the adapter lines count.
fn faults_outside_adapters(code: i32, doctor: &str) -> i32 {
    if code == 0 {
        return 0;
    }
    let other = doctor
        .lines()
        .any(|line| line.starts_with('✗') && !line.contains("מתאם (adapter)"));
    i32::from(other)
}

struct Sandbox {
    _dir: tempfile::TempDir,
    home: PathBuf,
    root: PathBuf,
    state: PathBuf,
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if std::thread::panicking() {
            for name in ["daemon.out", "daemon.err", "calls"] {
                let text = fs::read_to_string(self.state.join(name)).unwrap_or_default();
                eprintln!("--- fake launchd {name}:\n{text}");
            }
        }
        if let Ok(pid) = fs::read_to_string(self.state.join("pid")) {
            let _ = Command::new("kill").arg(pid.trim()).status();
        }
    }
}

fn sandbox() -> Sandbox {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let state = dir.path().join("launchd");
    let root = dir.path().join("root");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&state).unwrap();
    let script = state.join("launchctl");
    fs::write(&script, FAKE_LAUNCHCTL).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    Sandbox {
        _dir: dir,
        home,
        root,
        state,
    }
}

/// `kn --root R <args>`; `service plist|install` also gets a private loopback `--port`
/// so a test never collides with the owner's real daemon on the default port.
fn kn(sandbox: &Sandbox, args: &[&str]) -> (i32, String, String) {
    let port = free_port("127.0.0.1").to_string();
    let extra: &[&str] = match args {
        ["service", "plist" | "install", ..] => &["--port", &port],
        _ => &[],
    };
    let output = Command::new(KN)
        .arg("--root")
        .arg(&sandbox.root)
        .args(&args[..2.min(args.len())])
        .args(extra)
        .args(&args[2.min(args.len())..])
        .env("HOME", &sandbox.home)
        .env("KNOBLER_LAUNCHCTL", sandbox.state.join("launchctl"))
        .env("FAKE_LAUNCHD_STATE", &sandbox.state)
        .output()
        .unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// `service install` on a freshly picked port pair, retried with new ports when the daemon
/// could not bind (exit 69). A free port cannot be held across the daemon's own bind, so a
/// parallel test may take it in between; a retry never reuses a refused port.
/// `lan_ip` adds `--lan IP:<fresh port>`. Returns the LAN address used (if any), exit code,
/// stdout and stderr of the last attempt.
fn install_retrying(
    sandbox: &Sandbox,
    lan_ip: Option<&str>,
) -> (Option<String>, i32, String, String) {
    let mut last = (None, -1, String::new(), String::new());
    for _ in 0..8 {
        let address = lan_ip.map(|ip| format!("{ip}:{}", free_port(ip)));
        let args: Vec<&str> = match &address {
            Some(address) => vec!["service", "install", "--lan", address],
            None => vec!["service", "install"],
        };
        let (code, out, err) = kn(sandbox, &args);
        last = (address, code, out, err);
        if code != 69 {
            break;
        }
        println!("install refused a port (exit 69), retrying:\n{}", last.3);
    }
    last
}

fn plist_path(sandbox: &Sandbox) -> PathBuf {
    sandbox
        .home
        .join("Library/LaunchAgents/com.knobler.knoblerd.plist")
}

/// A free TCP port on `ip`.
fn free_port(ip: &str) -> u16 {
    std::net::TcpListener::bind((ip, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The first private, non-loopback IPv4 address of this Mac, if it has one.
fn private_lan_ip() -> Option<String> {
    let text = String::from_utf8(Command::new("/sbin/ifconfig").output().ok()?.stdout).ok()?;
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("inet "))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|ip| !ip.starts_with("127."))
        .map(str::to_owned)
        .find(|ip| {
            ip.parse::<IpAddr>()
                .is_ok_and(|ip| knoblerd::lan_address_approved(std::net::SocketAddr::new(ip, 1)))
        })
}

fn listens(addr: &str) -> bool {
    TcpStream::connect_timeout(&addr.parse().unwrap(), Duration::from_millis(500)).is_ok()
}

fn program_arguments(plist: &Path) -> Vec<String> {
    let text = fs::read_to_string(plist).unwrap();
    let block = text
        .split("<key>ProgramArguments</key>")
        .nth(1)
        .unwrap()
        .split("</array>")
        .next()
        .unwrap();
    block
        .split("<string>")
        .skip(1)
        .map(|part| part.split("</string>").next().unwrap().to_owned())
        .collect()
}

#[test]
fn install_with_lan_writes_the_argument_reloads_and_doctor_names_the_listener() {
    let sandbox = sandbox();
    // Loopback is an approved address and sits on lo0: it works on a Mac with no network.
    let (address, code, out, err) = install_retrying(&sandbox, Some("127.0.0.1"));
    let address = address.unwrap();
    println!("install (exit {code}):\n{out}{err}");
    assert_eq!(code, 0, "{err}");
    let arguments = program_arguments(&plist_path(&sandbox));
    let at = arguments
        .iter()
        .position(|arg| arg == "--lan")
        .expect("--lan in plist");
    assert_eq!(arguments[at + 1], address);
    assert!(out.contains(&address), "install shows the listener: {out}");

    let (code, doctor, err) = kn(&sandbox, &["doctor"]);
    println!("doctor (exit {code}):\n{doctor}{err}");
    let line = doctor
        .lines()
        .find(|line| line.contains("האזנה לטלפון"))
        .expect("a listener line");
    assert!(line.starts_with('✓') && line.contains(&address), "{line}");
    assert!(
        line.contains("lo0") && line.contains("מאושרת"),
        "approved interface: {line}"
    );
    assert!(listens(&address));

    // Installing again reloads: the old job is booted out, the new one runs, one daemon only.
    // (a retry after a refused port adds one bootout/bootstrap pair per attempt.)
    let (again, code, _, err) = install_retrying(&sandbox, Some("127.0.0.1"));
    assert_eq!(code, 0, "{err}");
    let calls = fs::read_to_string(sandbox.state.join("calls")).unwrap();
    let (outs, boots) = (
        calls.matches("bootout").count(),
        calls.matches("bootstrap").count(),
    );
    assert!(outs >= 2 && outs == boots, "{calls}");
    assert!(listens(&again.unwrap()));
}

#[test]
fn install_replaces_a_hand_started_daemon() {
    let sandbox = sandbox();
    let daemon = Path::new(KN).with_file_name("knoblerd");
    let mut hand = Command::new(daemon)
        .arg("--root")
        .arg(&sandbox.root)
        .args(["--port", "0"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(hand.stdout.take().unwrap()),
        &mut ready,
    )
    .unwrap();
    assert!(ready.contains("socket"), "hand-started daemon is up");
    let (address, code, out, err) = install_retrying(&sandbox, Some("127.0.0.1"));
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        listens(&address.unwrap()),
        "the agent's daemon took over and listens"
    );
    assert!(hand.wait().is_ok(), "the hand-started daemon was stopped");
}

#[test]
fn without_lan_nothing_listens_beyond_loopback() {
    let sandbox = sandbox();
    let (_, code, _, err) = install_retrying(&sandbox, None);
    assert_eq!(code, 0, "{err}");
    assert!(
        !program_arguments(&plist_path(&sandbox))
            .iter()
            .any(|arg| arg == "--lan")
    );
    let pid = fs::read_to_string(sandbox.state.join("pid")).unwrap();
    let pid = pid.trim();

    let (code, doctor, _) = kn(&sandbox, &["doctor"]);
    assert_eq!(faults_outside_adapters(code, &doctor), 0, "{doctor}");
    let line = doctor
        .lines()
        .find(|line| line.contains("האזנה לטלפון"))
        .unwrap();
    assert!(line.contains("כבויה"), "{line}");

    // Every listening TCP socket of the daemon is on loopback (lsof, then a real LAN probe).
    let lsof = Command::new("/usr/sbin/lsof")
        .args(["-a", "-p", pid, "-iTCP", "-sTCP:LISTEN", "-nP", "-Fn"])
        .output()
        .unwrap();
    let names: Vec<String> = String::from_utf8_lossy(&lsof.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix('n').map(str::to_owned))
        .collect();
    assert!(
        !names.is_empty(),
        "the loopback gateway listens: lsof saw nothing"
    );
    assert!(
        names
            .iter()
            .all(|name| name.starts_with("127.0.0.1:") || name.starts_with("[::1]:")),
        "{names:?}"
    );
    if let Some(ip) = private_lan_ip() {
        for name in &names {
            let port = name.rsplit(':').next().unwrap();
            assert!(
                !listens(&format!("{ip}:{port}")),
                "{ip}:{port} must not answer"
            );
        }
    }
}

#[test]
fn install_refuses_addresses_that_may_not_listen_and_changes_nothing() {
    let sandbox = sandbox();
    for bad in [
        "8.8.8.8:4000",
        "0.0.0.0:4000",
        "100.64.0.1:4000",
        "127.0.0.1:0",
        "nonsense",
    ] {
        let (code, _, err) = kn(&sandbox, &["service", "install", "--lan", bad]);
        assert!(code == 77 || code == 64, "{bad}: {code}");
        assert!(!err.is_empty());
        assert!(!plist_path(&sandbox).exists(), "{bad}: nothing written");
        assert!(
            !sandbox.state.join("calls").exists(),
            "{bad}: launchctl untouched"
        );
    }
    // An approved address that no interface of this Mac carries is refused too.
    let (code, _, _) = kn(
        &sandbox,
        &["service", "install", "--lan", "10.254.253.252:4000"],
    );
    assert_eq!(code, 77);
    assert!(!plist_path(&sandbox).exists());
}

#[test]
fn plist_subcommand_prints_the_lan_arguments() {
    let sandbox = sandbox();
    let (code, out, _) = kn(
        &sandbox,
        &["service", "plist", "--lan", "192.168.1.20:47834"],
    );
    assert_eq!(code, 0);
    assert!(
        out.contains("<string>--lan</string>")
            && out.contains("<string>192.168.1.20:47834</string>")
    );
    let (_, plain, _) = kn(&sandbox, &["service", "plist"]);
    assert!(!plain.contains("--lan"));
}

#[test]
fn a_real_private_interface_address_is_reported_with_its_interface() {
    let Some(ip) = private_lan_ip() else {
        println!("no private LAN address on this Mac: skipped");
        return;
    };
    let sandbox = sandbox();
    let (address, code, _, err) = install_retrying(&sandbox, Some(&ip));
    let address = address.unwrap();
    assert_eq!(code, 0, "{err}");
    let (_, doctor, _) = kn(&sandbox, &["doctor"]);
    println!("{doctor}");
    let line = doctor
        .lines()
        .find(|line| line.contains("האזנה לטלפון"))
        .unwrap();
    assert!(line.contains(&address) && line.contains("en"), "{line}");
    assert!(listens(&address));
}

#[test]
fn an_approved_address_that_is_not_up_yet_keeps_the_service_running_but_doctor_fails() {
    let sandbox = sandbox();
    let mut daemon = Command::new(Path::new(KN).with_file_name("knoblerd"))
        .arg("--root")
        .arg(&sandbox.root)
        .args(["--port", "0", "--lan", "10.254.253.252:4000"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(daemon.stdout.take().unwrap()),
        &mut ready,
    )
    .unwrap();
    assert!(
        ready.contains("socket"),
        "daemon is up despite the missing address"
    );
    let (code, doctor, _) = kn(&sandbox, &["doctor"]);
    let _ = daemon.kill();
    let _ = daemon.wait();
    // T122: a configured listener whose address is on no interface is a fault: the phone
    // cannot connect, so doctor exits 1 and says what to do next.
    println!("{doctor}");
    assert_eq!(code, 1, "{doctor}");
    let line = doctor
        .lines()
        .find(|line| line.contains("האזנה לטלפון"))
        .unwrap();
    assert!(
        line.starts_with('✗')
            && line.contains("10.254.253.252:4000")
            && line.contains("הצעד הבא")
            && line.contains("en0:PORT"),
        "{line}"
    );
}

#[test]
fn uninstall_unloads_the_agent_removes_the_plist_and_keeps_the_data() {
    let sandbox = sandbox();
    let (_, code, out, err) = install_retrying(&sandbox, None);
    assert_eq!(code, 0, "{out}{err}");
    assert!(plist_path(&sandbox).exists());
    let (code, out, err) = kn(&sandbox, &["service", "uninstall"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!plist_path(&sandbox).exists(), "the plist is removed");
    assert!(
        !sandbox.state.join("pid").exists(),
        "the agent was booted out and its daemon is gone"
    );
    let (code, ..) = kn(&sandbox, &["service", "status"]);
    assert_ne!(code, 0, "nothing answers after uninstall");
    assert!(
        sandbox.root.join("journal.db").exists()
            || sandbox.root.read_dir().unwrap().next().is_some(),
        "the data root is kept"
    );
    // A second uninstall is harmless and says nothing was installed.
    let (code, out, _) = kn(&sandbox, &["service", "uninstall"]);
    assert_eq!(code, 0);
    assert!(out.contains("לא היה LaunchAgent מותקן"), "{out}");
}

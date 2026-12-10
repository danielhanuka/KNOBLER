//! T65 acceptance: a portable workload runs in the Linux guest with the egress allowlist.
//! When this Mac's OS, RAM or runtime does not qualify, the host backend stays the default.

use knobler_sandbox::vm::{self, Provider};
use knobler_sandbox::{Cmd, Destination, ExecOutcome, Profile, SandboxProvider};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("knobler-vm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Origin {
    port: u16,
}

fn origin() -> Origin {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { break };
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let body = b"knobler-ok";
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(body);
        }
    });
    Origin { port }
}

fn show(o: &ExecOutcome) -> String {
    match o {
        ExecOutcome::Denied { reason, .. } => format!("denied: {reason}"),
        ExecOutcome::Ran {
            status,
            stdout,
            stderr,
            ..
        } => format!(
            "status={status:?} stdout={} stderr={}",
            stdout.trim(),
            stderr.trim()
        ),
    }
}

#[test]
fn host_backend_stays_the_default() {
    let d = scratch("default");
    let p = vm::open_default(&d.join("state")).unwrap();
    assert!(
        matches!(p, Provider::Host(_)),
        "open_default must stay on the host backend"
    );
    let m = vm::measure();
    println!("{m}");
    if !m.portable_uses_vm {
        let p = vm::open_portable(&d.join("state-portable")).unwrap();
        assert!(
            matches!(p, Provider::Host(_)),
            "an unqualified Mac must keep the host backend for portable workloads too: {m}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn portable_workload_runs_in_the_vm_with_egress_allowlist() {
    // Boots a real Linux VM (about four minutes, one at a time): the acceptance run opts in with
    // KNOBLER_VM_LIVE=1. A plain `cargo test --workspace` (every task's fast CI) reports SKIP.
    if !std::env::var("KNOBLER_VM_LIVE").is_ok_and(|v| v == "1") {
        eprintln!("SKIP live VM workload: set KNOBLER_VM_LIVE=1 to boot the VM");
        return;
    }
    let m = vm::measure();
    println!("{m}");
    let d = scratch("workload");
    if !m.portable_uses_vm {
        let p = vm::open_portable(&d.join("state")).unwrap();
        assert!(
            matches!(p, Provider::Host(_)),
            "blocked qualification must leave the host backend in place"
        );
        eprintln!("BLOCKED portable VM workload\n{m}");
        let _ = std::fs::remove_dir_all(&d);
        return;
    }
    let origin = origin();
    let work = d.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut prov = match vm::open_portable(&d.join("state")) {
        Ok(Provider::Vm(p)) => p,
        Ok(Provider::Host(_)) => panic!("qualified Mac returned the host backend\n{m}"),
        Err(e) => panic!("open_portable: {e}\n{m}"),
    };
    let profile = Profile {
        write_roots: vec![work.clone()],
        network: vec![Destination::new("127.0.0.1", Some(origin.port))],
        workdir: work.clone(),
        expiry: Some(std::time::SystemTime::now() + Duration::from_secs(3600)),
        ..Profile::default()
    };
    let id = prov
        .create(&profile)
        .unwrap_or_else(|e| panic!("create: {e}"));
    let grants = knobler_sandbox::Grants::default();

    let uname = prov
        .exec(
            &id,
            &Cmd::sh("uname -s && echo portable > portable.txt"),
            &grants,
        )
        .unwrap();
    println!("uname {}", show(&uname));
    assert!(uname.success(), "{}", show(&uname));
    assert!(uname_stdout(&uname).contains("Linux"));
    assert_eq!(
        std::fs::read_to_string(work.join("portable.txt")).unwrap_or_default(),
        "portable\n"
    );

    let allow = prov
        .exec(
            &id,
            &Cmd::sh(&format!(
                "wget -Y on -q -O - -T 15 http://127.0.0.1:{}/allowed",
                origin.port
            )),
            &grants,
        )
        .unwrap();
    println!("allow {}", show(&allow));
    assert!(
        uname_stdout(&allow).contains("knobler-ok"),
        "allowlisted egress failed: {}",
        show(&allow)
    );

    let unlisted = prov
        .exec(
            &id,
            &Cmd::sh("wget -Y on -q -O - -T 15 http://example.com/; echo unlisted_exit=$?"),
            &grants,
        )
        .unwrap();
    println!("unlisted {}", show(&unlisted));
    let unlisted_out = uname_stdout(&unlisted);
    assert!(
        !unlisted_out.contains("Example Domain")
            && !unlisted_out.to_ascii_lowercase().contains("<html"),
        "unlisted host was fetched: {}",
        show(&unlisted)
    );

    let direct = prov
        .exec(
            &id,
            &Cmd::sh("wget -Y off -q -O - -T 8 http://example.com/; echo direct_exit=$?"),
            &grants,
        )
        .unwrap();
    println!("direct {}", show(&direct));
    let direct_out = uname_stdout(&direct);
    assert!(
        direct_out.contains("direct_exit=") && !direct_out.contains("direct_exit=0"),
        "direct egress should fail closed: {}",
        show(&direct)
    );
    assert!(!direct_out.contains("Example Domain"));

    let ssh_name = format!("knobler-t65-{}", std::process::id());
    let host_ssh = PathBuf::from(std::env::var("HOME").unwrap())
        .join(".ssh")
        .join(&ssh_name);
    let _ = std::fs::remove_file(&host_ssh);
    let ssh = prov
        .exec(
            &id,
            &Cmd::sh(&format!(
                "mkdir -p {} && echo p > {}",
                host_ssh.parent().unwrap().display(),
                host_ssh.display()
            )),
            &grants,
        )
        .unwrap();
    let ssh_created = host_ssh.exists();
    let _ = std::fs::remove_file(&host_ssh);
    println!("ssh {}", show(&ssh));
    assert!(
        !ssh_created,
        "guest wrote the host ssh path {}",
        host_ssh.display()
    );

    let log = std::fs::read_to_string(prov.audit_path()).unwrap();
    assert!(
        log.contains("example.com") && log.contains("\"decision\":\"deny\""),
        "unlisted egress was not audited\n{log}"
    );
    let records = knobler_sandbox::audit::verify(&prov.audit_path()).unwrap();
    assert!(records >= 1, "audit chain {records}");

    let snap = prov.snapshot(&id).unwrap();
    prov.destroy(&id).unwrap();
    let id2 = prov.restore(&snap).unwrap();
    let again = prov.exec(&id2, &Cmd::sh("uname -s"), &grants).unwrap();
    println!("restored {}", show(&again));
    assert!(uname_stdout(&again).contains("Linux"), "{}", show(&again));
    prov.destroy(&id2).unwrap();
    let _ = std::fs::remove_dir_all(&d);
    println!("RESULT vm-workload pass portable_vm=1 default_stays_host=1");
}

fn uname_stdout(o: &ExecOutcome) -> String {
    match o {
        ExecOutcome::Ran { stdout, .. } => stdout.clone(),
        _ => String::new(),
    }
}

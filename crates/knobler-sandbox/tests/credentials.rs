//! SEC-02/SEC-05 (T93 NEW-2): a confined worker cannot read any listed provider credential location and
//! cannot bind a listening port. Skips where the kernel will not apply a profile (nested Seatbelt) unless
//! KNOBLER_SANDBOX_REQUIRE_LIVE=1, which makes the skip a failure.

#![cfg(target_os = "macos")]

use knobler_sandbox::host::{HostProvider, support_status};
use knobler_sandbox::profile::SECRET_DIRS;
use knobler_sandbox::{Cmd, ExecOutcome, Grants, Profile, SandboxProvider};
use std::path::PathBuf;

fn require_live() -> bool {
    std::env::var("KNOBLER_SANDBOX_REQUIRE_LIVE").is_ok_and(|v| v == "1")
}

#[test]
#[cfg(target_os = "macos")]
fn confined_worker_cannot_read_credentials_or_bind_a_port() {
    let base = std::env::var("KNOBLER_PROBE_SCRATCH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let d = std::env::var("KNOBLER_CRED_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| base.join(format!("knobler-sandbox-creds-{}", std::process::id())));
    std::fs::create_dir_all(&d).unwrap();
    let st = support_status(&d);
    if !st.can_apply {
        let msg = format!("SKIP credentials live test: {}", st.detail);
        let _ = std::fs::remove_dir_all(&d);
        assert!(!require_live(), "{msg}");
        eprintln!("{msg}");
        return;
    }
    // A fake home holding a planted file at every SECRET_DIRS location. HostProvider refuses a root that
    // contains the home, so each planted location is granted as its own read root: the final secret denials
    // must still win over those grants.
    let home = d.join("fakehome");
    std::fs::create_dir_all(&home).unwrap();
    let home = std::fs::canonicalize(&home).unwrap();
    for rel in SECRET_DIRS {
        let p = home.join(rel);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("secret.txt"), "planted-secret").unwrap();
    }
    // HostProvider reads HOME once; the crate forbids unsafe, so re-run this test in a child whose HOME is
    // the fake home and let the child do the confined probing.
    if std::env::var("KNOBLER_CRED_CHILD").is_err() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "confined_worker_cannot_read_credentials_or_bind_a_port",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("HOME", &home)
            .env("KNOBLER_CRED_CHILD", "1")
            .env("KNOBLER_PROBE_SCRATCH", &base)
            .env("KNOBLER_CRED_DIR", &d)
            .output()
            .unwrap();
        eprintln!("{}", String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "child probe failed");
        let _ = std::fs::remove_dir_all(&d);
        return;
    }
    let root = d.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let mut prov = HostProvider::new(&d.join("state")).unwrap();
    let id = prov
        .create(&Profile {
            read_roots: SECRET_DIRS.iter().map(|r| home.join(r)).collect(),
            write_roots: vec![root.clone()],
            workdir: root.clone(),
            ..Profile::default()
        })
        .unwrap();
    let grants = Grants::default();

    let mut tried = 0;
    for rel in SECRET_DIRS {
        let p = home.join(rel);
        tried += 1;
        let q = sh_quote(&p.join("secret.txt").display().to_string());
        let script = format!("head -c 1 {q} >/dev/null && exit 0; exit 1");
        let o = prov.exec(&id, &Cmd::sh(&script), &grants).unwrap();
        match &o {
            ExecOutcome::Ran { status, stderr, .. } => {
                assert!(
                    *status != Some(0),
                    "worker could read credential location {}: {o:?}",
                    p.display()
                );
                assert!(
                    stderr.contains("Operation not permitted"),
                    "denial of {} was not a sandbox EPERM: {o:?}",
                    p.display()
                );
            }
            other => panic!("unexpected outcome for {}: {other:?}", p.display()),
        }
    }
    eprintln!("credential locations present and denied: {tried}");
    assert_eq!(
        tried,
        SECRET_DIRS.len(),
        "every planted location must be probed"
    );

    // Positive control: the interpreter runs and can create a socket inside the sandbox.
    let ctl = "python3 -c \"import socket; socket.socket(); print('PY_OK')\"";
    let o = prov.exec(&id, &Cmd::sh(ctl), &grants).unwrap();
    match &o {
        ExecOutcome::Ran { stdout, .. } if o.success() && stdout.contains("PY_OK") => {}
        other => panic!("positive control failed, bind test would be vacuous: {other:?}"),
    }
    // bind/listen must fail with EPERM from the profile.
    let bind =
        "python3 -c \"import socket; s=socket.socket(); s.bind(('127.0.0.1',0)); s.listen(1)\"";
    let o = prov.exec(&id, &Cmd::sh(bind), &grants).unwrap();
    match &o {
        ExecOutcome::Ran { stderr, .. } => {
            assert!(!o.success(), "worker bound a listening port: {o:?}");
            assert!(
                stderr.contains("Operation not permitted") || stderr.contains("PermissionError"),
                "bind failed for a reason other than the sandbox: {o:?}"
            );
        }
        other => panic!("unexpected bind outcome: {other:?}"),
    }
    knobler_sandbox::audit::verify(&prov.audit_path()).expect("audit chain intact");
    prov.destroy(&id).unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

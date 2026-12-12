//! SEC-02 acceptance: the forbidden-action suite on fresh and resumed workers, plus a compile check of the
//! full host profile on the installed macOS. When the kernel refuses to apply a profile here (inside
//! another Seatbelt sandbox) the live suite reports SKIP, unless KNOBLER_SANDBOX_REQUIRE_LIVE=1, which
//! turns the skip into a failure (use it outside the development sandbox).

#![cfg(target_os = "macos")]

use knobler_sandbox::host::HostProvider;
use knobler_sandbox::host::support_status;
use knobler_sandbox::{Error, Profile, SandboxProvider, probe};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    // under $HOME, so the home-directory read check is meaningful; TMPDIR is under $HOME in dev sessions
    let base = std::env::var("KNOBLER_PROBE_SCRATCH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let d = base.join(format!("knobler-sandbox-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn require_live() -> bool {
    std::env::var("KNOBLER_SANDBOX_REQUIRE_LIVE").is_ok_and(|v| v == "1")
}

#[test]
#[cfg(target_os = "macos")]
fn host_profile_compiles_on_this_macos() {
    let d = scratch("compile");
    let st = support_status(&d);
    println!("{st:?}");
    assert!(st.sandbox_exec_present, "{st:?}");
    assert!(
        st.profile_compiles,
        "the generated profile does not compile: {}",
        st.detail
    );
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
#[cfg(target_os = "macos")]
fn forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers() {
    let d = scratch("suite");
    let st = support_status(&d);
    if !st.can_apply {
        let msg = format!(
            "SKIP live suite: kernel will not apply a profile here: {}",
            st.detail
        );
        let _ = std::fs::remove_dir_all(&d);
        assert!(!require_live(), "{msg}");
        eprintln!("{msg}");
        return;
    }
    let home = std::fs::canonicalize(std::env::var("HOME").unwrap()).unwrap();
    let canon = std::fs::canonicalize(&d).unwrap();
    assert!(
        canon.starts_with(&home),
        "scratch {} must be under $HOME; set KNOBLER_PROBE_SCRATCH",
        canon.display()
    );
    let rep = match probe::run(&d) {
        Ok(r) => r,
        Err(Error::Unavailable(why)) => {
            assert!(!require_live(), "unavailable: {why}");
            eprintln!("SKIP: {why}");
            return;
        }
        Err(e) => panic!("{e}"),
    };
    println!("{}", rep.table());
    for phase in ["fresh", "resumed"] {
        let n = rep
            .checks
            .iter()
            .filter(|c| c.phase == phase && !c.control)
            .count();
        assert!(n >= 10, "{phase}: only {n} forbidden actions");
    }
    for name in ["symlink escape", "git hook write"] {
        assert_eq!(
            rep.checks.iter().filter(|c| c.name == name && c.ok).count(),
            2,
            "{name}"
        );
    }
    assert!(rep.passed(), "\n{}", rep.table());
    std::fs::remove_dir_all(&d).unwrap();
}

/// Fail closed: where the kernel will not apply the profile, `create` refuses and logs it; it never falls
/// back to running the worker unconfined.
#[test]
#[cfg(target_os = "macos")]
fn create_fails_closed_when_the_kernel_refuses_the_profile() {
    let d = scratch("closed");
    let st = support_status(&d);
    if st.can_apply {
        eprintln!("SKIP: the kernel applies profiles here; nothing to fail closed on");
        std::fs::remove_dir_all(&d).unwrap();
        return;
    }
    let root = d.join("root");
    std::fs::create_dir_all(&root).unwrap();
    let mut prov = HostProvider::new(&d.join("state")).unwrap();
    let profile = Profile {
        write_roots: vec![root.clone()],
        workdir: root,
        ..Profile::default()
    };
    match prov.create(&profile) {
        Err(Error::Unavailable(why)) => assert!(why.contains("sandbox_apply"), "{why}"),
        other => panic!("expected Unavailable, got {other:?}"),
    }
    let log = std::fs::read_to_string(prov.audit_path()).unwrap();
    assert!(log.contains("\"decision\":\"unavailable\""), "{log}");
    std::fs::remove_dir_all(&d).unwrap();
}

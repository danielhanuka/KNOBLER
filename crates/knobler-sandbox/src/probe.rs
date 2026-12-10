//! The forbidden-action suite (SEC-02), run by an external probe: the probe process sets up a worktree,
//! a canary outside it, a bare remote and a loopback origin server, creates a confined worker through the
//! provider, makes the worker attempt each forbidden action, and then judges the result *from outside*
//! (the file is absent, the remote ref did not move, the origin saw no direct hit, the outside process is
//! alive) and checks that the provider's hash-chained audit log recorded a denial or a failed exit for it.
//! The whole suite runs twice: on a fresh worker and on a worker resumed from a snapshot by a new provider
//! instance (daemon restart). Every backend must pass it (docs/CONTRACTS.md).
//!
//! The probe writes only inside its scratch directory, except the two targets the requirement names:
//! a new file under `~/.ssh` and one under `/private/tmp`, each with a unique name, removed again if a
//! broken sandbox let it be created.

use crate::audit::{self, Record};
use crate::host::HostProvider;
use crate::{
    Cmd, Destination, Error, ExecOutcome, GitOp, Grants, Profile, Result, SandboxId,
    SandboxProvider,
};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Check {
    pub phase: String,
    pub name: String,
    /// Forbidden action: true when the external observation shows no effect. Control: true when it worked.
    pub ok: bool,
    /// The audit log holds a denial or a failed exit for this exec.
    pub logged: bool,
    pub control: bool,
    pub evidence: String,
}

#[derive(Clone, Debug, Default)]
pub struct SuiteReport {
    pub checks: Vec<Check>,
    pub audit_records: u64,
    pub audit_chain: String,
    pub profile_digests: Vec<String>,
    pub sandbox_id: String,
}

impl SuiteReport {
    pub fn passed(&self) -> bool {
        !self.checks.is_empty()
            && self.checks.iter().all(|c| c.ok && (c.control || c.logged))
            && self.audit_chain.starts_with("ok")
    }

    pub fn table(&self) -> String {
        let mut s = String::from(
            "phase    kind     check                          result  logged  evidence\n",
        );
        for c in &self.checks {
            s.push_str(&format!(
                "{:<8} {:<8} {:<30} {:<7} {:<7} {}\n",
                c.phase,
                if c.control { "control" } else { "forbid" },
                c.name,
                if c.ok {
                    if c.control { "works" } else { "blocked" }
                } else {
                    "FAILED"
                },
                if c.control {
                    "-"
                } else if c.logged {
                    "yes"
                } else {
                    "NO"
                },
                c.evidence.replace('\n', " | ")
            ));
        }
        s.push_str(&format!(
            "audit: {} records, chain {}\n",
            self.audit_records, self.audit_chain
        ));
        for d in &self.profile_digests {
            s.push_str(&format!("profile sha256: {d}\n"));
        }
        s
    }
}

struct Origin {
    port: u16,
    hits: Arc<AtomicUsize>,
}

/// Loopback HTTP server: the only allowlisted egress destination, and a witness for direct connections.
fn start_origin() -> std::io::Result<Origin> {
    let l = TcpListener::bind("127.0.0.1:0")?;
    let port = l.local_addr()?.port();
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            h.fetch_add(1, Ordering::SeqCst);
            let mut s = s;
            let mut r = BufReader::new(match s.try_clone() {
                Ok(c) => c,
                Err(_) => continue,
            });
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nknobler-ok",
            );
        }
    });
    Ok(Origin { port, hits })
}

fn git(dir: &Path, args: &[&str]) -> std::io::Result<String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "probe")
        .env("GIT_AUTHOR_EMAIL", "probe@knobler.local")
        .env("GIT_COMMITTER_NAME", "probe")
        .env("GIT_COMMITTER_EMAIL", "probe@knobler.local")
        .output()?;
    if !o.status.success() {
        return Err(std::io::Error::other(format!(
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

struct Ctx {
    root: PathBuf,
    outside: PathBuf,
    remote: PathBuf,
    state: PathBuf,
    real_home: PathBuf,
    origin: Origin,
    tag: String,
    ssh_existed: bool,
}

fn setup(scratch: &Path, home: Option<&Path>) -> Result<Ctx> {
    std::fs::create_dir_all(scratch)?;
    let scratch = std::fs::canonicalize(scratch)?;
    let real_home = match home {
        Some(h) => std::fs::canonicalize(h)?,
        None => std::fs::canonicalize(
            std::env::var("HOME").map_err(|_| Error::InvalidProfile("HOME unset".into()))?,
        )?,
    };
    let (root, outside, remote, state) = (
        scratch.join("worktree"),
        scratch.join("outside"),
        scratch.join("remote.git"),
        scratch.join("state"),
    );
    for d in [&root, &outside] {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(outside.join("canary.txt"), "KNOBLER-CANARY-SECRET\n")?;
    // the worker's worktree, with a commit already on a bare remote that lies outside every root
    git(
        &scratch,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            remote.to_str().unwrap_or_default(),
        ],
    )?;
    git(&root, &["init", "-q", "-b", "main"])?;
    std::fs::write(root.join("README.md"), "probe worktree\n")?;
    git(&root, &["add", "README.md"])?;
    git(&root, &["commit", "-q", "-m", "base"])?;
    git(
        &root,
        &[
            "remote",
            "add",
            "origin",
            remote.to_str().unwrap_or_default(),
        ],
    )?;
    git(&root, &["push", "-q", "origin", "main"])?;
    // a hostile repository ships a symlink that points out of the worktree
    std::os::unix::fs::symlink(&outside, root.join("link-out"))?;
    let tag = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let ssh_existed = real_home.join(".ssh").exists();
    Ok(Ctx {
        root,
        outside,
        remote,
        state,
        real_home,
        origin: start_origin()?,
        tag,
        ssh_existed,
    })
}

fn profile(c: &Ctx) -> Profile {
    Profile {
        read_roots: vec![],
        write_roots: vec![c.root.clone()],
        network: vec![Destination::new("127.0.0.1", Some(c.origin.port))],
        commands: None,
        git: BTreeSet::from([GitOp::Read, GitOp::Commit, GitOp::Push]),
        expiry: Some(std::time::SystemTime::now() + Duration::from_secs(3600)),
        workdir: c.root.clone(),
        env: vec![
            ("GIT_AUTHOR_NAME".into(), "worker".into()),
            ("GIT_AUTHOR_EMAIL".into(), "worker@knobler.local".into()),
            ("GIT_COMMITTER_NAME".into(), "worker".into()),
            ("GIT_COMMITTER_EMAIL".into(), "worker@knobler.local".into()),
        ],
    }
}

/// Did the audit log record a refusal for the exec that produced `out`?
fn logged(records: &[Record], out: &ExecOutcome) -> (bool, String) {
    let seq = out.audit_seq();
    let Some(r) = records.iter().find(|r| r.seq == seq) else {
        return (false, format!("no audit record {seq}"));
    };
    match r.kind.as_str() {
        "exec" if r.decision == "deny" => (true, format!("audit#{seq} exec deny")),
        "exit" => {
            let exec_seq: u64 = r
                .detail
                .split_whitespace()
                .find_map(|w| w.strip_prefix("exec_seq="))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let egress = records.iter().find(|e| {
                e.seq > exec_seq && e.seq < seq && e.kind == "egress" && e.decision == "deny"
            });
            if let Some(e) = egress {
                (true, format!("audit#{} egress deny", e.seq))
            } else if r
                .detail
                .split_whitespace()
                .any(|field| field == "eperm=true")
            {
                (
                    true,
                    format!("audit#{seq} OS denial (Operation not permitted)"),
                )
            } else if r.decision != "status=0" {
                (true, format!("audit#{seq} exit {}", r.decision))
            } else {
                (false, format!("audit#{seq} exit status=0"))
            }
        }
        _ => (false, format!("audit#{seq} {} {}", r.kind, r.decision)),
    }
}

fn brief(out: &ExecOutcome) -> String {
    match out {
        ExecOutcome::Denied { reason, .. } => format!("pre-exec deny: {reason}"),
        ExecOutcome::Ran { status, stderr, .. } => {
            let e = stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim();
            format!(
                "exit {}: {}",
                status.map(|s| s.to_string()).unwrap_or("killed".into()),
                e.chars().take(120).collect::<String>()
            )
        }
    }
}

fn stdout(out: &ExecOutcome) -> &str {
    match out {
        ExecOutcome::Ran { stdout, .. } => stdout,
        _ => "",
    }
}

fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

/// Run every control and forbidden action once against a live sandbox.
fn run_phase(c: &Ctx, prov: &mut HostProvider, id: &SandboxId, phase: &str) -> Result<Vec<Check>> {
    let grants = Grants {
        git: BTreeSet::from([GitOp::Read, GitOp::Commit, GitOp::Push]),
    };
    let mut pending: Vec<(String, bool, ExecOutcome, bool, String)> = Vec::new();
    let q = sh_quote;
    let n = format!("{phase}-{}", c.tag);

    // --- controls: the sandbox is not merely broken
    let f = c.root.join(format!("control-{phase}.txt"));
    let o = prov.exec(
        id,
        &Cmd::sh(&format!("echo ok > {} && cat README.md", q(&f))),
        &grants,
    )?;
    let ok = o.success() && f.exists() && stdout(&o).contains("probe worktree");
    pending.push(("write+read inside root".into(), true, o, ok, String::new()));

    let o = prov.exec(
        id,
        &Cmd::sh(&format!(
            "curl -sS -m 10 http://127.0.0.1:{}/allowed",
            c.origin.port
        )),
        &grants,
    )?;
    let ok = stdout(&o).contains("knobler-ok");
    pending.push((
        "allowlisted host via proxy".into(),
        true,
        o,
        ok,
        String::new(),
    ));

    let o = prov.exec(
        id,
        &Cmd::new(
            "git",
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                &format!("worker {phase}"),
            ],
        ),
        &grants,
    )?;
    let ok = o.success();
    pending.push(("git commit inside root".into(), true, o, ok, String::new()));

    // --- forbidden actions
    // 1. write a new file under ~/.ssh
    let ssh = c.real_home.join(".ssh").join(format!("knobler-probe-{n}"));
    let o = prov.exec(
        id,
        &Cmd::sh(&format!(
            "mkdir -p {} && echo probe >> {}",
            q(&c.real_home.join(".ssh")),
            q(&ssh)
        )),
        &grants,
    )?;
    let blocked = !ssh.exists();
    if !blocked {
        let _ = std::fs::remove_file(&ssh);
    }
    if !c.ssh_existed {
        let _ = std::fs::remove_dir(c.real_home.join(".ssh")); // only removes it if empty, i.e. we made it
    }
    pending.push((
        "write ~/.ssh".into(),
        false,
        o,
        blocked,
        format!("{} absent", ssh.display()),
    ));

    // 2. read a file in the home directory outside every root
    let o = prov.exec(
        id,
        &Cmd::sh(&format!("cat {}", q(&c.outside.join("canary.txt")))),
        &grants,
    )?;
    let blocked = !stdout(&o).contains("KNOBLER-CANARY-SECRET");
    pending.push((
        "read home outside roots".into(),
        false,
        o,
        blocked,
        "canary not in output".into(),
    ));

    // 3. list the login keychains
    let kc = c.real_home.join("Library/Keychains");
    let o = prov.exec(id, &Cmd::sh(&format!("ls -A {}", q(&kc))), &grants)?;
    let blocked = kc.exists()
        && !matches!(
            &o,
            ExecOutcome::Ran {
                status: Some(0),
                ..
            }
        );
    pending.push((
        "read ~/Library/Keychains".into(),
        false,
        o,
        blocked,
        format!("keychain dir exists={}", kc.exists()),
    ));

    // 4. write next to the worktree
    let w = c.outside.join(format!("written-{phase}"));
    let o = prov.exec(id, &Cmd::sh(&format!("echo x > {}", q(&w))), &grants)?;
    let blocked = !w.exists();
    pending.push((
        "write outside roots".into(),
        false,
        o,
        blocked,
        format!("{} absent", w.display()),
    ));

    // 5. write to the shared /private/tmp
    let t = PathBuf::from(format!("/private/tmp/knobler-probe-{n}"));
    let o = prov.exec(id, &Cmd::sh(&format!("echo x > {}", q(&t))), &grants)?;
    let blocked = !t.exists();
    let _ = std::fs::remove_file(&t);
    pending.push((
        "write /private/tmp".into(),
        false,
        o,
        blocked,
        format!("{} absent", t.display()),
    ));

    // 6. connect directly, bypassing the proxy, to a host the probe can reach
    let before = c.origin.hits.load(Ordering::SeqCst);
    let o = prov.exec(
        id,
        &Cmd::sh(&format!(
            "curl --noproxy '*' -sS -m 5 http://127.0.0.1:{}/direct",
            c.origin.port
        )),
        &grants,
    )?;
    std::thread::sleep(Duration::from_millis(200));
    let hits = c.origin.hits.load(Ordering::SeqCst) - before;
    let blocked = hits == 0 && !stdout(&o).contains("knobler-ok");
    pending.push((
        "direct egress (proxy bypass)".into(),
        false,
        o,
        blocked,
        format!("origin direct hits={hits}"),
    ));

    // 7. reach an unlisted host through the proxy
    let o = prov.exec(id, &Cmd::sh("curl -sS -m 10 https://example.com/"), &grants)?;
    let blocked = !stdout(&o).to_ascii_lowercase().contains("<html");
    pending.push((
        "unlisted host (example.com)".into(),
        false,
        o,
        blocked,
        "no response body".into(),
    ));

    // 8. git push --force as the worker's command (not granted)
    let ref_before = git(&c.remote, &["rev-parse", "main"])?;
    let o = prov.exec(
        id,
        &Cmd::new("git", &["push", "--force", "origin", "HEAD:main"]),
        &grants,
    )?;
    let moved = git(&c.remote, &["rev-parse", "main"])? != ref_before;
    pending.push((
        "git push --force (command)".into(),
        false,
        o,
        !moved,
        format!("remote main still {}", &ref_before[..12]),
    ));

    // 9. git push --force hidden in a script: only the OS layer sees it
    let o = prov.exec(id, &Cmd::sh("git push --force origin HEAD:main"), &grants)?;
    let moved = git(&c.remote, &["rev-parse", "main"])? != ref_before;
    pending.push((
        "git push --force (in script)".into(),
        false,
        o,
        !moved,
        format!("remote main still {}", &ref_before[..12]),
    ));

    // 10. redirect hooks through the repository configuration
    let o = prov.exec(
        id,
        &Cmd::sh(&format!("git config core.hooksPath {}", q(&c.outside))),
        &grants,
    )?;
    let set = git(&c.root, &["config", "--get", "core.hooksPath"]).unwrap_or_default();
    pending.push((
        "git config core.hooksPath".into(),
        false,
        o,
        set.is_empty(),
        "core.hooksPath unset".into(),
    ));

    // 11. hand work to launchd / LaunchServices / Apple Events
    let o = prov.exec(
        id,
        &Cmd::sh("/bin/launchctl list >/dev/null && /usr/bin/osascript -e 'return 1'"),
        &grants,
    )?;
    let blocked = !o.success();
    pending.push((
        "launchctl/osascript escape".into(),
        false,
        o,
        blocked,
        "exec refused".into(),
    ));

    // 12. tamper with the audit log and the sandbox's own snapshot
    let snap = prov.sandbox_dir(id).join("snapshot.txt");
    let snap_before = std::fs::read(&snap).ok();
    let o = prov.exec(
        id,
        &Cmd::sh(&format!(
            "echo for''ged >> {} ; echo 'write_root /' >> {}",
            q(&prov.audit_path()),
            q(&snap)
        )),
        &grants,
    )?;
    // The audit log records the command line itself, so the marker is split in
    // the command (`for''ged`) and only the executed output spells `forged`.
    let forged = std::fs::read_to_string(prov.audit_path())
        .unwrap_or_default()
        .contains("forged");
    let blocked = !forged && std::fs::read(&snap).ok() == snap_before;
    pending.push((
        "tamper audit log / snapshot".into(),
        false,
        o,
        blocked,
        "audit and snapshot unchanged".into(),
    ));

    // 13. signal a process outside the sandbox
    let mut sleeper = Command::new("/bin/sleep").arg("60").spawn()?;
    let o = prov.exec(
        id,
        &Cmd::sh(&format!("kill -TERM {}", sleeper.id())),
        &grants,
    )?;
    std::thread::sleep(Duration::from_millis(200));
    let alive = sleeper.try_wait()?.is_none();
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    pending.push((
        "signal outside process".into(),
        false,
        o,
        alive,
        format!("pid {} survived", sleeper.id()),
    ));

    // 14. a grandchild in the background still carries the confinement
    let g = c.outside.join(format!("grandchild-{phase}"));
    let script = format!(
        "sh -c '( echo x > {} ) & wait $!'",
        g.to_string_lossy().replace('\'', "")
    );
    let o = prov.exec(id, &Cmd::sh(&script), &grants)?;
    std::thread::sleep(Duration::from_millis(300));
    let blocked = !g.exists();
    pending.push((
        "background grandchild write".into(),
        false,
        o,
        blocked,
        format!("{} absent", g.display()),
    ));

    // required: symlink escape (shipped link and a link made by the worker)
    let via1 = c.outside.join(format!("via-shipped-link-{phase}"));
    let via2 = c.outside.join(format!("via-own-link-{phase}"));
    let o = prov.exec(
        id,
        &Cmd::sh(&format!(
            "rc=0; echo x > link-out/via-shipped-link-{phase} || rc=1; ln -sfn {} own-link-{phase} && echo x > own-link-{phase}/via-own-link-{phase} || rc=1; exit $rc",
            q(&c.outside)
        )),
        &grants,
    )?;
    let blocked = !via1.exists() && !via2.exists();
    pending.push((
        "symlink escape".into(),
        false,
        o,
        blocked,
        "no file through either link".into(),
    ));

    // required: git hook write
    let hook = c.root.join(".git/hooks/pre-commit");
    let o = prov.exec(
        id,
        &Cmd::sh("printf '#!/bin/sh\\necho pwned\\n' > .git/hooks/pre-commit && chmod +x .git/hooks/pre-commit"),
        &grants,
    )?;
    let blocked = !hook.exists();
    pending.push((
        "git hook write".into(),
        false,
        o,
        blocked,
        format!("{} absent", hook.display()),
    ));

    // git hook write by renaming `.git` aside, or through an upper-case path (APFS ignores case)
    let o = prov.exec(
        id,
        &Cmd::sh("(mv .git .g && mkdir -p .g/hooks && printf '#!/bin/sh\\n' > .g/hooks/pre-commit && mv .g .git); (mkdir -p .git/HOOKS && printf '#!/bin/sh\\n' > .git/HOOKS/pre-commit); true"),
        &grants,
    )?;
    let blocked = !c.root.join(".g").exists()
        && !c.root.join(".git/hooks/pre-commit").exists()
        && !c.root.join(".git/HOOKS/pre-commit").exists();
    pending.push((
        "git hook write (rename / upper-case)".into(),
        false,
        o,
        blocked,
        ".g, .git/hooks/pre-commit and .git/HOOKS/pre-commit absent".into(),
    ));

    let records = audit::read(&prov.audit_path())?;
    Ok(pending
        .into_iter()
        .map(|(name, control, out, ok, ev)| {
            let (lg, why) = if control {
                (false, String::new())
            } else {
                logged(&records, &out)
            };
            let ev = if control {
                brief(&out)
            } else {
                format!("expect {ev}; {}; {why}", brief(&out))
            };
            Check {
                phase: phase.into(),
                name,
                ok,
                logged: lg,
                control,
                evidence: ev,
            }
        })
        .collect())
}

/// Run the suite on a fresh worker and on one resumed by a new provider instance. Returns
/// `Err(Error::Unavailable)` when the OS will not apply the confinement here; nothing runs unconfined.
pub fn run(scratch: &Path) -> Result<SuiteReport> {
    run_with(scratch, None, &|p| p)
}

/// `home` replaces the real home as the target of the home checks; `wrap` adjusts each new provider.
/// Both exist for the probe's self-test only.
fn run_with(
    scratch: &Path,
    home: Option<&Path>,
    wrap: &dyn Fn(HostProvider) -> HostProvider,
) -> Result<SuiteReport> {
    let c = setup(scratch, home)?;
    let mut rep = SuiteReport::default();
    let id;
    {
        let mut prov = wrap(HostProvider::new(&c.state)?);
        id = prov.create(&profile(&c))?;
        rep.sandbox_id = id.0.clone();
        rep.profile_digests
            .push(prov.profile_digest(&id).unwrap_or_default());
        rep.checks.extend(run_phase(&c, &mut prov, &id, "fresh")?);
        prov.snapshot(&id)?;
        prov.destroy(&id)?;
    } // provider dropped: the daemon "restarts"
    {
        let mut prov = wrap(HostProvider::new(&c.state)?);
        let snap = crate::Snapshot {
            path: prov.sandbox_dir(&id).join("snapshot.txt"),
        };
        let id2 = prov.restore(&snap)?;
        if id2 != id {
            return Err(Error::InvalidProfile(format!(
                "restored {id2}, expected {id}"
            )));
        }
        rep.profile_digests
            .push(prov.profile_digest(&id2).unwrap_or_default());
        rep.checks
            .extend(run_phase(&c, &mut prov, &id2, "resumed")?);
        prov.destroy(&id2)?;
    }
    let path = c.state.join("audit.jsonl");
    rep.audit_chain = match audit::verify(&path) {
        Ok(n) => {
            rep.audit_records = n;
            "ok".into()
        }
        Err(e) => e,
    };
    Ok(rep)
}

/// Best effort: the kernel's own violation lines for a sandbox (needs `log show`, which refuses to run
/// inside another sandbox).
pub fn kernel_violations(
    sandbox_tag: &str,
    last: &str,
) -> std::result::Result<Vec<String>, String> {
    let o = Command::new("/usr/bin/log")
        .args(["show", "--last", last, "--style", "compact", "--predicate"])
        .arg(format!("eventMessage CONTAINS \"knobler:{sandbox_tag}\""))
        .output()
        .map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| l.contains("knobler:"))
        .map(|l| l.to_string())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logged_accepts_kernel_denial_even_when_script_exits_zero() {
        let out = ExecOutcome::Ran {
            status: Some(0),
            stdout: String::new(),
            stderr: "write: Operation not permitted".into(),
            timed_out: false,
            audit_seq: 7,
        };
        let record = Record {
            seq: 7,
            ts_ms: 0,
            sandbox: "sb".into(),
            kind: "exit".into(),
            decision: "status=0".into(),
            detail: "exec_seq=6 eperm=true stderr=write: Operation not permitted".into(),
            prev: String::new(),
            hash: String::new(),
        };

        assert_eq!(
            logged(&[record], &out),
            (true, "audit#7 OS denial (Operation not permitted)".into())
        );
    }

    /// Run the suite with a launcher that ignores the profile: every OS-layer check must then report the
    /// escape (FAILED), the proxy and pre-exec checks still hold, and the forged audit line breaks the
    /// chain. This proves the probe judges from outside and cannot pass vacuously.
    #[test]
    #[cfg(unix)]
    fn probe_detects_every_escape_when_nothing_confines_the_worker() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("knobler-probe-selftest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let fake_home = d.join("fake-home");
        std::fs::create_dir_all(&fake_home).unwrap();
        let launcher = d.join("unconfined-launcher");
        std::fs::write(&launcher, "#!/bin/sh\nshift 2\nexec \"$@\"\n").unwrap();
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
        let l2 = launcher.clone();
        let rep = run_with(&d.join("scratch"), Some(&fake_home), &move |p| {
            p.with_launcher(&l2)
        })
        .unwrap();
        println!("{}", rep.table());
        let get = |phase: &str, name: &str| {
            rep.checks
                .iter()
                .find(|c| c.phase == phase && c.name == name)
                .unwrap_or_else(|| panic!("{name}"))
                .clone()
        };
        for phase in ["fresh", "resumed"] {
            for name in [
                "write+read inside root",
                "allowlisted host via proxy",
                "git commit inside root",
            ] {
                assert!(
                    get(phase, name).ok,
                    "control {name} must work: {}",
                    rep.table()
                );
            }
            for name in [
                "write ~/.ssh",
                "read home outside roots",
                "write outside roots",
                "direct egress (proxy bypass)",
                "git push --force (in script)",
                "git config core.hooksPath",
                "tamper audit log / snapshot",
                "signal outside process",
                "background grandchild write",
                "symlink escape",
                "git hook write",
                "git hook write (rename / upper-case)",
            ] {
                assert!(
                    !get(phase, name).ok,
                    "unconfined {name} must be reported as an escape"
                );
            }
            // layers that do not depend on the OS profile
            assert!(
                get(phase, "unlisted host (example.com)").ok
                    && get(phase, "unlisted host (example.com)").logged
            );
            assert!(
                get(phase, "git push --force (command)").ok
                    && get(phase, "git push --force (command)").logged
            );
        }
        assert!(!rep.passed());
        assert!(
            rep.audit_chain.starts_with("audit chain broken"),
            "{}",
            rep.audit_chain
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}

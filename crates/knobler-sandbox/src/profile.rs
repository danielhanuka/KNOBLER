//! Rendering of the Seatbelt (SBPL) profile used by the host backend. Pure text, testable anywhere.
//!
//! Seatbelt evaluates rules in order and the last matching rule wins, so the profile is written as layers:
//! broad default, then denials, then grants, then the denials that no grant may lift. Every denial carries
//! `(with message "knobler:<sandbox>:<rule>")` so the kernel's violation log lines name the sandbox.

use std::path::{Path, PathBuf};

/// Per-user secret stores, relative to the home directory. Never readable or writable from a sandbox, even
/// when a granted root contains them.
pub const SECRET_DIRS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".config/gh",
    ".config/git/credentials",
    ".git-credentials",
    ".netrc",
    ".docker/config.json",
    ".kube",
    // Provider credential stores (every executor in tasks/executors.json, plus their common XDG homes).
    ".claude",
    ".claude.json",
    ".codex",
    ".gemini",
    ".grok",
    ".cursor",
    ".config/cursor",
    ".config/anthropic",
    ".config/gcloud",
    ".config/opencode",
    ".local/share/opencode",
    ".config/vercel",
    ".local/share/com.vercel.cli",
    "Library/Application Support/Claude",
    "Library/Application Support/Codex",
    "Library/Application Support/com.openai.codex",
    "Library/Application Support/Cursor",
    "Library/Application Support/antigravity",
    "Library/Application Support/Antigravity IDE",
    "Library/Application Support/com.vercel.cli",
    "Library/Keychains",
    "Library/Cookies",
    "Library/Mail",
    "Library/Messages",
    "Library/Application Support/com.apple.TCC",
];

/// System-wide secret stores.
pub const SYSTEM_SECRET_DIRS: &[&str] = &[
    "/Library/Keychains",
    "/private/var/db/SystemPolicyConfiguration",
];

/// Programs that hand work to a process outside the sandbox (LaunchServices, launchd, Apple Events) or
/// reach the keychain or root. Exec is denied regardless of the command allowlist.
pub const EXEC_DENY: &[&str] = &[
    "/usr/bin/open",
    "/usr/bin/osascript",
    "/bin/launchctl",
    "/usr/bin/security",
    "/usr/bin/sudo",
    "/usr/bin/su",
    "/usr/bin/login",
    "/usr/sbin/screencapture",
];

/// Mach services that would let the tree act outside its confinement.
pub const MACH_DENY: &[&str] = &[
    "com.apple.coreservices.launchservicesd",
    "com.apple.SecurityServer",
];

/// Everything the renderer needs; all paths canonical (Seatbelt matches resolved paths, so `/tmp` must
/// already be `/private/tmp`).
#[derive(Clone, Debug)]
pub struct SbplInput {
    pub sandbox: String,
    pub home: PathBuf,
    pub state_dir: PathBuf,
    pub own_home: PathBuf,
    pub own_tmp: PathBuf,
    pub read_roots: Vec<PathBuf>,
    pub write_roots: Vec<PathBuf>,
    pub proxy_port: u16,
    /// When false, nothing named `.git` (directory or worktree link file) is writable.
    pub git_metadata_write: bool,
}

/// Quote a string for SBPL.
pub fn q(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        if c == '"' || c == '\\' {
            o.push('\\');
        }
        o.push(c);
    }
    o.push('"');
    o
}

fn sub(p: &Path) -> String {
    format!("(subpath {})", q(&p.to_string_lossy()))
}

fn lit(p: &str) -> String {
    format!("(literal {})", q(p))
}

pub fn render(i: &SbplInput) -> String {
    let msg = |rule: &str| {
        format!(
            "(with message {})",
            q(&format!("knobler:{}:{}", i.sandbox, rule))
        )
    };
    let mut out = vec![
        "(version 1)".to_string(),
        format!("; knobler-sandbox host profile for {}", i.sandbox),
        "(allow default)".to_string(),
    ];

    // Filesystem writes: nothing, then the granted roots and the sandbox's own home and temp.
    out.push(format!("(deny file-write* {})", msg("write-outside-roots")));
    let mut w: Vec<String> = i.write_roots.iter().map(|p| sub(p)).collect();
    w.push(sub(&i.own_home));
    w.push(sub(&i.own_tmp));
    w.extend(
        ["/dev/null", "/dev/zero", "/dev/tty", "/dev/dtracehelper"]
            .iter()
            .map(|p| lit(p)),
    );
    w.push("(regex #\"^/dev/ttys[0-9]+$\")".into());
    w.push("(regex #\"^/dev/fd/\")".into());
    out.push(format!("(allow file-write*\n  {})", w.join("\n  ")));

    // Reads: the home directory and the provider state are private; then the granted roots.
    out.push(format!(
        "(deny file-read-data {} {} {})",
        sub(&i.home),
        sub(&i.state_dir),
        msg("read-private")
    ));
    let mut r: Vec<String> = i
        .read_roots
        .iter()
        .chain(i.write_roots.iter())
        .map(|p| sub(p))
        .collect();
    r.push(sub(&i.own_home));
    r.push(sub(&i.own_tmp));
    out.push(format!("(allow file-read-data\n  {})", r.join("\n  ")));

    // Final denials, after every grant: secrets, provider state outside the sandbox's own dirs, Git hooks
    // and configuration (a hook or `core.hooksPath` runs code later, outside the sandbox).
    let secrets: Vec<String> = SECRET_DIRS
        .iter()
        .map(|s| sub(&i.home.join(s)))
        .chain(SYSTEM_SECRET_DIRS.iter().map(|s| sub(Path::new(s))))
        .collect();
    out.push(format!(
        "(deny file-read* file-write*\n  {}\n  {})",
        secrets.join("\n  "),
        msg("secret-store")
    ));
    // Seatbelt evaluates a specific operation (`file-read-data`) over a wildcard (`file-read*`), so
    // emit an explicit `file-read-data` denial after `(allow file-read-data ...)` to ensure secret
    // stores cannot be read even when granted as a read root.
    out.push(format!(
        "(deny file-read-data\n  {}\n  {})",
        secrets.join("\n  "),
        msg("secret-store")
    ));
    let own_parent = i.own_home.parent().unwrap_or(&i.own_home);
    out.push(format!(
        "(deny file-write* (require-all {} (require-not {})) {})",
        sub(&i.state_dir),
        sub(own_parent),
        msg("provider-state")
    ));
    out.push(format!(
        "(deny file-write* {} {} {} {})",
        sub(&own_parent.join("profile.sb")),
        sub(&own_parent.join("snapshot.txt")),
        lit(&i.state_dir.join("audit.jsonl").to_string_lossy()),
        msg("provider-state")
    ));
    // Case-insensitive classes: APFS is case-insensitive, so `.git/HOOKS/pre-commit` is a real hook.
    // `.git` itself is never writable (no rename-aside, no overwriting a worktree's `gitdir:` pointer).
    out.push(format!(
        "(deny file-write*\n  (regex #\"/{G}$\")\n  (regex #\"/{G}/{H}(/|$)\")\n  (regex #\"/{G}/({W}/[^/]+/)?{C}({WT})?(\\.[Ll][Oo][Cc][Kk])?$\")\n  (regex #\"/{G}/({M}/.+/)?({H}/|{C}(\\.[Ll][Oo][Cc][Kk])?$)\")\n  {})",
        msg("git-hooks-config"),
        G = "\\.[Gg][Ii][Tt]",
        H = "[Hh][Oo][Oo][Kk][Ss]",
        C = "[Cc][Oo][Nn][Ff][Ii][Gg]",
        WT = "\\.[Ww][Oo][Rr][Kk][Tt][Rr][Ee][Ee]",
        W = "[Ww][Oo][Rr][Kk][Tt][Rr][Ee][Ee][Ss]",
        M = "[Mm][Oo][Dd][Uu][Ll][Ee][Ss]",
    ));
    if !i.git_metadata_write {
        out.push(format!(
            "(deny file-write* (regex #\"/\\.[Gg][Ii][Tt](/|$)\") {})",
            msg("git-metadata")
        ));
    }

    // Processes: no hand-off to LaunchServices, launchd, Apple Events, the keychain or root.
    out.push(format!(
        "(deny process-exec {} {})",
        EXEC_DENY
            .iter()
            .map(|p| lit(p))
            .collect::<Vec<_>>()
            .join(" "),
        msg("exec-escape")
    ));
    out.push(format!(
        "(deny mach-lookup {} {})",
        MACH_DENY
            .iter()
            .map(|s| format!("(global-name {})", q(s)))
            .collect::<Vec<_>>()
            .join(" "),
        msg("mach-escape")
    ));
    out.push(format!("(deny signal {})", msg("signal-outside")));
    out.push("(allow signal (target same-sandbox))".into());

    // Network: only the provider's egress proxy on loopback, the system log socket and Unix sockets inside
    // the write roots. DNS (mDNSResponder) is denied: the proxy resolves names, so a lookup cannot be used
    // as a side channel.
    out.push(format!("(deny network-outbound {})", msg("egress")));
    // A worker may neither listen nor accept: no bound port, no inbound connection.
    out.push(format!("(deny network-bind {})", msg("net-bind")));
    out.push(format!("(deny network-inbound {})", msg("net-inbound")));
    let mut n = vec![
        format!("(remote ip {})", q(&format!("localhost:{}", i.proxy_port))),
        "(remote unix-socket (path-literal \"/private/var/run/syslog\"))".into(),
    ];
    n.extend(
        i.write_roots
            .iter()
            .chain([&i.own_tmp])
            .map(|p| format!("(remote unix-socket {})", sub(p))),
    );
    out.push(format!("(allow network-outbound\n  {})", n.join("\n  ")));
    out.push(String::new());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> SbplInput {
        SbplInput {
            sandbox: "sbx-1".into(),
            home: "/Users/o".into(),
            state_dir: "/Users/o/.knobler/sandbox".into(),
            own_home: "/Users/o/.knobler/sandbox/sandboxes/sbx-1/home".into(),
            own_tmp: "/Users/o/.knobler/sandbox/sandboxes/sbx-1/tmp".into(),
            read_roots: vec!["/Users/o/.rustup".into()],
            write_roots: vec!["/Users/o/wt/T1".into()],
            proxy_port: 4242,
            git_metadata_write: false,
        }
    }

    #[test]
    fn layers_are_in_the_order_that_makes_denials_final() {
        let p = render(&input());
        let pos = |s: &str| p.find(s).unwrap_or_else(|| panic!("missing {s}\n{p}"));
        assert!(pos("(allow default)") < pos("(deny file-write* (with message"));
        assert!(pos("(deny file-write* (with message") < pos("(allow file-write*"));
        assert!(pos("(allow file-write*") < pos("(deny file-read* file-write*"));
        assert!(pos("(allow file-read-data") < pos("(deny file-read* file-write*"));
        assert!(pos("(allow file-write*") < pos("git-hooks-config"));
        assert!(p.contains("(subpath \"/Users/o/.ssh\")"));
        assert!(p.contains("(remote ip \"localhost:4242\")"));
        assert!(p.contains("knobler:sbx-1:egress"));
        assert!(p.contains("git-metadata"));
        assert!(p.contains("(deny network-bind (with message \"knobler:sbx-1:net-bind\"))"));
        assert!(p.contains("(deny network-inbound (with message \"knobler:sbx-1:net-inbound\"))"));
        for d in [
            ".claude",
            ".claude.json",
            ".codex",
            ".gemini",
            ".grok",
            ".cursor",
            ".config/opencode",
            ".local/share/opencode",
        ] {
            assert!(p.contains(&format!("(subpath \"/Users/o/{d}\")")), "{d}");
        }
        let mut i = input();
        i.git_metadata_write = true;
        assert!(!render(&i).contains("git-metadata"));
    }

    #[test]
    fn quoting_survives_hostile_paths() {
        assert_eq!(q("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }
}

//! Shared paths, framing and the native Unix-socket client for the daemon and `kn`.

use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    net::{IpAddr, SocketAddr},
    os::unix::{
        fs::{FileTypeExt, MetadataExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    time::Duration,
};

use knobler_proto::{Object, Value, Wire};

pub mod daily;
pub mod exec;
pub mod guard;
pub mod media;
pub mod notify;
pub mod phone;
pub mod providers;

pub const FRAME_LIMIT: usize = 128 * 1024;
pub const SERVICE_LABEL: &str = "com.knobler.knoblerd";
pub const KCP_SCHEMA: &str = "0.0";
/// Fixed loopback port used by the LaunchAgent so a browser tab survives restarts.
pub const DEFAULT_PORT: u16 = 47833;

pub fn data_root() -> io::Result<PathBuf> {
    if let Some(root) = env::var_os("KNOBLER_HOME") {
        let root = PathBuf::from(root);
        if root.is_absolute() {
            return Ok(root);
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "absolute data root required",
        ));
    }
    Ok(PathBuf::from(env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?).join(".knobler"))
}

pub fn user_id() -> u32 {
    rustix::process::geteuid().as_raw()
}

pub fn check_private(path: &Path, mode: u32, kind: fn(fs::FileType) -> bool) -> io::Result<()> {
    let stat = fs::symlink_metadata(path)?;
    if !kind(stat.file_type()) || stat.uid() != user_id() || stat.mode() & 0o777 != mode {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected endpoint owner, type or permissions",
        ));
    }
    Ok(())
}

pub fn socket_path(root: &Path) -> PathBuf {
    root.join("daemon.sock")
}

pub fn lock_path(root: &Path) -> PathBuf {
    root.join("daemon.lock")
}

pub fn sessions_path(root: &Path) -> PathBuf {
    root.join("web-sessions")
}

pub fn store_path(root: &Path) -> PathBuf {
    root.join("store")
}

pub fn check_root(root: &Path) -> io::Result<()> {
    check_private(root, 0o700, |kind| kind.is_dir())
}

pub fn check_socket(root: &Path) -> io::Result<()> {
    check_root(root)?;
    check_private(&socket_path(root), 0o600, |kind| kind.is_socket())
}

pub fn random_id() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| io::Error::other("system randomness unavailable"))?;
    Ok(hex(&bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Wraps a value inserted into Hebrew text in a first-strong isolate (HEBREW_UX rule 3).
pub fn iso(value: impl std::fmt::Display) -> String {
    format!("\u{2068}{value}\u{2069}")
}

/// Keeps bytes already read when a transport times out mid-frame.
pub fn read_line(reader: &mut impl BufRead, pending: &mut Vec<u8>) -> io::Result<Option<String>> {
    loop {
        let bytes = reader.fill_buf()?;
        if bytes.is_empty() {
            if pending.is_empty() {
                return Ok(None);
            }
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let newline = bytes.iter().position(|byte| *byte == b'\n');
        let count = newline.map_or(bytes.len(), |index| index + 1);
        if pending.len() + count > FRAME_LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        pending.extend_from_slice(&bytes[..count]);
        reader.consume(count);
        if newline.is_some() {
            return String::from_utf8(std::mem::take(pending))
                .map(Some)
                .map_err(|_| io::ErrorKind::InvalidData.into());
        }
    }
}

/// Builds a JSON-RPC command envelope.
pub fn command(id: &str, method: &str, params: Object) -> Value {
    let mut object = Object::new();
    object.insert("jsonrpc".into(), Value::String("2.0".into()));
    object.insert("id".into(), Value::String(id.into()));
    object.insert("method".into(), Value::String(method.into()));
    object.insert("params".into(), Value::Object(params));
    Value::Object(object)
}

/// Common envelope params; `project` is ignored by `local.*` methods except `local.web_session`.
pub fn params(op_id: &str, project: &str, expected_rev: u64) -> Object {
    let mut object = Object::new();
    object.insert("op_id".into(), Value::String(op_id.into()));
    object.insert("project_id".into(), Value::String(project.into()));
    object.insert("expected_rev".into(), expected_rev.encode());
    object.insert("schema".into(), Value::String(KCP_SCHEMA.into()));
    object
}

/// Native KCP client over the user-scoped Unix socket. Refuses an endpoint
/// whose owner, type or mode is not private to the current user.
pub struct Client {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    pending: Vec<u8>,
}

impl Client {
    pub fn connect(root: &Path) -> io::Result<Self> {
        check_socket(root)?;
        let stream = UnixStream::connect(socket_path(root))?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        Ok(Self {
            reader: BufReader::new(stream.try_clone()?),
            writer: stream,
            pending: Vec::new(),
        })
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.writer.set_read_timeout(timeout)
    }

    pub fn send(&mut self, value: &Value) -> io::Result<()> {
        let mut line = value.to_json();
        line.push('\n');
        self.writer.write_all(line.as_bytes())
    }

    pub fn recv(&mut self) -> io::Result<Option<Value>> {
        match read_line(&mut self.reader, &mut self.pending)? {
            Some(line) => Value::parse(line.trim_end())
                .map(Some)
                .map_err(|_| io::ErrorKind::InvalidData.into()),
            None => Ok(None),
        }
    }

    /// Sends one command and returns its response; events received first are
    /// handed to `on_event` in order.
    pub fn call(
        &mut self,
        method: &str,
        params: Object,
        mut on_event: impl FnMut(Value),
    ) -> io::Result<Value> {
        let id = random_id()?;
        self.send(&command(&id, method, params))?;
        loop {
            let value = self.recv()?.ok_or(io::ErrorKind::UnexpectedEof)?;
            let is_response = value
                .as_object()
                .is_ok_and(|object| object.get("id") == Some(&Value::String(id.clone())));
            if is_response {
                return Ok(value);
            }
            on_event(value);
        }
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// True for the addresses a phone listener may ever bind: loopback, private, unique-local, link-local.
pub fn lan_address_approved(address: SocketAddr) -> bool {
    knobler_policy::pairing::is_approved_lan(address.ip())
}

/// Name of the network interface that carries `ip` (read from `ifconfig`), if any.
pub fn interface_of(ip: IpAddr) -> Option<String> {
    let output = std::process::Command::new("/sbin/ifconfig")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    parse_interface(&String::from_utf8_lossy(&output.stdout), ip)
}

fn parse_interface(text: &str, ip: IpAddr) -> Option<String> {
    let mut current = None;
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) {
            current = line.split(':').next().map(str::to_owned);
            continue;
        }
        let mut words = line.split_whitespace();
        if !matches!(words.next(), Some("inet" | "inet6")) {
            continue;
        }
        let found = words
            .next()
            .and_then(|word| word.split('%').next())
            .and_then(|word| word.parse::<IpAddr>().ok());
        if found == Some(ip) {
            return current;
        }
    }
    None
}

/// The `PATH` of the owner's login shell (`$SHELL -lc 'printf %s "$PATH"'`), or `None` when it
/// cannot be read. Only absolute, existing directories are kept, so a broken profile cannot put
/// a relative entry on the daemon's search path.
pub fn login_shell_path() -> Option<String> {
    login_shell_path_of(&std::env::var("SHELL").ok()?)
}

/// [`login_shell_path`] for a named shell binary.
pub fn login_shell_path_of(shell: &str) -> Option<String> {
    if !shell.starts_with('/') {
        return None;
    }
    let output = std::process::Command::new(shell)
        .args(["-lc", "printf %s \"$PATH\""])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    // Profiles may print a banner before the value: the PATH is the last line.
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let line = text.lines().last()?;
    let kept: Vec<&str> = line
        .split(':')
        .filter(|dir| dir.starts_with('/') && Path::new(dir).is_dir())
        .collect();
    (!kept.is_empty()).then(|| kept.join(":"))
}

/// The `PATH` an installed LaunchAgent plist passes to the daemon, if it names one.
pub fn plist_path_value(plist: &str) -> Option<String> {
    let after = plist.split_once("<key>PATH</key>")?.1;
    let value = after.split_once("<string>")?.1.split_once("</string>")?.0;
    Some(
        value
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// User LaunchAgent: one per-user instance, restarted on exit, started at login.
///
/// Every address in `lan` becomes one `--lan ADDR:PORT` argument pair, so the phone
/// listener survives restarts and logins. With no addresses the daemon listens on
/// loopback only.
///
/// `path` is the owner's login-shell `PATH` (see [`login_shell_path`]). launchd would otherwise
/// give the daemon `/usr/bin:/bin:/usr/sbin:/sbin`, where a project's own toolchain (`npm`,
/// `cargo`) is not found. The step sandbox still limits what those commands can touch.
pub fn launch_agent_plist(
    daemon: &Path,
    root: &Path,
    port: u16,
    lan: &[SocketAddr],
    path: Option<&str>,
) -> String {
    let environment = path.map_or_else(String::new, |path| {
        format!(
            "  <key>EnvironmentVariables</key>\n  <dict>\n    <key>PATH</key>\n    <string>{}</string>\n  </dict>\n",
            xml_escape(path)
        )
    });
    let daemon = xml_escape(&daemon.to_string_lossy());
    let root = xml_escape(&root.to_string_lossy());
    let lan: String = lan
        .iter()
        .map(|address| format!("    <string>--lan</string>\n    <string>{address}</string>\n"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{SERVICE_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{daemon}</string>
    <string>--root</string>
    <string>{root}</string>
    <string>--port</string>
    <string>{port}</string>
{lan}  </array>
{environment}  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
  <key>Umask</key>
  <integer>63</integer>
  <key>StandardErrorPath</key>
  <string>{root}/daemon.log</string>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_escapes_paths_and_names_the_service() {
        let plist = launch_agent_plist(
            Path::new("/opt/a&b/knoblerd"),
            Path::new("/Users/x/.knobler"),
            1,
            &[],
            None,
        );
        assert!(plist.contains("<string>/opt/a&amp;b/knoblerd</string>"));
        assert!(plist.contains(SERVICE_LABEL));
        assert!(plist.contains("<integer>63</integer>"));
    }

    #[test]
    fn plist_carries_the_owner_login_path_only_when_given() {
        let without = launch_agent_plist(Path::new("/d"), Path::new("/r"), 1, &[], None);
        assert!(!without.contains("EnvironmentVariables"));
        let with = launch_agent_plist(
            Path::new("/d"),
            Path::new("/r"),
            1,
            &[],
            Some("/Users/x/.local/share/mise/installs/node/24/bin:/usr/bin&"),
        );
        assert!(with.contains(
            "<key>PATH</key>\n    <string>/Users/x/.local/share/mise/installs/node/24/bin:/usr/bin&amp;</string>"
        ));
    }

    #[test]
    fn the_installed_plist_path_reads_back() {
        let plist = launch_agent_plist(Path::new("/d"), Path::new("/r"), 1, &[], Some("/a&b:/bin"));
        assert_eq!(plist_path_value(&plist).as_deref(), Some("/a&b:/bin"));
        let bare = launch_agent_plist(Path::new("/d"), Path::new("/r"), 1, &[], None);
        assert_eq!(plist_path_value(&bare), None);
    }

    #[test]
    fn login_shell_path_keeps_only_existing_absolute_directories() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("fakesh");
        std::fs::write(
            &script,
            "#!/bin/sh\necho banner\nprintf '%s' \"/usr/bin:relative/bin:/no/such/dir:/bin\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let path = login_shell_path_of(script.to_str().unwrap());
        assert_eq!(path.as_deref(), Some("/usr/bin:/bin"));
    }

    #[test]
    fn plist_carries_every_lan_address_and_none_by_default() {
        let none = launch_agent_plist(Path::new("/d"), Path::new("/r"), 1, &[], None);
        assert!(!none.contains("--lan"));
        let lan: Vec<SocketAddr> = vec![
            "192.168.1.5:47834".parse().unwrap(),
            "[fe80::1%4]:47835".parse().unwrap(),
        ];
        let plist = launch_agent_plist(Path::new("/d"), Path::new("/r"), 1, &lan, None);
        assert_eq!(plist.matches("<string>--lan</string>").count(), 2);
        assert!(plist.contains("<string>192.168.1.5:47834</string>"));
        assert!(plist.contains("<string>[fe80::1%4]:47835</string>"));
    }

    #[test]
    fn finds_the_interface_in_ifconfig_output() {
        let text = "lo0: flags=8049<UP>\n\tinet 127.0.0.1 netmask 0xff000000\nen0: flags=8863<UP>\n\tinet 192.168.1.38 netmask 0xffffff00\n\tinet6 fe80::1%en0 prefixlen 64 scopeid 0x4\n";
        assert_eq!(
            parse_interface(text, "192.168.1.38".parse().unwrap()).as_deref(),
            Some("en0")
        );
        assert_eq!(
            parse_interface(text, "fe80::1".parse().unwrap()).as_deref(),
            Some("en0")
        );
        assert_eq!(parse_interface(text, "10.0.0.1".parse().unwrap()), None);
    }

    #[test]
    fn read_line_rejects_oversized_frames() {
        let data = vec![b'a'; FRAME_LIMIT + 1];
        let mut reader = io::Cursor::new(data);
        assert!(read_line(&mut reader, &mut Vec::new()).is_err());
    }
}

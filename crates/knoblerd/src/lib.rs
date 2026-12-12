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

/// Every address of every network interface of this Mac, read from `ifconfig`, or `None` when
/// that cannot be read (callers then keep what they have instead of acting on an empty list).
pub fn interfaces() -> Option<Vec<(String, IpAddr)>> {
    let output = std::process::Command::new("/sbin/ifconfig")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| parse_interfaces(&String::from_utf8_lossy(&output.stdout)))
}

/// Name of the network interface that carries `ip` (read from `ifconfig`), if any.
pub fn interface_of(ip: IpAddr) -> Option<String> {
    interface_in(&interfaces()?, ip)
}

/// Name of the interface in `list` that carries `ip`.
pub fn interface_in(list: &[(String, IpAddr)], ip: IpAddr) -> Option<String> {
    list.iter()
        .find(|(_, found)| *found == ip)
        .map(|(name, _)| name.clone())
}

fn parse_interfaces(text: &str) -> Vec<(String, IpAddr)> {
    let mut current = None;
    let mut found = Vec::new();
    for line in text.lines() {
        if !line.starts_with([' ', '\t']) {
            current = line.split(':').next().map(str::to_owned);
            continue;
        }
        let mut words = line.split_whitespace();
        if !matches!(words.next(), Some("inet" | "inet6")) {
            continue;
        }
        if let (Some(name), Some(ip)) = (
            &current,
            words
                .next()
                .and_then(|word| word.split('%').next())
                .and_then(|word| word.parse::<IpAddr>().ok()),
        ) {
            found.push((name.clone(), ip));
        }
    }
    found
}

/// Where the phone listener is asked to bind: one fixed address, or whatever approved address a
/// named interface carries now (so a DHCP lease that moves the Mac does not strand the phone).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LanSpec {
    Address(SocketAddr),
    Interface { name: String, port: u16 },
}

impl std::str::FromStr for LanSpec {
    type Err = ();

    /// `ADDR:PORT` or `IFACE:PORT` (for example `en0:4733`).
    fn from_str(text: &str) -> Result<Self, ()> {
        if let Ok(address) = text.parse::<SocketAddr>() {
            return Ok(Self::Address(address));
        }
        let (name, port) = text.rsplit_once(':').ok_or(())?;
        let valid = (1..=15).contains(&name.len())
            && name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
        match port.parse::<u16>() {
            Ok(port) if valid => Ok(Self::Interface {
                name: name.to_owned(),
                port,
            }),
            _ => Err(()),
        }
    }
}

impl std::fmt::Display for LanSpec {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Address(address) => write!(formatter, "{address}"),
            Self::Interface { name, port } => write!(formatter, "{name}:{port}"),
        }
    }
}

impl LanSpec {
    pub fn port(&self) -> u16 {
        match self {
            Self::Address(address) => address.port(),
            Self::Interface { port, .. } => *port,
        }
    }

    /// Whether this spec may ever get a socket. An interface is limited by what it carries
    /// ([`LanSpec::resolve`]); a fixed address by `is_approved_lan` itself.
    pub fn approved(&self) -> bool {
        match self {
            Self::Address(address) => lan_address_approved(*address),
            Self::Interface { .. } => true,
        }
    }

    /// The address to listen on given the interfaces `list`, or `None` when it is on none.
    /// An interface yields its best approved address: IPv4 before IPv6, a routable one before
    /// a self-assigned 169.254.x.y, and never a link-local IPv6 one (it would need a scope id).
    pub fn resolve(&self, list: &[(String, IpAddr)]) -> Option<SocketAddr> {
        match self {
            Self::Address(address) => interface_in(list, address.ip()).map(|_| *address),
            Self::Interface { name, port } => {
                let rank = |ip: &IpAddr| match ip {
                    IpAddr::V4(v4) if !v4.is_link_local() => 0,
                    IpAddr::V4(_) => 1,
                    IpAddr::V6(v6) if v6.segments()[0] & 0xffc0 != 0xfe80 => 2,
                    IpAddr::V6(_) => 3,
                };
                list.iter()
                    .filter(|(found, ip)| {
                        found == name
                            && rank(ip) < 3
                            && knobler_policy::pairing::is_approved_lan(*ip)
                    })
                    .min_by_key(|(_, ip)| rank(ip))
                    .map(|(_, ip)| SocketAddr::new(*ip, *port))
            }
        }
    }
}

/// What a phone listener should do after the interfaces were read again.
#[derive(Debug, Eq, PartialEq)]
pub enum Rebind {
    Keep,
    /// Close what is bound (if anything) and bind this address.
    Bind(SocketAddr),
    /// The address is gone: close the socket.
    Close,
}

/// Decides, from the interfaces `list`, how the listener for `spec` that is bound to `bound`
/// must change. The port a bound address got (a configured port 0) is not compared.
pub fn rebind(spec: &LanSpec, bound: Option<SocketAddr>, list: &[(String, IpAddr)]) -> Rebind {
    match (spec.resolve(list), bound) {
        (Some(want), Some(have)) if want.ip() == have.ip() => Rebind::Keep,
        (Some(want), _) => Rebind::Bind(want),
        (None, Some(_)) => Rebind::Close,
        (None, None) => Rebind::Keep,
    }
}

/// Keeps the directories of a `PATH` value that exist, are absolute and lie outside every root
/// in `temporary` (a login shell inside a terminal session adds `…/T/otty-shell-1587/bin`,
/// which is gone with the session), in their original order and once each.
pub fn clean_path(value: &str, temporary: &[PathBuf]) -> Option<String> {
    let mut kept: Vec<&str> = Vec::new();
    for dir in value.split(':') {
        let path = Path::new(dir);
        if !dir.starts_with('/') || !path.is_dir() || kept.contains(&dir) {
            continue;
        }
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if temporary
            .iter()
            .any(|root| real.starts_with(root) || path.starts_with(root))
        {
            continue;
        }
        kept.push(dir);
    }
    (!kept.is_empty()).then(|| kept.join(":"))
}

/// Folders whose contents do not outlive the login session or the reboot.
pub fn temporary_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = ["/tmp", "/var/tmp", "/var/folders"]
        .iter()
        .map(PathBuf::from)
        .collect();
    if let Some(dir) = env::var_os("TMPDIR").map(PathBuf::from) {
        if dir.is_absolute() && dir.parent().is_some() {
            roots.push(dir);
        }
    }
    let real: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .collect();
    roots.extend(real);
    roots
}

/// The `PATH` of the owner's login shell (`$SHELL -lc 'printf %s "$PATH"'`), or `None` when it
/// cannot be read. Only absolute, existing directories outside temporary folders are kept, once
/// each ([`clean_path`]), so a broken profile cannot put a relative entry on the daemon's search
/// path and a session-only directory is not baked into the LaunchAgent.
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
    clean_path(text.lines().last()?, &temporary_roots())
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
/// Every entry in `lan` (an address or an interface, with its port) becomes one `--lan` argument pair, so the phone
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
    lan: &[LanSpec],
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
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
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
        let lan: Vec<LanSpec> = vec![
            "192.168.1.5:47834".parse().unwrap(),
            "[fe80::1%4]:47835".parse().unwrap(),
            "en0:4733".parse().unwrap(),
        ];
        let plist = launch_agent_plist(Path::new("/d"), Path::new("/r"), 1, &lan, None);
        assert_eq!(plist.matches("<string>--lan</string>").count(), 3);
        assert!(plist.contains("<string>en0:4733</string>"));
        assert!(plist.contains("<string>192.168.1.5:47834</string>"));
        assert!(plist.contains("<string>[fe80::1%4]:47835</string>"));
    }

    #[test]
    fn finds_the_interface_in_ifconfig_output() {
        let text = "lo0: flags=8049<UP>\n\tinet 127.0.0.1 netmask 0xff000000\nen0: flags=8863<UP>\n\tinet 192.168.50.38 netmask 0xffffff00\n\tinet6 fe80::1%en0 prefixlen 64 scopeid 0x4\n";
        let list = parse_interfaces(text);
        assert_eq!(
            interface_in(&list, "192.168.50.38".parse().unwrap()).as_deref(),
            Some("en0")
        );
        assert_eq!(
            interface_in(&list, "fe80::1".parse().unwrap()).as_deref(),
            Some("en0")
        );
        assert_eq!(interface_in(&list, "10.0.0.1".parse().unwrap()), None);
    }

    fn lists(entries: &[(&str, &str)]) -> Vec<(String, IpAddr)> {
        entries
            .iter()
            .map(|(name, ip)| ((*name).to_owned(), ip.parse().unwrap()))
            .collect()
    }

    #[test]
    fn a_lan_spec_is_an_address_or_an_interface_with_a_port() {
        let fixed: LanSpec = "192.168.50.63:4733".parse().unwrap();
        assert_eq!(
            fixed,
            LanSpec::Address("192.168.50.63:4733".parse().unwrap())
        );
        let named: LanSpec = "en0:4733".parse().unwrap();
        assert_eq!(
            named,
            LanSpec::Interface {
                name: "en0".into(),
                port: 4733
            }
        );
        assert_eq!(named.to_string(), "en0:4733");
        assert_eq!(fixed.to_string(), "192.168.50.63:4733");
        for bad in [
            "nonsense",
            "en0",
            "en0:",
            ":4733",
            "en0:70000",
            "0en:1",
            "en 0:1",
            "a/b:1",
            "x:y",
        ] {
            assert!(bad.parse::<LanSpec>().is_err(), "{bad}");
        }
        assert!("[2001:db8::1]:4000".parse::<LanSpec>().is_ok());
    }

    #[test]
    fn an_interface_resolves_to_its_best_approved_address() {
        let named: LanSpec = "en0:4733".parse().unwrap();
        let list = lists(&[
            ("lo0", "127.0.0.1"),
            ("en0", "fe80::1c2"),
            ("en0", "169.254.7.7"),
            ("en0", "192.168.50.38"),
            ("en0", "fd00::38"),
            ("en1", "10.0.0.5"),
        ]);
        assert_eq!(
            named.resolve(&list),
            Some("192.168.50.38:4733".parse().unwrap())
        );
        // Only a public address, or only a link-local IPv6 one: nothing to listen on.
        assert_eq!(
            named.resolve(&lists(&[("en0", "8.8.8.8"), ("en0", "fe80::1")])),
            None
        );
        assert_eq!(named.resolve(&lists(&[("en1", "10.0.0.5")])), None);
        // A fixed address resolves only while some interface carries it.
        let fixed: LanSpec = "192.168.50.63:4733".parse().unwrap();
        assert_eq!(fixed.resolve(&list), None);
        assert!(fixed.resolve(&lists(&[("en0", "192.168.50.63")])).is_some());
    }

    #[test]
    fn the_listener_follows_the_interface_when_the_mac_moves() {
        let named: LanSpec = "en0:4733".parse().unwrap();
        let at = |ip: &str| -> SocketAddr { format!("{ip}:4733").parse().unwrap() };
        let first = lists(&[("lo0", "127.0.0.1"), ("en0", "192.168.50.38")]);
        let moved = lists(&[("lo0", "127.0.0.1"), ("en0", "192.168.50.63")]);
        let away = lists(&[("lo0", "127.0.0.1")]);
        // Start: nothing bound yet.
        assert_eq!(
            rebind(&named, None, &first),
            Rebind::Bind(at("192.168.50.38"))
        );
        // The same list again changes nothing, whatever port the bind produced.
        assert_eq!(
            rebind(&named, Some(at("192.168.50.38")), &first),
            Rebind::Keep
        );
        // DHCP moved the Mac from .38 to .63: bind the new address.
        assert_eq!(
            rebind(&named, Some(at("192.168.50.38")), &moved),
            Rebind::Bind(at("192.168.50.63"))
        );
        // Wi-Fi off: close; nothing to do while it stays off; back on: bind again.
        assert_eq!(
            rebind(&named, Some(at("192.168.50.63")), &away),
            Rebind::Close
        );
        assert_eq!(rebind(&named, None, &away), Rebind::Keep);
        assert_eq!(
            rebind(&named, None, &moved),
            Rebind::Bind(at("192.168.50.63"))
        );
        // A fixed address follows the same rules: it is closed when it leaves.
        let fixed: LanSpec = "192.168.50.38:4733".parse().unwrap();
        assert_eq!(
            rebind(&fixed, Some(at("192.168.50.38")), &moved),
            Rebind::Close
        );
        assert_eq!(
            rebind(&fixed, None, &first),
            Rebind::Bind(at("192.168.50.38"))
        );
    }

    #[test]
    fn the_captured_path_drops_session_only_directories_and_duplicates() {
        let scratch = tempfile::tempdir().unwrap();
        let session = scratch.path().join("T/otty-shell-1587/bin");
        let other = scratch.path().join("T/other");
        fs::create_dir_all(&session).unwrap();
        fs::create_dir_all(&other).unwrap();
        // The scratch folder stands for the OS temporary root; /usr/bin and /bin are outside it.
        let roots = vec![fs::canonicalize(scratch.path()).unwrap()];
        let value = format!(
            "{}:/usr/bin:/bin:/usr/bin:relative/bin:/no/such/dir:{}:/bin:/usr/sbin",
            session.display(),
            other.display()
        );
        assert_eq!(
            clean_path(&value, &roots).as_deref(),
            Some("/usr/bin:/bin:/usr/sbin")
        );
        // Nothing left means no PATH at all.
        assert_eq!(clean_path(&session.display().to_string(), &roots), None);
        // The real temporary roots of this host are known, and the macOS session folder is one.
        let real = temporary_roots();
        assert!(real.iter().any(|root| root == Path::new("/tmp")));
        assert!(real.iter().any(|root| root == Path::new("/var/folders")));
        let per_user = std::env::temp_dir().join("otty-shell-1");
        fs::create_dir_all(per_user.join("bin")).unwrap();
        let value = format!("{}:/usr/bin", per_user.join("bin").display());
        let cleaned = clean_path(&value, &real);
        let _ = fs::remove_dir_all(&per_user);
        assert_eq!(cleaned.as_deref(), Some("/usr/bin"));
    }

    #[test]
    fn read_line_rejects_oversized_frames() {
        let data = vec![b'a'; FRAME_LIMIT + 1];
        let mut reader = io::Cursor::new(data);
        assert!(read_line(&mut reader, &mut Vec::new()).is_err());
    }
}

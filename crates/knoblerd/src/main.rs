//! knoblerd: the per-user KNOBLER daemon. It owns all state; clients only send
//! commands and render events. One instance per data root, enforced by an
//! exclusive lock held for the life of the process.

mod gateway;
mod lan;
mod rpc;
mod workspace;

use std::{
    env, fs,
    io::{self, BufReader, Write},
    net::{SocketAddr, TcpListener},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use knobler_proto::Wire;
use knoblerd::{LanSpec, iso};
use rustix::fs::{FlockOperation, flock};

struct Options {
    root: Option<PathBuf>,
    port: u16,
    adapter: Option<String>,
    lan: Vec<LanSpec>,
    print_plist: bool,
}

fn usage() -> ExitCode {
    eprintln!(
        "שימוש: {} [--root DIR] [--port N] [--adapter ID[:MODEL] | sim:SCENARIO] [--lan ADDR:PORT|IFACE:PORT]... [--print-launch-agent]",
        iso("knoblerd")
    );
    ExitCode::from(64)
}

fn parse() -> Option<Options> {
    let mut options = Options {
        root: None,
        port: knoblerd::DEFAULT_PORT,
        adapter: None,
        lan: Vec::new(),
        print_plist: false,
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => options.root = Some(PathBuf::from(args.next()?)),
            "--port" => options.port = args.next()?.parse().ok()?,
            "--adapter" => options.adapter = Some(args.next()?),
            "--lan" => options.lan.push(args.next()?.parse().ok()?),
            "--print-launch-agent" => options.print_plist = true,
            _ => return None,
        }
    }
    if options.adapter.is_none() {
        options.adapter = env::var("KNOBLER_ADAPTER")
            .ok()
            .filter(|value| !value.is_empty());
    }
    Some(options)
}

fn fail(code: u8, message: String) -> ExitCode {
    eprintln!("{message}");
    ExitCode::from(code)
}

fn main() -> ExitCode {
    let Some(options) = parse() else {
        return usage();
    };
    let root =
        match options
            .root
            .clone()
            .map(Ok)
            .unwrap_or_else(knoblerd::data_root)
        {
            Ok(root) if root.is_absolute() => root,
            _ => return fail(
                64,
                "תיקיית הנתונים חייבת להיות נתיב מלא. דבר לא השתנה. הגדירו --root או KNOBLER_HOME."
                    .into(),
            ),
        };
    if options.print_plist {
        let daemon = env::current_exe().unwrap_or_else(|_| PathBuf::from("knoblerd"));
        let port = if options.port == 0 {
            knoblerd::DEFAULT_PORT
        } else {
            options.port
        };
        if let Some(address) = options
            .lan
            .iter()
            .find(|spec| !spec.approved() || spec.port() == 0)
        {
            return fail(
                77,
                format!(
                    "הכתובת {} אינה ברשת מקומית מאושרת עם פתחה קבועה (פרטית, מקומית או link-local). לא נוצר קובץ.",
                    iso(address)
                ),
            );
        }
        print!(
            "{}",
            knoblerd::launch_agent_plist(
                &daemon,
                &root,
                port,
                &options.lan,
                knoblerd::login_shell_path().as_deref()
            )
        );
        return ExitCode::SUCCESS;
    }
    // Everything the daemon creates is private to the user.
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    if !root.exists() {
        if let Err(error) = fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)
        {
            return fail(
                73,
                format!(
                    "לא ניתן ליצור את תיקיית הנתונים {}: {error}. דבר לא השתנה.",
                    iso(root.display())
                ),
            );
        }
    }
    if knoblerd::check_root(&root).is_err() {
        return fail(
            77,
            format!(
                "תיקיית הנתונים {} אינה פרטית (נדרש בעלים נוכחי והרשאות 0700). השירות לא הופעל והנתונים לא שונו. תקנו עם {}.",
                iso(root.display()),
                iso(format!("chmod 700 {}", root.display()))
            ),
        );
    }

    let catalog = knoblerd::providers::Catalog::load();
    let mut sim_adapter = None;
    let mut selected_provider = None;
    if let Some(spec) = options.adapter.as_deref() {
        if let Some(sim) = rpc::parse_adapter(spec) {
            sim_adapter = Some(sim);
        } else {
            match catalog.select(spec) {
                Ok(selection) => selected_provider = Some(selection),
                Err(knoblerd::providers::SelectionError::Unknown) => {
                    return fail(
                        64,
                        "המתאם אינו מוכר. דבר לא השתנה. בדקו את kn adapter list.".into(),
                    );
                }
                Err(knoblerd::providers::SelectionError::Ineligible) => {
                    return fail(
                        77,
                        "המתאם אינו כשיר או שמצב ההתחברות לא אומת. לא נשלחה עבודה חדשה. בדקו את kn doctor."
                            .into(),
                    );
                }
                Err(knoblerd::providers::SelectionError::InvalidModel) => {
                    return fail(
                        64,
                        "שם המודל אינו תקין. דבר לא השתנה. בדקו את אפשרויות המתאם.".into(),
                    );
                }
            }
        }
    }

    let lock = match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(knoblerd::lock_path(&root))
    {
        Ok(lock) => lock,
        Err(error) => {
            return fail(
                73,
                format!("לא ניתן לפתוח את קובץ הנעילה: {error}. דבר לא השתנה."),
            );
        }
    };
    if flock(&lock, FlockOperation::NonBlockingLockExclusive).is_err() {
        return fail(
            75,
            format!(
                "השירות כבר פועל עבור {}. לא הופעל מופע שני והנתונים לא שונו. בדקו עם {}.",
                iso(root.display()),
                iso("kn doctor")
            ),
        );
    }
    let _ = lock.set_len(0);
    let _ = writeln!(&lock, "{}", std::process::id());

    let store =
        knobler_store::Store::open(&knoblerd::store_path(&root)).map_err(|error| error.to_string());
    if let Err(error) = &store {
        eprintln!(
            "המאגר לא נפתח: {error}. השירות פועל לצורך אבחון בלבד. הריצו {}.",
            iso("kn doctor")
        );
    }

    let listener = match TcpListener::bind(("127.0.0.1", options.port)) {
        Ok(listener) => listener,
        Err(error) => {
            return fail(
                69,
                format!(
                    "לא ניתן להאזין בפתחה המקומית {}: {error}. הנתונים לא שונו. בחרו פתחה אחרת עם {}.",
                    iso(options.port),
                    iso("--port")
                ),
            );
        }
    };
    let port = listener
        .local_addr()
        .map(|address| address.port())
        .unwrap_or(options.port);
    let origin = format!("http://127.0.0.1:{port}");

    // Phone listeners: only approved local-network addresses ever get a socket. A listener
    // whose address no interface carries right now (Wi-Fi not up yet at login, the Mac away from
    // home, or DHCP moved it) must not take the whole service down: it stays configured, and
    // `lan::maintain` binds it as soon as the address appears and follows it when it moves.
    let interfaces = knoblerd::interfaces();
    let mut lan_listeners: Vec<Option<TcpListener>> = Vec::new();
    for spec in &options.lan {
        let (target, waiting) = match spec {
            LanSpec::Address(address) => (Some(*address), None),
            LanSpec::Interface { .. } => (
                interfaces.as_deref().and_then(|list| spec.resolve(list)),
                Some(()),
            ),
        };
        let Some(address) = target else {
            if waiting.is_some() {
                eprintln!(
                    "לאף כתובת ברשת מקומית מאושרת בממשק {} אין כעת מענה. ההאזנה לטלפון תיפתח כשתופיע; השירות המקומי פועל.",
                    iso(spec)
                );
            }
            lan_listeners.push(None);
            continue;
        };
        match knobler_policy::pairing::bind_approved_lan(address) {
            Ok(listener) => lan_listeners.push(Some(listener)),
            Err(knobler_policy::pairing::PairError::OffLanDenied) => {
                return fail(
                    77,
                    format!(
                        "הכתובת {} אינה ברשת מקומית מאושרת (פרטית, מקומית או link-local). לא נפתחה האזנה והנתונים לא שונו.",
                        iso(address)
                    ),
                );
            }
            Err(_) if knoblerd::interface_of(address.ip()).is_none() => {
                eprintln!(
                    "הכתובת {} אינה קיימת כעת באף ממשק. ההאזנה לטלפון תיפתח כשתופיע; השירות המקומי פועל.",
                    iso(address)
                );
                lan_listeners.push(None);
            }
            Err(_) => {
                return fail(
                    69,
                    format!(
                        "לא ניתן להאזין בכתובת {}. הנתונים לא שונו. בחרו כתובת או פתחה אחרת.",
                        iso(address)
                    ),
                );
            }
        }
    }
    let lan_bound: Vec<SocketAddr> = lan_listeners
        .iter()
        .flatten()
        .filter_map(|listener| listener.local_addr().ok())
        .collect();

    let socket = knoblerd::socket_path(&root);
    // We hold the lock, so any socket left here belongs to a dead instance.
    if fs::symlink_metadata(&socket).is_ok() && fs::remove_file(&socket).is_err() {
        return fail(
            73,
            format!(
                "לא ניתן להסיר שקע ישן {}. הנתונים לא שונו.",
                iso(socket.display())
            ),
        );
    }
    let unix = match UnixListener::bind(&socket) {
        Ok(unix) => unix,
        Err(error) => {
            return fail(
                73,
                format!("לא ניתן ליצור את השקע {}: {error}.", iso(socket.display())),
            );
        }
    };
    if fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).is_err()
        || knoblerd::check_socket(&root).is_err()
    {
        let _ = fs::remove_file(&socket);
        return fail(77, "השקע לא נוצר עם הרשאות 0600. השירות לא הופעל.".into());
    }

    let mut daemon_runtime = rpc::Runtime::new(
        store,
        origin.clone(),
        sim_adapter,
        Some(knoblerd::sessions_path(&root)),
        rpc::system_clock(),
    )
    .with_engine_root(root.join("engine"))
    .with_providers(
        catalog,
        knoblerd::providers::selection_file(&root),
        selected_provider,
    );
    // Approved steps run for real (worktree, OS sandbox, gates, merge queue) in the Git root each
    // project registered, with per-project state under the data root. No environment variable.
    daemon_runtime = daemon_runtime.with_step_state(root.join("exec"));
    let phone_tls = if options.lan.is_empty() {
        None
    } else {
        match daemon_runtime.phone_enable(options.lan.clone()) {
            Ok(tls) => {
                // Already bound at start: report them at once, before the first client asks.
                for (index, listener) in lan_listeners.iter().enumerate() {
                    let bound = listener.as_ref().and_then(|l| l.local_addr().ok());
                    daemon_runtime.phone_listening(index, bound);
                }
                Some(tls)
            }
            Err(_) => {
                let _ = fs::remove_file(&socket);
                return fail(
                    70,
                    "זהות המכשיר של ה-Mac לא נוצרה. ההאזנה לטלפון לא הופעלה.".into(),
                );
            }
        }
    };
    let workspace: workspace::Shared = Arc::default();
    daemon_runtime = daemon_runtime.with_workspace(workspace.clone());
    let runtime: rpc::Shared = Arc::new(Mutex::new(daemon_runtime));
    if let Some(tls) = phone_tls {
        for (index, (spec, listener)) in options.lan.iter().zip(lan_listeners).enumerate() {
            let (spec, runtime, tls) = (spec.clone(), runtime.clone(), tls.clone());
            thread::spawn(move || lan::maintain(index, spec, listener, runtime, tls));
        }
    }
    {
        let runtime = runtime.clone();
        let policy = gateway::Policy::new(port);
        thread::spawn(move || gateway::serve(listener, runtime, policy));
    }
    let mut ready = knobler_proto::Object::new();
    ready.insert("pid".into(), u64::from(std::process::id()).encode());
    ready.insert(
        "socket".into(),
        socket.to_string_lossy().into_owned().encode(),
    );
    ready.insert("origin".into(), origin.encode());
    if !lan_bound.is_empty() {
        ready.insert(
            "lan".into(),
            knobler_proto::Value::Array(
                lan_bound
                    .iter()
                    .map(|address| address.to_string().encode())
                    .collect(),
            ),
        );
    }
    println!("{}", knobler_proto::Value::Object(ready).to_json());
    let _ = io::stdout().flush();

    for stream in unix.incoming() {
        let Ok(stream) = stream else { continue };
        let runtime = runtime.clone();
        let workspace = workspace.clone();
        let socket = socket.clone();
        thread::spawn(move || {
            let _ = serve_unix(stream, &runtime, &workspace, &socket);
        });
    }
    drop(lock);
    ExitCode::SUCCESS
}

fn serve_unix(
    stream: UnixStream,
    runtime: &rpc::Shared,
    workspace: &workspace::Shared,
    socket: &std::path::Path,
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(50)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut pending = Vec::new();
    let mut cursor = None;
    loop {
        let mut outgoing = Vec::new();
        match knoblerd::read_line(&mut reader, &mut pending) {
            Ok(Some(line)) => {
                if let Some(reply) = workspace::intercept(workspace, line.trim_end()) {
                    writeln!(writer, "{reply}")?;
                    continue;
                }
                let mut runtime = runtime
                    .lock()
                    .map_err(|_| io::Error::other("runtime poisoned"))?;
                let reply = runtime.handle(line.trim_end(), None, &mut cursor);
                outgoing.push(reply.response.to_json());
                outgoing.extend(reply.events.iter().map(|event| event.encode().to_json()));
                if runtime.shutdown {
                    // Exit while holding the runtime lock: no transaction is in flight.
                    for line in &outgoing {
                        writeln!(writer, "{line}")?;
                    }
                    let _ = fs::remove_file(socket);
                    std::process::exit(0);
                }
            }
            Ok(None) => return Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) => return Err(error),
        }
        let mut guard = runtime
            .lock()
            .map_err(|_| io::Error::other("runtime poisoned"))?;
        guard.sweep_grants();
        let polled = guard.events(&mut cursor);
        drop(guard);
        if let Ok(events) = polled {
            outgoing.extend(events.iter().map(|event| event.encode().to_json()));
        }
        for line in outgoing {
            writeln!(writer, "{line}")?;
        }
    }
}

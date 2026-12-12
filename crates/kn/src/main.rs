//! kn: the native KNOBLER command-line client. A stateless view: every command
//! goes to the daemon over the private Unix socket and nothing is cached here.

use std::{
    env, fs,
    io::{self, BufRead, BufReader},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command as Process, ExitCode, Stdio},
    time::Duration,
};

use knobler_proto::{Value, Wire};
use knoblerd::{Client, iso};

const HELP: &str = "\
kn — לקוח שורת הפקודה של KNOBLER

שימוש: kn [--root DIR] <פקודה> [אפשרויות]

שירות ואבחון:
  kn doctor                      בדיקת השירות, השקע (socket), שלמות המאגר ומצב המתאם
  kn adapter list                הצגת המתאמים הכשירים לבחירה
  kn adapter select --adapter ID [--model MODEL]   שמירת בחירת המתאם והמודל
  kn service start|stop|status|uninstall   הפעלה, עצירה, מצב והסרה של השירות knoblerd (הנתונים נשמרים)
  kn service plist|install [--port N] [--lan ADDR:PORT|IFACE:PORT]...   הדפסת קובץ LaunchAgent או התקנתו וטעינתו מחדש (--lan: האזנה לטלפון ברשת מקומית מאושרת; בלעדיו רק לולאה מקומית)
  kn web --project P             כתובת מאומתת ללקוח הרשת המקומי
  kn events --project P [--from N] [--follow]   אירועים אחרי הרצף N

פקודות KCP (לכל פקודה: --project P [--rev N] [--op-id ID] [--step S] [--changes JSON] [--payload JSON]):
  kn project <פעולה>             לדוגמה: create, get, update
  kn conversation <פעולה>
  kn plan propose|approve|reject|revise
  kn project create --project P --repo DIR [--name N]   קישור פרויקט למאגר Git מקומי
  kn conversation message --project P --text 'מטרה' [--plan ID] [--rev N]   הצעת תוכנית
  kn plan approve --project P --plan ID --rev N --digest D   אישור הגרסה שהוצגה
  kn run start|stop|resume|rewind|fork
  kn step <פעולה>
  kn approval answer
  kn device pair --project P --device-public HEX   קוד התאמה חד־פעמי לטלפון (מפתח המכשיר שלו, 64 תווים הקס)
  kn device list --project P     המכשירים המותאמים ומצבם
  kn device revoke --project P [--device ID]   ביטול מכשיר (או כל המכשירים והחיבורים של הפרויקט)
  kn device grant --project P --device ID --pty ID [--seconds N]   הרשאת הקלדה זמנית של טלפון במסוף אחד (עד 3600 שניות)
  kn device grant-revoke --project P --device ID [--pty ID]   ביטול הרשאת הקלדה
  kn export create --out DIR     יצירת גיבוי דרך השירות הפועל
  kn export restore --from DIR --root NEWROOT   שחזור ללא שירות לתיקיית נתונים ריקה
";

fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let root_option = take_option(&mut args, "--root");
    let explicit_root = root_option.is_some();
    let root = match root_option {
        Some(root) => Ok(PathBuf::from(root)),
        None => knoblerd::data_root(),
    };
    let root = match root {
        Ok(root)
            if !root.is_absolute()
                && args.first().is_some_and(|a| a == "export")
                && args.get(1).is_some_and(|a| a == "restore") =>
        {
            match env::current_dir() {
                Ok(current) => current.join(root),
                Err(_) => {
                    eprintln!(
                        "לא ניתן לקבוע את תיקיית היעד. הנתונים נשמרו. בדקו את הנתיב ונסו שוב."
                    );
                    return ExitCode::from(1);
                }
            }
        }
        Ok(root) if root.is_absolute() => root,
        _ => {
            eprintln!(
                "תיקיית הנתונים חייבת להיות נתיב מלא. דבר לא השתנה. הגדירו --root או KNOBLER_HOME."
            );
            return ExitCode::from(64);
        }
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["help"] | ["--help"] | ["-h"] => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        ["doctor"] => doctor(&root),
        ["export", "restore", ..] if !explicit_root => usage(),
        ["export", action, ..] => export_command(&root, action, args[2..].to_vec()),
        ["adapter", action, ..] => adapter_command(&root, action, args[2..].to_vec()),
        ["service", action, ..] => service(&root, action, args[2..].to_vec()),
        ["web", ..] | ["events", ..] => {
            let (name, rest) = (words[0], args[1..].to_vec());
            let mut rest = rest;
            let project = take_option(&mut rest, "--project");
            let from = take_option(&mut rest, "--from");
            let follow = take_flag(&mut rest, "--follow");
            if !rest.is_empty() || project.is_none() {
                return usage();
            }
            let project = project.unwrap_or_default();
            if name == "web" {
                web(&root, &project)
            } else {
                events(&root, &project, from.as_deref(), follow)
            }
        }
        [family, action, ..] => kcp(&root, family, action, args[2..].to_vec()),
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprint!("הפקודה אינה תקינה. דבר לא השתנה.\n\n{HELP}");
    ExitCode::from(64)
}

fn take_option(args: &mut Vec<String>, name: &str) -> Option<String> {
    let index = args.iter().position(|arg| arg == name)?;
    if index + 1 >= args.len() {
        args.remove(index);
        return None;
    }
    let value = args.remove(index + 1);
    args.remove(index);
    Some(value)
}

fn take_flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|arg| arg != name);
    before != args.len()
}

fn connect(root: &Path) -> Result<Client, ExitCode> {
    Client::connect(root).map_err(|error| {
        if error.kind() == io::ErrorKind::PermissionDenied {
            eprintln!(
                "השקע (socket) אינו פרטי ולכן החיבור נחסם. הנתונים לא שונו. הריצו {} לפרטים.",
                iso("kn doctor")
            );
            ExitCode::from(77)
        } else {
            eprintln!(
                "השירות knoblerd אינו זמין. הנתונים שמורים במאגר. הפעילו אותו עם {} ובדקו עם {}.",
                iso("kn service start"),
                iso("kn doctor")
            );
            ExitCode::from(69)
        }
    })
}

/// Prints the result object as JSON, or the Hebrew error text; returns the exit code.
fn report(response: &Value) -> ExitCode {
    let Ok(object) = response.as_object() else {
        return ExitCode::from(70);
    };
    if let Some(result) = object.get("result") {
        println!("{}", result.to_json());
        return ExitCode::SUCCESS;
    }
    let error = object.get("error").and_then(|error| error.as_object().ok());
    let message = error
        .and_then(|error| error.get("message"))
        .and_then(|message| String::decode(message).ok());
    let data = error
        .and_then(|error| error.get("data"))
        .and_then(|data| data.as_object().ok());
    let kind = data
        .and_then(|data| data.get("kind"))
        .and_then(|kind| String::decode(kind).ok());
    let current = data
        .and_then(|data| data.get("current_rev"))
        .map(Value::to_json);
    eprint!(
        "{} ({})",
        message.unwrap_or_default(),
        iso(kind.unwrap_or_default())
    );
    if let Some(current) = current {
        eprint!(" הגרסה הנוכחית: {}.", iso(current));
    }
    eprintln!();
    ExitCode::from(1)
}

fn absolute_path(path: &str) -> io::Result<PathBuf> {
    let path = PathBuf::from(path);
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(env::current_dir()?.join(path))
    }
}

fn export_command(root: &Path, action: &str, mut rest: Vec<String>) -> ExitCode {
    match action {
        "create" => {
            let Some(out) = take_option(&mut rest, "--out") else {
                return usage();
            };
            if !rest.is_empty() || out.is_empty() {
                return usage();
            }
            let Ok(out) = absolute_path(&out) else {
                eprintln!("לא ניתן לקבוע את תיקיית הגיבוי. הנתונים נשמרו. בדקו את הנתיב ונסו שוב.");
                return ExitCode::from(1);
            };
            let mut client = match connect(root) {
                Ok(client) => client,
                Err(code) => return code,
            };
            let Ok(op_id) = knoblerd::random_id() else {
                return ExitCode::from(71);
            };
            let mut params = knoblerd::params(&op_id, "local", 0);
            let mut payload = knobler_proto::Object::new();
            payload.insert(
                "out".into(),
                Value::String(out.to_string_lossy().into_owned()),
            );
            params.insert("payload".into(), Value::Object(payload));
            match client.call("export.create", params, |_| {}) {
                Ok(response) => report(&response),
                Err(error) => lost(error),
            }
        }
        "restore" => {
            let Some(from) = take_option(&mut rest, "--from") else {
                return usage();
            };
            if !rest.is_empty() || from.is_empty() {
                return usage();
            }
            restore_export(Path::new(&from), root)
        }
        _ => usage(),
    }
}

fn restore_export(from: &Path, root: &Path) -> ExitCode {
    // Stage alongside the destination, so verification finishes before publication.
    // Reject symlinks and anything already present in the data root.
    match fs::symlink_metadata(root) {
        Ok(meta)
            if meta.is_dir()
                && fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_none()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => {
            eprintln!(
                "תיקיית הנתונים אינה ריקה או אינה תיקייה מתאימה. הנתונים הקיימים נשמרו. בחרו תיקייה חדשה או ריקה ונסו שוב."
            );
            return ExitCode::from(1);
        }
    }
    let Some(parent) = root.parent() else {
        return usage();
    };
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let staged = tempfile::tempdir_in(parent)?;
        drop(knobler_store::Store::restore(
            from,
            &staged.path().join("store"),
        )?);
        // knoblerd refuses a data root that is not private, and the journal holds the owner's history.
        make_private(staged.path())?;
        fs::rename(staged.path(), root)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            println!(
                "הגיבוי שוחזר לתיקיית נתונים חדשה. יש להתאים מחדש את המכשירים לפי הרשימה בגיבוי."
            );
            ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!(
                "השחזור נכשל: הגיבוי פגום, שונה או אינו נגיש, או שתיקיית היעד אינה זמינה. הנתונים הקיימים נשמרו. בדקו את הגיבוי ובחרו תיקייה ריקה ונסו שוב."
            );
            ExitCode::from(1)
        }
    }
}

/// Directories 0700 and files 0600, recursively; symlinks are refused.
fn make_private(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "symlink in restored data",
        ));
    }
    if meta.is_dir() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        for entry in fs::read_dir(path)? {
            make_private(&entry?.path())?;
        }
    } else {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn kcp(root: &Path, family: &str, action: &str, mut rest: Vec<String>) -> ExitCode {
    let method = format!("{family}.{}", action.replace('-', "."));
    let known = matches!(family, "project" | "conversation" | "step" | "export")
        && action
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
        && action
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        || matches!(
            (family, action),
            ("plan", "propose" | "approve" | "reject" | "revise")
                | ("run", "start" | "stop" | "resume" | "rewind" | "fork")
                | ("approval", "answer")
                | (
                    "device",
                    "pair" | "revoke" | "list" | "grant" | "grant-revoke"
                )
        );
    if !known {
        return usage();
    }
    let Some(project) = take_option(&mut rest, "--project") else {
        return usage();
    };
    let rev = match take_option(&mut rest, "--rev").map(|rev| rev.parse::<u64>()) {
        None => 0,
        Some(Ok(rev)) => rev,
        Some(Err(_)) => return usage(),
    };
    let op_id = match take_option(&mut rest, "--op-id") {
        Some(op_id) => op_id,
        None => match knoblerd::random_id() {
            Ok(op_id) => op_id,
            Err(_) => return ExitCode::from(71),
        },
    };
    let mut params = knoblerd::params(&op_id, &project, rev);
    if let Some(step) = take_option(&mut rest, "--step") {
        params.insert("step".into(), Value::String(step));
    }
    for name in ["changes", "payload"] {
        if let Some(json) = take_option(&mut rest, &format!("--{name}")) {
            match Value::parse(&json) {
                Ok(value @ Value::Object(_)) => {
                    params.insert(name.into(), value);
                }
                _ => {
                    eprintln!(
                        "הערך של {} חייב להיות אובייקט JSON. דבר לא השתנה.",
                        iso(format!("--{name}"))
                    );
                    return ExitCode::from(64);
                }
            }
        }
    }
    // Sugar over --payload: --repo DIR, --name N, --text HEBREW, --plan ID, --digest D.
    let mut sugar = Vec::new();
    for (flag, key) in [
        ("--repo", "root"),
        ("--name", "name"),
        ("--text", "text"),
        ("--plan", "plan_id"),
        ("--digest", "digest"),
        ("--device", "device_id"),
        ("--device-public", "device_public"),
        ("--pty", "pty_id"),
    ] {
        if let Some(value) = take_option(&mut rest, flag) {
            sugar.push((key, value));
        }
    }
    let seconds = match take_option(&mut rest, "--seconds").map(|n| n.parse::<u64>()) {
        None => None,
        Some(Ok(n)) => Some(n),
        Some(Err(_)) => return usage(),
    };
    if !sugar.is_empty() || seconds.is_some() {
        let mut payload = match params.remove("payload") {
            Some(Value::Object(object)) => object,
            _ => knobler_proto::Object::new(),
        };
        for (key, value) in sugar {
            payload.insert(key.into(), Value::String(value));
        }
        if let Some(n) = seconds {
            payload.insert("seconds".into(), Value::Number(n.to_string()));
        }
        params.insert("payload".into(), Value::Object(payload));
    }
    if !rest.is_empty() {
        return usage();
    }
    let mut client = match connect(root) {
        Ok(client) => client,
        Err(code) => return code,
    };
    match client.call(&method, params, |_| {}) {
        Ok(response) => {
            let code = report(&response);
            // The owner reads the exact plan revision, in Hebrew, as plain text.
            if let Some(Value::String(text)) = response
                .as_object()
                .ok()
                .and_then(|object| object.get("result"))
                .and_then(|result| result.as_object().ok())
                .and_then(|result| result.get("presentation"))
            {
                println!("\n{text}");
            }
            code
        }
        Err(error) => lost(error),
    }
}

fn lost(error: io::Error) -> ExitCode {
    eprintln!(
        "החיבור לשירות נקטע ({error}). ייתכן שהפקודה בוצעה. הריצו אותה שוב עם אותו {} כדי לקבל את התוצאה הראשונה בלי השפעה כפולה.",
        iso("--op-id")
    );
    ExitCode::from(74)
}

fn local(root: &Path, method: &str, project: &str) -> Result<Value, ExitCode> {
    let mut client = connect(root)?;
    let op_id = knoblerd::random_id().map_err(|_| ExitCode::from(71))?;
    client
        .call(method, knoblerd::params(&op_id, project, 0), |_| {})
        .map_err(lost)
}

fn adapter_command(root: &Path, action: &str, mut rest: Vec<String>) -> ExitCode {
    let method = match action {
        "list" if rest.is_empty() => "local.adapter.options",
        "select" => "local.adapter.select",
        _ => return usage(),
    };
    let mut payload = knobler_proto::Object::new();
    if action == "select" {
        let Some(adapter) = take_option(&mut rest, "--adapter") else {
            return usage();
        };
        payload.insert("adapter".into(), adapter.encode());
        if let Some(model) = take_option(&mut rest, "--model") {
            payload.insert("model".into(), model.encode());
        }
    }
    if !rest.is_empty() {
        return usage();
    }
    let mut client = match connect(root) {
        Ok(client) => client,
        Err(code) => return code,
    };
    let Ok(op_id) = knoblerd::random_id() else {
        return ExitCode::from(71);
    };
    let mut params = knoblerd::params(&op_id, "local", 0);
    if action == "select" {
        params.insert("payload".into(), Value::Object(payload));
    }
    let response = match client.call(method, params, |_| {}) {
        Ok(response) => response,
        Err(error) => return lost(error),
    };
    if let Some(Value::Array(adapters)) = field(&response, "adapters") {
        for adapter in adapters {
            let Ok(object) = adapter.as_object() else {
                continue;
            };
            let id = object
                .get("id")
                .and_then(|value| String::decode(value).ok())
                .unwrap_or_default();
            let state = object
                .get("state")
                .and_then(|value| String::decode(value).ok())
                .unwrap_or_default();
            let eligible = object.get("eligible") == Some(&Value::Bool(true));
            println!(
                "{} {} — {}",
                if eligible { "✓" } else { "!" },
                iso(id),
                iso(state)
            );
        }
        return ExitCode::SUCCESS;
    }
    if action == "select"
        && let Some(adapter) =
            field(&response, "adapter").and_then(|value| String::decode(value).ok())
    {
        let model = field(&response, "model")
            .and_then(|value| String::decode(value).ok())
            .unwrap_or_else(|| "default".into());
        println!("הבחירה נשמרה: {} / {}.", iso(adapter), iso(model));
        return ExitCode::SUCCESS;
    }
    report(&response)
}

fn field<'a>(response: &'a Value, name: &str) -> Option<&'a Value> {
    response
        .as_object()
        .ok()?
        .get("result")?
        .as_object()
        .ok()?
        .get(name)
}

fn web(root: &Path, project: &str) -> ExitCode {
    let response = match local(root, "local.web_session", project) {
        Ok(response) => response,
        Err(code) => return code,
    };
    let origin = field(&response, "origin").and_then(|value| String::decode(value).ok());
    let token = field(&response, "token").and_then(|value| String::decode(value).ok());
    match (origin, token) {
        (Some(origin), Some(token)) => {
            println!("{origin}/?token={token}");
            ExitCode::SUCCESS
        }
        _ => report(&response),
    }
}

fn events(root: &Path, project: &str, from: Option<&str>, follow: bool) -> ExitCode {
    let Ok(from) = from.unwrap_or("0").parse::<u64>() else {
        return usage();
    };
    let mut client = match connect(root) {
        Ok(client) => client,
        Err(code) => return code,
    };
    let Ok(op_id) = knoblerd::random_id() else {
        return ExitCode::from(71);
    };
    let mut params = knoblerd::params(&op_id, project, 0);
    params.insert("from_seq".into(), from.encode());
    let response = match client.call("events.subscribe", params, |_| {}) {
        Ok(response) => response,
        Err(error) => return lost(error),
    };
    if response
        .as_object()
        .is_ok_and(|object| object.contains_key("error"))
    {
        return report(&response);
    }
    // Replay arrives at once; without --follow stop after a short quiet period.
    let _ = client.set_read_timeout(if follow {
        None
    } else {
        Some(Duration::from_millis(300))
    });
    loop {
        match client.recv() {
            Ok(Some(event)) => println!("{}", event.to_json()),
            Ok(None) => return ExitCode::SUCCESS,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return ExitCode::SUCCESS;
            }
            Err(error) => return lost(error),
        }
    }
}

fn daemon_binary() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("knoblerd")))
        .filter(|path| path.exists())
        .unwrap_or_else(|| PathBuf::from("knoblerd"))
}

/// Reads every `--lan ADDR:PORT`, refusing anything the daemon would refuse at start:
/// not an approved local-network address, or no fixed port (a LaunchAgent restarts the
/// daemon, so a random port would strand the paired phone). For `install` the address
/// must also belong to an interface of this Mac right now.
fn lan_options(rest: &mut Vec<String>, install: bool) -> Result<Vec<knoblerd::LanSpec>, ExitCode> {
    let mut lan: Vec<knoblerd::LanSpec> = Vec::new();
    while let Some(text) = take_option(rest, "--lan") {
        let Ok(spec) = text.parse::<knoblerd::LanSpec>() else {
            eprintln!(
                "הערך של {} חייב להיות כתובת ופתחה או ממשק ופתחה, לדוגמה {} או {}. דבר לא השתנה.",
                iso("--lan"),
                iso("192.168.1.20:47834"),
                iso("en0:47834")
            );
            return Err(ExitCode::from(64));
        };
        if !spec.approved() || spec.port() == 0 {
            eprintln!(
                "הכתובת {} אינה ברשת מקומית מאושרת (פרטית, מקומית או link-local) עם פתחה קבועה. דבר לא השתנה.",
                iso(&spec)
            );
            return Err(ExitCode::from(77));
        }
        if install && !knoblerd::interfaces().is_some_and(|list| spec.resolve(&list).is_some()) {
            eprintln!(
                "{} אינו שייך לאף ממשק רשת ב־Mac הזה כעת, או שאין לו כתובת מקומית מאושרת. חברו את ה־Mac לרשת ובחרו את הממשק או הכתובת. דבר לא השתנה.",
                iso(&spec)
            );
            return Err(ExitCode::from(77));
        }
        if !lan.contains(&spec) {
            lan.push(spec);
        }
    }
    if !rest.is_empty() {
        return Err(usage());
    }
    Ok(lan)
}

fn launchctl() -> PathBuf {
    env::var_os("KNOBLER_LAUNCHCTL")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/bin/launchctl"))
}

/// Replace the loaded agent with the one on disk. `bootstrap` alone fails when the
/// label is already loaded, so unload first, and make sure no hand-started daemon
/// still holds the data-root lock (the agent's daemon would exit with code 75).
fn reload_agent(root: &Path, domain: &str, path: &Path) -> bool {
    let label = format!("{domain}/{}", knoblerd::SERVICE_LABEL);
    let _ = Process::new(launchctl())
        .arg("bootout")
        .arg(&label)
        .status();
    if Client::connect(root).is_ok() {
        let _ = local(root, "local.shutdown", "local");
    }
    for _ in 0..50 {
        if Client::connect(root).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for _ in 0..10 {
        let status = Process::new(launchctl())
            .arg("bootstrap")
            .arg(domain)
            .arg(path)
            .status();
        if status.is_ok_and(|status| status.success()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

fn service(root: &Path, action: &str, mut rest: Vec<String>) -> ExitCode {
    let mut port = knoblerd::DEFAULT_PORT;
    if matches!(action, "plist" | "install")
        && let Some(text) = take_option(&mut rest, "--port")
    {
        match text.parse::<u16>() {
            Ok(value) if value != 0 => port = value,
            _ => return usage(),
        }
    }
    let lan = if matches!(action, "plist" | "install") {
        match lan_options(&mut rest, action == "install") {
            Ok(lan) => lan,
            Err(code) => return code,
        }
    } else {
        Vec::new()
    };
    if !rest.is_empty() {
        return usage();
    }
    match action {
        "status" => match local(root, "local.doctor", "local") {
            Ok(response) => {
                let pid = field(&response, "pid")
                    .map(Value::to_json)
                    .unwrap_or_default();
                let origin = field(&response, "origin")
                    .and_then(|value| String::decode(value).ok())
                    .unwrap_or_default();
                println!(
                    "השירות פועל: תהליך {}, שער מקומי {}.",
                    iso(pid),
                    iso(origin)
                );
                ExitCode::SUCCESS
            }
            Err(code) => code,
        },
        "stop" => match local(root, "local.shutdown", "local") {
            Ok(_) => {
                println!("השירות נעצר. הנתונים שמורים במאגר.");
                ExitCode::SUCCESS
            }
            Err(code) => code,
        },
        "start" => {
            if Client::connect(root).is_ok() {
                println!("השירות כבר פועל. לא הופעל מופע שני.");
                return ExitCode::SUCCESS;
            }
            let log = fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(root)
                .and_then(|_| {
                    fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .mode(0o600)
                        .open(root.join("daemon.log"))
                });
            let mut child = match Process::new(daemon_binary())
                .arg("--root")
                .arg(root)
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(log.map(Stdio::from).unwrap_or_else(|_| Stdio::null()))
                .spawn()
            {
                Ok(child) => child,
                Err(error) => {
                    eprintln!(
                        "לא ניתן להפעיל את {}: {error}. הנתונים לא שונו.",
                        iso("knoblerd")
                    );
                    return ExitCode::from(69);
                }
            };
            let mut ready = String::new();
            let stdout = child.stdout.take().map(BufReader::new);
            if let Some(mut stdout) = stdout {
                let _ = stdout.read_line(&mut ready);
            }
            if ready.trim().is_empty() {
                let status = child.wait().ok().and_then(|status| status.code());
                eprintln!(
                    "השירות לא עלה (קוד {}). הנתונים לא שונו. פרטים ב־{} ובפקודה {}.",
                    iso(status.map_or("?".into(), |code| code.to_string())),
                    iso(root.join("daemon.log").display()),
                    iso("kn doctor")
                );
                return ExitCode::from(69);
            }
            println!("{}", ready.trim());
            ExitCode::SUCCESS
        }
        "uninstall" => {
            // Unload the agent and remove its plist; the data root is the owner's and stays.
            let Some(home) = env::var_os("HOME") else {
                return ExitCode::from(78);
            };
            let path = PathBuf::from(home)
                .join("Library/LaunchAgents")
                .join(format!("{}.plist", knoblerd::SERVICE_LABEL));
            let label = format!("gui/{}/{}", knoblerd::user_id(), knoblerd::SERVICE_LABEL);
            let _ = Process::new(launchctl())
                .arg("bootout")
                .arg(&label)
                .status();
            if Client::connect(root).is_ok() {
                let _ = local(root, "local.shutdown", "local");
            }
            for _ in 0..50 {
                if Client::connect(root).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if Client::connect(root).is_ok() {
                eprintln!(
                    "השירות עדיין פועל. נסו {} ואז הריצו שוב.",
                    iso(format!("launchctl bootout {label}"))
                );
                return ExitCode::from(1);
            }
            match fs::remove_file(&path) {
                Ok(()) => println!(
                    "השירות הוסר ({} נמחק). הנתונים נשמרו ב־{}.",
                    iso(path.display()),
                    iso(root.display())
                ),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => println!(
                    "לא היה LaunchAgent מותקן. השירות אינו פועל, והנתונים ב־{} לא שונו.",
                    iso(root.display())
                ),
                Err(error) => {
                    eprintln!("לא ניתן למחוק את {}: {error}.", iso(path.display()));
                    return ExitCode::from(73);
                }
            }
            ExitCode::SUCCESS
        }
        "plist" | "install" => {
            // The owner's toolchain (node, cargo) lives outside launchd's minimal PATH.
            let login = knoblerd::login_shell_path();
            let plist =
                knoblerd::launch_agent_plist(&daemon_binary(), root, port, &lan, login.as_deref());
            if action == "plist" {
                print!("{plist}");
                return ExitCode::SUCCESS;
            }
            let Some(home) = env::var_os("HOME") else {
                return ExitCode::from(78);
            };
            let path = PathBuf::from(home)
                .join("Library/LaunchAgents")
                .join(format!("{}.plist", knoblerd::SERVICE_LABEL));
            if let Err(error) = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|_| fs::write(&path, plist))
            {
                eprintln!(
                    "לא ניתן לכתוב את {}: {error}. דבר לא השתנה.",
                    iso(path.display())
                );
                return ExitCode::from(73);
            }
            let domain = format!("gui/{}", knoblerd::user_id());
            if !reload_agent(root, &domain, &path) {
                eprintln!(
                    "הקובץ נכתב ל־{} אך הטעינה נכשלה. נסו {} ואז התקינו שוב.",
                    iso(path.display()),
                    iso(format!(
                        "launchctl bootout {domain}/{}",
                        knoblerd::SERVICE_LABEL
                    ))
                );
                return ExitCode::from(1);
            }
            println!("ה־LaunchAgent הותקן ונטען: {}.", iso(path.display()));
            // The agent is up once the daemon answers; show what it listens on.
            let mut up = None;
            for _ in 0..100 {
                let asked = Client::connect(root).and_then(|mut client| {
                    client.call(
                        "local.doctor",
                        knoblerd::params("install", "local", 0),
                        |_| {},
                    )
                });
                if let Ok(response) = asked {
                    up = Some(response);
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let Some(response) = up else {
                eprintln!(
                    "השירות לא ענה תוך עשר שניות. בדקו את {} ואת {}.",
                    iso(root.join("daemon.log").display()),
                    iso("kn doctor")
                );
                return ExitCode::from(69);
            };
            for line in lan_lines(&response) {
                println!(
                    "{} {}",
                    if line.ok == Some(true) { "✓" } else { "!" },
                    line.text
                );
            }
            ExitCode::SUCCESS
        }
        _ => usage(),
    }
}

/// The phone listener as `local.doctor` reports it: one line per configured address.
fn lan_lines(response: &Value) -> Vec<Line> {
    let area = "האזנה לטלפון";
    let entries = match field(response, "lan") {
        Some(Value::Array(entries)) if !entries.is_empty() => entries,
        _ => {
            return vec![Line {
                ok: Some(true),
                area,
                text: format!(
                    "כבויה. דבר לא מאזין מחוץ ללולאה המקומית (127.0.0.1). להפעלה: {}.",
                    iso("kn service install --lan ADDR:PORT")
                ),
            }];
        }
    };
    entries
        .iter()
        .filter_map(|entry| entry.as_object().ok())
        .map(|entry| {
            let address = entry
                .get("address")
                .and_then(|value| String::decode(value).ok())
                .unwrap_or_default();
            let interface = entry
                .get("interface")
                .and_then(|value| String::decode(value).ok());
            let listening = entry.get("listening") == Some(&Value::Bool(true));
            let approved = entry.get("approved") == Some(&Value::Bool(true));
            let (ok, text) = match (listening && approved, interface) {
                (true, Some(interface)) => (
                    Some(true),
                    format!(
                        "מאזין ב־{} בממשק {} (רשת מקומית מאושרת).",
                        iso(address),
                        iso(interface)
                    ),
                ),
                (true, None) => (
                    Some(true),
                    format!("מאזין ב־{} (רשת מקומית מאושרת).", iso(address)),
                ),
                _ => (
                    Some(false),
                    format!(
                        "ההאזנה {} מוגדרת אך אינה פעילה (הכתובת אינה קיימת כעת באף ממשק), ולכן הטלפון לא יתחבר. הצעד הבא: חברו את ה־Mac לרשת, או התקינו מחדש עם שם ממשק שעוקב אחרי הכתובת: {}.",
                        iso(address),
                        iso("kn service install --lan en0:PORT")
                    ),
                ),
            };
            Line { ok, area, text }
        })
        .collect()
}

struct Line {
    ok: Option<bool>,
    area: &'static str,
    text: String,
}

fn doctor(root: &Path) -> ExitCode {
    let mut lines = Vec::new();
    let root_ok = knoblerd::check_root(root);
    lines.push(match &root_ok {
        Ok(()) => Line {
            ok: Some(true),
            area: "תיקיית הנתונים",
            text: format!("{} פרטית (0700).", iso(root.display())),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Line {
            ok: Some(false),
            area: "תיקיית הנתונים",
            text: format!(
                "{} לא קיימת. הצעד הבא: {}.",
                iso(root.display()),
                iso("kn service start")
            ),
        },
        Err(_) => Line {
            ok: Some(false),
            area: "תיקיית הנתונים",
            text: format!(
                "{} אינה פרטית למשתמש. הצעד הבא: {}.",
                iso(root.display()),
                iso(format!("chmod 700 {}", root.display()))
            ),
        },
    });

    let socket = knoblerd::socket_path(root);
    let socket_ok = knoblerd::check_socket(root);
    lines.push(match &socket_ok {
        Ok(()) => Line { ok: Some(true), area: "שקע (socket)", text: format!("{} בהרשאות 0600.", iso(socket.display())) },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Line {
            ok: Some(false),
            area: "שקע (socket)",
            text: format!("{} לא קיים, כנראה שהשירות לא פועל. הצעד הבא: {}.", iso(socket.display()), iso("kn service start")),
        },
        Err(_) => Line {
            ok: Some(false),
            area: "שקע (socket)",
            text: format!(
                "{} אינו פרטי (נדרשים בעלים נוכחי והרשאות 0600) ולכן החיבור נחסם. הצעד הבא: {} ואז {}.",
                iso(socket.display()),
                iso("kn service stop"),
                iso("kn service start")
            ),
        },
    });

    let mut service = None;
    if socket_ok.is_ok() {
        service = Client::connect(root)
            .and_then(|mut client| {
                client.call(
                    "local.doctor",
                    knoblerd::params("doctor", "local", 0),
                    |_| {},
                )
            })
            .ok();
    }
    match &service {
        Some(response) => {
            let pid = field(response, "pid")
                .map(Value::to_json)
                .unwrap_or_default();
            lines.push(Line {
                ok: Some(true),
                area: "שירות (knoblerd)",
                text: format!("פועל, תהליך {}.", iso(pid)),
            });
        }
        None if socket_ok.is_ok()
            || matches!(&socket_ok, Err(error) if error.kind() == io::ErrorKind::NotFound) =>
        {
            lines.push(Line {
                ok: Some(false),
                area: "שירות (knoblerd)",
                text: format!(
                    "אינו עונה. הנתונים שמורים במאגר. הצעד הבא: {}.",
                    iso("kn service start")
                ),
            });
        }
        None => lines.push(Line {
            ok: None,
            area: "שירות (knoblerd)",
            text: "לא נבדק, כי השקע אינו בטוח. תקנו קודם את השקע.".into(),
        }),
    }

    // Step and gate commands run with this PATH; launchd's own has no node or cargo.
    if let Some(home) = env::var_os("HOME") {
        let plist = PathBuf::from(home)
            .join("Library/LaunchAgents")
            .join(format!("{}.plist", knoblerd::SERVICE_LABEL));
        if let Ok(text) = fs::read_to_string(&plist) {
            lines.push(match knoblerd::plist_path_value(&text) {
                Some(path) => Line {
                    ok: Some(true),
                    area: "סביבת כלים (PATH)",
                    text: format!("פקודות הבדיקה והצעדים רצות עם {}.", iso(path)),
                },
                None => Line {
                    ok: None,
                    area: "סביבת כלים (PATH)",
                    text: format!(
                        "ה־LaunchAgent לא מעביר PATH של המשתמש, ולכן כלים כמו npm או cargo לא יימצאו. הצעד הבא: {}.",
                        iso("kn service install")
                    ),
                },
            });
        }
    }

    match &service {
        Some(response) => {
            let store_ok = field(response, "store_ok") == Some(&Value::Bool(true));
            let detail = field(response, "store_detail")
                .and_then(|value| String::decode(value).ok())
                .unwrap_or_default();
            lines.push(if store_ok {
                Line { ok: Some(true), area: "שלמות המאגר", text: "שרשרת הגיבוב של היומן (journal) תקינה.".into() }
            } else {
                Line {
                    ok: Some(false),
                    area: "שלמות המאגר",
                    text: format!(
                        "בדיקת היומן (journal) נכשלה: {}. אל תמחקו קבצים; הנתונים נשארו במקומם. הצעד הבא: עצרו את השירות, גבו את {} ושחזרו מגיבוי תקין.",
                        iso(detail),
                        iso(knoblerd::store_path(root).display())
                    ),
                }
            });
            let adapter = field(response, "adapter")
                .and_then(|value| String::decode(value).ok())
                .unwrap_or_default();
            let adapter_ok = field(response, "adapter_ok");
            let detail = field(response, "adapter_detail")
                .and_then(|value| String::decode(value).ok())
                .unwrap_or_default();
            lines.push(match adapter_ok {
                None => Line {
                    ok: None,
                    area: "מתאם (adapter)",
                    text: if field(response, "adapters").is_some_and(
                        |value| matches!(value, Value::Array(adapters) if !adapters.is_empty()),
                    ) {
                        "מצב המתאמים מה־manifests מוצג בהמשך.".into()
                    } else {
                        format!("לא הוגדר מתאם. הצעד הבא: הפעילו את השירות עם {} לבדיקה, או חברו מתאם כשיהיה זמין.", iso("--adapter sim:success"))
                    },
                },
                Some(Value::Bool(true)) => Line { ok: Some(true), area: "מתאם (adapter)", text: format!("{} תקין.", iso(adapter)) },
                Some(_) => Line {
                    ok: Some(false),
                    area: "מתאם (adapter)",
                    text: format!(
                        "{} אינו תקין ({}). לא נשלחה עבודה חדשה. הצעד הבא: בדקו את המתאם והפעילו מחדש עם {}.",
                        iso(adapter),
                        iso(detail),
                        iso("kn service stop && kn service start")
                    ),
                },
            });
            lines.extend(lan_lines(response));
            if let Some(Value::Array(adapters)) = field(response, "adapters") {
                let mut any_eligible = false;
                for adapter in adapters {
                    let Ok(object) = adapter.as_object() else {
                        continue;
                    };
                    let id = object
                        .get("id")
                        .and_then(|value| String::decode(value).ok())
                        .unwrap_or_default();
                    let state = object
                        .get("state")
                        .and_then(|value| String::decode(value).ok())
                        .unwrap_or_else(|| "לא ידוע".into());
                    let eligible = object.get("eligible") == Some(&Value::Bool(true));
                    let detail = object
                        .get("detail")
                        .and_then(|value| String::decode(value).ok())
                        .unwrap_or_default();
                    let version = object
                        .get("version")
                        .and_then(|value| String::decode(value).ok())
                        .unwrap_or_default();
                    let path = object
                        .get("path")
                        .and_then(|value| String::decode(value).ok())
                        .map(|path| format!(" נתיב: {}.", iso(path)))
                        .unwrap_or_default();
                    any_eligible |= eligible;
                    // Installed but unusable (server down, broken binary) is a fault. An
                    // adapter whose binary is not installed at all is optional information:
                    // only the selected one matters (its line follows), and having none.
                    let installed = object.get("path").is_some();
                    lines.push(Line {
                        ok: if eligible {
                            Some(true)
                        } else if state == "unavailable" && installed {
                            Some(false)
                        } else {
                            None
                        },
                        area: "מתאם (adapter)",
                        text: if eligible {
                            format!(
                                "{} כשיר לבחירה ({}); ההתחברות תיבדק בעת הפעלת הפעלה.{path}",
                                iso(id),
                                iso(version)
                            )
                        } else {
                            format!(
                                "{} אינו מוצע לבחירה; מצב {} {} {}.{path}",
                                iso(id),
                                iso(state),
                                iso(version),
                                iso(detail)
                            )
                        },
                    });
                }
                if !any_eligible {
                    lines.push(Line {
                        ok: Some(false),
                        area: "מתאם (adapter)",
                        text: format!(
                            "אין מתאם כשיר לבחירה, ולכן לא ניתן להריץ צעדים. הצעד הבא: התקינו את {} עם מודל מקומי ובדקו שוב עם {}.",
                            iso("ollama"),
                            iso("kn adapter list")
                        ),
                    });
                }
            }
            if let Some(adapter) =
                field(response, "selected_adapter").and_then(|value| String::decode(value).ok())
            {
                let model = field(response, "selected_model")
                    .and_then(|value| String::decode(value).ok())
                    .unwrap_or_else(|| "default".into());
                let eligible = field(response, "selected_eligible") != Some(&Value::Bool(false));
                let note = if eligible {
                    ""
                } else {
                    " המתאם שנבחר אינו כשיר כעת ולא תישלח אליו עבודה. בחרו מתאם אחר."
                };
                lines.push(Line {
                    ok: Some(eligible),
                    area: "בחירת מודל",
                    text: format!("{} / {}.{note}", iso(adapter), iso(model)),
                });
            }
        }
        None => {
            for area in ["שלמות המאגר", "מתאם (adapter)", "האזנה לטלפון"] {
                lines.push(Line {
                    ok: None,
                    area,
                    text: "לא נבדק, כי השירות אינו זמין.".into(),
                });
            }
        }
    }

    let failed = lines.iter().any(|line| line.ok == Some(false));
    for line in &lines {
        let mark = match line.ok {
            Some(true) => "✓",
            Some(false) => "✗",
            None => "!",
        };
        println!("{mark} {}: {}", line.area, line.text);
    }
    println!(
        "{}",
        if failed {
            "נמצאו תקלות. בצעו את הצעד הבא שליד כל תקלה."
        } else {
            "כל הבדיקות עברו."
        }
    );
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

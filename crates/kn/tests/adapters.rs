//! T110: adapter follow-ups, end to end through a real daemon whose `ollama` is a script found on
//! its `PATH`: an uninstalled model is refused, an unreachable server is not eligible, and the
//! resolved absolute path is shown by `kn doctor`. Needs `knoblerd` built beside `kn`.

use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

const KN: &str = env!("CARGO_BIN_EXE_kn");
const LAUNCHD_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Setup {
    dir: tempfile::TempDir,
}

impl Setup {
    /// A fake `ollama` in `bin/`: its server is down while `down` exists.
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("kn-t110-")
            .tempdir_in("/tmp")
            .unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let script = bin.join("ollama");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nif [ -e '{down}' ]; then\n\
                 case \"$1\" in list) exit 1;; esac\n\
                 echo 'Warning: could not connect to a running Ollama instance'\n\
                 echo 'Warning: client version is 0.0.1'; exit 0; fi\n\
                 case \"$1\" in list) printf 'NAME ID\\ntiny:latest 1\\n';; \
                 *) echo 'ollama version is 0.0.1';; esac\n",
                down = dir.path().join("down").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("root")
    }

    fn fake(&self) -> PathBuf {
        self.dir.path().join("bin/ollama")
    }

    fn set_down(&self, down: bool) {
        let flag = self.dir.path().join("down");
        if down {
            fs::write(flag, "").unwrap();
        } else {
            let _ = fs::remove_file(flag);
        }
    }

    fn daemon(&self, path: &str) -> Daemon {
        let daemon = Path::new(KN).with_file_name("knoblerd");
        assert!(
            daemon.exists(),
            "build the daemon first: cargo build -p knoblerd"
        );
        let mut child = Command::new(daemon)
            .arg("--root")
            .arg(self.root())
            .args(["--port", "0"])
            .env("PATH", path)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert!(ready.contains("origin"), "{ready}");
        Daemon(child)
    }

    fn kn(&self, args: &[&str]) -> (i32, String, String) {
        let output = Command::new(KN)
            .arg("--root")
            .arg(self.root())
            .args(args)
            .output()
            .unwrap();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    fn path_with_fake(&self) -> String {
        format!("{}:{LAUNCHD_PATH}", self.fake().parent().unwrap().display())
    }
}

fn ollama_line(doctor: &str) -> &str {
    doctor
        .lines()
        .find(|line| line.contains("ollama") && line.contains("מתאם"))
        .expect(doctor)
}

#[test]
fn an_ollama_model_that_is_not_installed_is_refused_and_the_stored_choice_stays() {
    let setup = Setup::new();
    let _daemon = setup.daemon(&setup.path_with_fake());
    let (code, out, err) = setup.kn(&[
        "adapter",
        "select",
        "--adapter",
        "ollama",
        "--model",
        "tiny:latest",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let stored = fs::read_to_string(setup.root().join("adapter-selection")).unwrap();

    let (code, out, err) = setup.kn(&[
        "adapter",
        "select",
        "--adapter",
        "ollama",
        "--model",
        "missing:1b",
    ]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(err.contains("אינו מותקן"), "{err}");
    assert!(err.contains("ollama pull missing:1b"), "{err}");
    assert!(err.contains("invalid"), "{err}");
    assert_eq!(
        fs::read_to_string(setup.root().join("adapter-selection")).unwrap(),
        stored
    );
    assert!(stored.contains("tiny:latest"), "{stored}");
}

#[test]
fn doctor_marks_ollama_not_eligible_while_its_server_is_unreachable() {
    let setup = Setup::new();
    let _daemon = setup.daemon(&setup.path_with_fake());
    let (_, up, _) = setup.kn(&["doctor"]);
    assert!(ollama_line(&up).contains("כשיר לבחירה"), "{up}");

    setup.set_down(true);
    let (code, down, _) = setup.kn(&["doctor"]);
    let line = ollama_line(&down);
    assert!(line.starts_with("✗"), "{line}");
    assert!(line.contains("אינו מוצע לבחירה"), "{line}");
    assert_eq!(code, 1);
    // Not offered, and a selection is refused with the previous choice kept.
    let (_, listed, _) = setup.kn(&["adapter", "list"]);
    assert!(!listed.contains("ollama"), "{listed}");
    let (code, _, err) = setup.kn(&[
        "adapter",
        "select",
        "--adapter",
        "ollama",
        "--model",
        "tiny:latest",
    ]);
    assert_eq!(code, 1);
    assert!(err.contains("שרת המודלים המקומי אינו עונה"), "{err}");
    assert!(!setup.root().join("adapter-selection").exists());

    // The server comes back: eligible again without restarting the daemon.
    setup.set_down(false);
    let (_, back, _) = setup.kn(&["doctor"]);
    assert!(ollama_line(&back).contains("כשיר לבחירה"), "{back}");
}

#[test]
fn doctor_shows_the_resolved_absolute_path_of_the_adapter_binary() {
    let setup = Setup::new();
    let _daemon = setup.daemon(&setup.path_with_fake());
    let (_, doctor, _) = setup.kn(&["doctor"]);
    assert!(
        ollama_line(&doctor).contains(&setup.fake().display().to_string()),
        "{doctor}"
    );
}

/// The LaunchAgent's `PATH` is `/usr/bin:/bin:/usr/sbin:/sbin`. A Homebrew or `/usr/local`
/// install must still be found. Runs only where such an install exists.
#[test]
fn under_the_launchd_path_a_homebrew_install_is_found_without_a_shell() {
    let Some(installed) = ["/opt/homebrew/bin/ollama", "/usr/local/bin/ollama"]
        .into_iter()
        .find(|path| Path::new(path).exists())
    else {
        eprintln!("no ollama in /opt/homebrew/bin or /usr/local/bin: covered by the unit test");
        return;
    };
    let setup = Setup::new();
    let _daemon = setup.daemon(LAUNCHD_PATH);
    let (_, doctor, _) = setup.kn(&["doctor"]);
    let line = ollama_line(&doctor);
    assert!(line.contains(installed), "{line}");
    assert!(!line.contains("No such file"), "{line}");
}

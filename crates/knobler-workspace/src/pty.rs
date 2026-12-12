//! Daemon-owned pseudo-terminals. A session belongs to the manager, not to the
//! connection that started it, so it and its scrollback survive client close.
//!
//! Note: the child gets the slave as stdin/stdout/stderr in its own process
//! group. Becoming a session leader with a controlling terminal needs a
//! `pre_exec` hook, which this crate forbids (`unsafe_code = forbid`), so
//! shell job control is limited.

use std::{
    collections::{BTreeMap, VecDeque},
    fs::File,
    io::{Read, Write},
    os::{fd::OwnedFd, unix::process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use rustix::{
    fs::{Mode, OFlags},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::{Winsize, tcsetwinsize},
};

use crate::{Error, Result};

pub const SCROLLBACK: usize = 1 << 20;
pub const MAX_SESSIONS: usize = 32;

#[derive(Default)]
struct Scroll {
    data: VecDeque<u8>,
    /// Absolute offset of `data[0]`.
    base: u64,
    exit: Option<i32>,
}

struct Session {
    scroll: Arc<Mutex<Scroll>>,
    writer: Mutex<File>,
    master: OwnedFd,
    child: Arc<Mutex<Child>>,
    pid: u32,
    title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub id: String,
    pub title: String,
    pub pid: u32,
    pub exit: Option<i32>,
    /// Absolute offset one past the newest byte.
    pub end: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Chunk {
    pub text: String,
    /// Offset to pass as `from` next time.
    pub next: u64,
    /// Bytes before the retained window were dropped when `from` < `start`.
    pub start: u64,
    pub exit: Option<i32>,
}

/// Whether this process may allocate a pseudo-terminal at all (an OS sandbox can forbid it).
pub fn available() -> bool {
    let Ok(master) = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY) else {
        return false;
    };
    grantpt(&master).is_ok() && unlockpt(&master).is_ok() && ptsname(&master, Vec::new()).is_ok()
}

/// Test helper: true when PTY tests must be skipped. `KNOBLER_REQUIRE_PTY=1`
/// turns a skip into a failure so a reviewer cannot pass on a silent skip.
pub fn skip_tests() -> bool {
    if available() {
        return false;
    }
    assert!(
        std::env::var_os("KNOBLER_REQUIRE_PTY").is_none(),
        "KNOBLER_REQUIRE_PTY set but no pseudo-terminal can be allocated"
    );
    eprintln!("SKIPPED (unverified): this OS sandbox forbids pseudo-terminals");
    true
}

#[derive(Default)]
pub struct Manager {
    sessions: BTreeMap<String, Session>,
    counter: u64,
}

impl Manager {
    pub fn start(&mut self, cwd: &Path, argv: &[String], rows: u16, cols: u16) -> Result<String> {
        self.sweep();
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(Error::Invalid("too many terminals".into()));
        }
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let argv: Vec<String> = if argv.is_empty() {
            vec![shell]
        } else {
            argv.to_vec()
        };
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).map_err(errno)?;
        grantpt(&master).map_err(errno)?;
        unlockpt(&master).map_err(errno)?;
        let name = ptsname(&master, Vec::new()).map_err(errno)?;
        let name = name.to_string_lossy().into_owned();
        let slave =
            rustix::fs::open(&name, OFlags::RDWR | OFlags::NOCTTY, Mode::empty()).map_err(errno)?;
        let _ = tcsetwinsize(
            &master,
            Winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        );
        let mut command = Command::new(&argv[0]);
        command
            .args(&argv[1..])
            .current_dir(cwd)
            .env("TERM", "xterm-256color")
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave))
            .process_group(0);
        let child = command
            .spawn()
            .map_err(|e| Error::Unavailable(format!("cannot start {}: {e}", argv[0])))?;
        let pid = child.id();
        // `command` still owns slave copies; drop them so EOF reaches the reader.
        drop(command);
        let child = Arc::new(Mutex::new(child));
        let scroll = Arc::new(Mutex::new(Scroll::default()));
        let mut reader = File::from(master.try_clone()?);
        let writer = File::from(master.try_clone()?);
        {
            let scroll = scroll.clone();
            thread::spawn(move || {
                let mut buf = [0u8; 8192];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let mut s = scroll.lock().unwrap();
                    s.data.extend(&buf[..n]);
                    while s.data.len() > SCROLLBACK {
                        s.data.pop_front();
                        s.base += 1;
                    }
                }
            });
        }
        {
            let (scroll, child) = (scroll.clone(), child.clone());
            thread::spawn(move || {
                let code = loop {
                    if let Ok(Some(status)) = child.lock().unwrap().try_wait() {
                        use std::os::unix::process::ExitStatusExt;
                        break status
                            .code()
                            .or_else(|| status.signal().map(|s| 128 + s))
                            .unwrap_or(-1);
                    }
                    thread::sleep(Duration::from_millis(25));
                };
                // Let the reader drain output written just before exit.
                thread::sleep(Duration::from_millis(100));
                scroll.lock().unwrap().exit = Some(code);
            });
        }
        self.counter += 1;
        let id = format!("pty-{}", self.counter);
        self.sessions.insert(
            id.clone(),
            Session {
                scroll,
                writer: Mutex::new(writer),
                master,
                child,
                pid,
                title: argv.join(" "),
            },
        );
        Ok(id)
    }

    fn get(&self, id: &str) -> Result<&Session> {
        self.sessions
            .get(id)
            .ok_or_else(|| Error::NotFound(format!("no terminal {id}")))
    }

    /// Drops exited sessions beyond the limit pressure only: oldest exited first.
    fn sweep(&mut self) {
        if self.sessions.len() < MAX_SESSIONS {
            return;
        }
        let dead = self
            .sessions
            .iter()
            .find(|(_, s)| s.scroll.lock().unwrap().exit.is_some())
            .map(|(id, _)| id.clone());
        if let Some(id) = dead {
            self.sessions.remove(&id);
        }
    }

    pub fn write(&self, id: &str, data: &[u8]) -> Result<()> {
        let s = self.get(id)?;
        if s.scroll.lock().unwrap().exit.is_some() {
            return Err(Error::Invalid("terminal has exited".into()));
        }
        s.writer.lock().unwrap().write_all(data)?;
        Ok(())
    }

    pub fn resize(&self, id: &str, rows: u16, cols: u16) -> Result<()> {
        let s = self.get(id)?;
        tcsetwinsize(
            &s.master,
            Winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            },
        )
        .map_err(errno)
    }

    /// Reads scrollback from absolute offset `from`, at most `limit` bytes,
    /// cut at a UTF-8 boundary so no character is split between calls.
    pub fn read(&self, id: &str, from: u64, limit: usize) -> Result<Chunk> {
        let s = self.get(id)?;
        let scroll = s.scroll.lock().unwrap();
        let end = scroll.base + scroll.data.len() as u64;
        let from = from.clamp(scroll.base, end);
        let skip = (from - scroll.base) as usize;
        let mut bytes: Vec<u8> = scroll.data.iter().skip(skip).take(limit).copied().collect();
        let complete = skip + bytes.len() == scroll.data.len();
        if !(complete && scroll.exit.is_some()) {
            // Hold back an incomplete trailing sequence for the next read.
            let keep = incomplete_tail(&bytes);
            bytes.truncate(bytes.len() - keep);
        }
        Ok(Chunk {
            next: from + bytes.len() as u64,
            start: scroll.base,
            exit: scroll.exit,
            text: String::from_utf8_lossy(&bytes).into_owned(),
        })
    }

    pub fn list(&self) -> Vec<Info> {
        self.sessions
            .iter()
            .map(|(id, s)| {
                let scroll = s.scroll.lock().unwrap();
                Info {
                    id: id.clone(),
                    title: s.title.clone(),
                    pid: s.pid,
                    exit: scroll.exit,
                    end: scroll.base + scroll.data.len() as u64,
                }
            })
            .collect()
    }

    /// Terminates the process group and forgets the session.
    pub fn close(&mut self, id: &str) -> Result<()> {
        let s = self
            .sessions
            .remove(id)
            .ok_or_else(|| Error::NotFound(format!("no terminal {id}")))?;
        terminate(&s);
        Ok(())
    }
}

fn terminate(s: &Session) {
    if let Some(pid) = rustix::process::Pid::from_raw(s.pid as i32) {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::HUP);
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    let _ = s.child.lock().unwrap().wait();
}

impl Drop for Manager {
    fn drop(&mut self) {
        for s in self.sessions.values() {
            terminate(s);
        }
    }
}

fn errno(error: rustix::io::Errno) -> Error {
    Error::Unavailable(format!("terminal: {error}"))
}

/// Number of trailing bytes that begin a UTF-8 sequence not yet complete.
fn incomplete_tail(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let b = bytes[bytes.len() - back];
        if b & 0xC0 == 0x80 {
            continue; // continuation byte, keep looking for its lead
        }
        let need = match b {
            0xC0..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF7 => 4,
            _ => return 0,
        };
        return if need > back { back } else { 0 };
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(m: &Manager, id: &str, needle: &str) -> String {
        for _ in 0..200 {
            let chunk = m.read(id, 0, 1 << 20).unwrap();
            if chunk.text.contains(needle) {
                return chunk.text;
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("never saw {needle:?}");
    }

    fn wait_for_count(m: &Manager, id: &str, needle: &str, count: usize) {
        for _ in 0..200 {
            if m.read(id, 0, 1 << 20).unwrap().text.matches(needle).count() >= count {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("never saw {needle:?} {count} times");
    }

    #[test]
    fn runs_a_command_and_keeps_scrollback_after_exit() {
        if skip_tests() {
            return;
        }
        let mut m = Manager::default();
        let id = m
            .start(
                Path::new("/tmp"),
                &[
                    "/bin/sh".into(),
                    "-c".into(),
                    "echo hello-pty; exit 3".into(),
                ],
                24,
                80,
            )
            .unwrap();
        wait_for(&m, &id, "hello-pty");
        for _ in 0..100 {
            if m.list()[0].exit.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(m.list()[0].exit, Some(3));
        assert!(m.read(&id, 0, 1 << 20).unwrap().text.contains("hello-pty"));
        assert!(m.write(&id, b"x").is_err());
        m.close(&id).unwrap();
        assert!(m.read(&id, 0, 10).is_err());
    }

    #[test]
    fn interactive_input_resize_and_incremental_reads() {
        if skip_tests() {
            return;
        }
        let mut m = Manager::default();
        let id = m
            .start(Path::new("/tmp"), &["/bin/cat".into()], 24, 80)
            .unwrap();
        m.resize(&id, 40, 100).unwrap();
        m.write(&id, "שלום\n".as_bytes()).unwrap();
        // The terminal echoes the line and `cat` prints it again, possibly in separate reads and possibly
        // after a later echo. Wait for both copies before taking the offset, so the second read is all new.
        wait_for_count(&m, &id, "שלום", 2);
        let first = m.read(&id, 0, 1 << 20).unwrap();
        m.write(&id, b"two\n").unwrap();
        wait_for(&m, &id, "two");
        let second = m.read(&id, first.next, 1 << 20).unwrap();
        assert!(second.text.contains("two") && !second.text.contains("שלום"));
        m.close(&id).unwrap();
    }

    #[test]
    fn utf8_tail_is_held_back() {
        let bytes = "aש".as_bytes();
        assert_eq!(incomplete_tail(&bytes[..2]), 1);
        assert_eq!(incomplete_tail(bytes), 0);
    }
}

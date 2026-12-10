//! Egress allowlist proxy. The OS profile lets a sandboxed tree open TCP connections only to this proxy on
//! loopback; the proxy forwards `CONNECT host:port` (TLS) and absolute-form plain HTTP requests to hosts on
//! the allowlist and answers everything else with 403. Every decision is audited. Seatbelt cannot filter
//! by host name, which is why the name check lives here and the kernel check only pins the proxy port.

use crate::Destination;
use crate::audit::AuditLog;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

pub struct EgressProxy {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl EgressProxy {
    /// Bind 127.0.0.1 on an ephemeral port and serve until dropped.
    pub fn start(
        sandbox: &str,
        allow: Vec<Destination>,
        audit: AuditLog,
    ) -> std::io::Result<EgressProxy> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let sandbox = sandbox.to_string();
        let allow = Arc::new(allow);
        let handle = thread::spawn(move || {
            while !st.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((s, _)) => {
                        let (a, l, sb) = (allow.clone(), audit.clone(), sandbox.clone());
                        thread::spawn(move || {
                            let _ = handle_conn(s, &sb, &a, &l);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20))
                    }
                    Err(_) => thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        Ok(EgressProxy {
            port,
            stop,
            handle: Some(handle),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for EgressProxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

const MAX_LINE: u64 = 8 * 1024;
const MAX_HEADERS: usize = 64;
const MAX_HEADER_BYTES: usize = 32 * 1024;

/// Read one line of at most `MAX_LINE` bytes; `Ok(None)` when it is longer.
fn read_bounded_line<R: BufRead>(r: &mut R) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    r.by_ref().take(MAX_LINE + 1).read_until(b'\n', &mut buf)?;
    if buf.len() as u64 > MAX_LINE {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

/// Split `host:port` / `[v6]:port`. Userinfo (`@`), query, fragment, path and whitespace are refused.
fn split_authority(a: &str, default_port: u16) -> Option<(String, u16)> {
    if a.is_empty()
        || a.chars()
            .any(|c| c.is_whitespace() || c.is_control() || "@?#/\\".contains(c))
    {
        return None;
    }
    if let Some(rest) = a.strip_prefix('[') {
        let (h, tail) = rest.split_once(']')?;
        if h.is_empty() {
            return None;
        }
        let port = match tail.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if tail.is_empty() => default_port,
            None => return None,
        };
        return Some((h.to_string(), port));
    }
    match a.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && !h.contains(':') => Some((h.to_string(), p.parse().ok()?)),
        Some(_) => None,
        None => Some((a.to_string(), default_port)),
    }
}

fn handle_conn(
    client: TcpStream,
    sandbox: &str,
    allow: &[Destination],
    audit: &AuditLog,
) -> std::io::Result<()> {
    client.set_nonblocking(false)?;
    client.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut reader = BufReader::new(client.try_clone()?);
    let line = match read_bounded_line(&mut reader)? {
        Some(l) => l,
        None => return deny(client, sandbox, audit, "request line too long", 431),
    };
    let mut parts = line.split_whitespace();
    let (method, target) = match (parts.next(), parts.next()) {
        (Some(m), Some(t)) => (m.to_string(), t.to_string()),
        _ => return deny(client, sandbox, audit, "malformed request", 400),
    };
    // headers (kept for plain HTTP forwarding)
    let mut headers = Vec::new();
    let mut header_bytes = 0usize;
    loop {
        let h = match read_bounded_line(&mut reader)? {
            Some(h) => h,
            None => return deny(client, sandbox, audit, "header line too long", 431),
        };
        if h.is_empty() || h == "\r\n" || h == "\n" {
            break;
        }
        header_bytes += h.len();
        if headers.len() >= MAX_HEADERS || header_bytes > MAX_HEADER_BYTES {
            return deny(client, sandbox, audit, "request headers too large", 431);
        }
        headers.push(h);
    }
    let (host, port, path) = if method.eq_ignore_ascii_case("CONNECT") {
        match split_authority(&target, 443) {
            Some((h, p)) => (h, p, None),
            None => {
                return deny(
                    client,
                    sandbox,
                    audit,
                    &format!("bad CONNECT target {target}"),
                    400,
                );
            }
        }
    } else if let Some(rest) = target.strip_prefix("http://") {
        let (auth, path) = match rest.find(['/', '?', '#']) {
            Some(i) if rest[i..].starts_with('/') => (&rest[..i], rest[i..].to_string()),
            Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
            None => (rest, "/".to_string()),
        };
        match split_authority(auth, 80) {
            Some((h, p)) => (h, p, Some(path)),
            None => return deny(client, sandbox, audit, &format!("bad URL {target}"), 400),
        }
    } else {
        return deny(
            client,
            sandbox,
            audit,
            &format!("{method} {target}: not a proxy request"),
            400,
        );
    };
    let hostport = format!("{host}:{port}");
    if !allow.iter().any(|d| d.matches(&host, port)) {
        return deny(
            client,
            sandbox,
            audit,
            &format!("{method} {hostport} not on the egress allowlist"),
            403,
        );
    }
    let upstream = match (host.as_str(), port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
    {
        Some(addr) => match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
            Ok(s) => s,
            Err(e) => {
                return deny(
                    client,
                    sandbox,
                    audit,
                    &format!("{hostport} unreachable: {e}"),
                    502,
                );
            }
        },
        None => {
            return deny(
                client,
                sandbox,
                audit,
                &format!("{hostport} does not resolve"),
                502,
            );
        }
    };
    let _ = audit.append(sandbox, "egress", "allow", &format!("{method} {hostport}"));
    let mut client_w = client.try_clone()?;
    let mut up_w = upstream.try_clone()?;
    match path {
        None => client_w.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")?,
        Some(p) => {
            let version = parts.next().unwrap_or("HTTP/1.1");
            let mut req = format!("{method} {p} {version}\r\n");
            for h in &headers {
                if !h.to_ascii_lowercase().starts_with("proxy-") {
                    req.push_str(h);
                }
            }
            req.push_str("\r\n");
            up_w.write_all(req.as_bytes())?;
        }
    }
    // bytes already buffered from the client go upstream first
    let buffered = reader.buffer().to_vec();
    if !buffered.is_empty() {
        up_w.write_all(&buffered)?;
    }
    client.set_read_timeout(None)?;
    let mut up_r = upstream;
    let t = thread::spawn(move || {
        let _ = std::io::copy(&mut up_r, &mut client_w);
        let _ = client_w.shutdown(Shutdown::Write);
    });
    let mut client_r = reader.into_inner();
    let _ = copy_until_eof(&mut client_r, &mut up_w);
    let _ = up_w.shutdown(Shutdown::Write);
    let _ = t.join();
    Ok(())
}

fn copy_until_eof(r: &mut TcpStream, w: &mut TcpStream) -> std::io::Result<()> {
    let mut buf = [0u8; 16384];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        w.write_all(&buf[..n])?;
    }
}

fn deny(
    mut client: TcpStream,
    sandbox: &str,
    audit: &AuditLog,
    why: &str,
    code: u16,
) -> std::io::Result<()> {
    let _ = audit.append(sandbox, "egress", "deny", why);
    let reason = match code {
        403 => "Forbidden",
        502 => "Bad Gateway",
        431 => "Request Header Fields Too Large",
        _ => "Bad Request",
    };
    let body = format!("knobler-sandbox: egress denied: {why}\n");
    let _ = write!(
        client,
        "HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = client.shutdown(Shutdown::Both);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit;

    fn origin() -> (u16, thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut first = String::new();
                r.read_line(&mut first).unwrap();
                assert!(first.starts_with("GET /hello "), "{first}");
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nknobler-ok",
                );
            }
        });
        (port, h)
    }

    fn request(proxy: u16, req: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", proxy)).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn authority_rejects_userinfo_query_fragment() {
        assert_eq!(
            split_authority("example.com:443", 443),
            Some(("example.com".into(), 443))
        );
        assert_eq!(split_authority("[::1]:80", 80), Some(("::1".into(), 80)));
        for bad in [
            "a@evil.com:443",
            "evil.com@good.com:443",
            "good.com:443?x",
            "good.com#f",
            "good.com:443/x",
            "",
            ":443",
            "a b:1",
            "::1:80",
            "[]:443",
            "[]",
        ] {
            assert_eq!(split_authority(bad, 443), None, "{bad}");
        }
    }

    #[test]
    fn oversized_and_userinfo_requests_are_refused() {
        let d = std::env::temp_dir().join(format!("knobler-egress-big-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let log = AuditLog::open(&d.join("audit.jsonl")).unwrap();
        let proxy =
            EgressProxy::start("sbx", vec![Destination::new("good.com", None)], log).unwrap();
        let big = format!(
            "CONNECT good.com:443 HTTP/1.1\r\nX: {}\r\n\r\n",
            "a".repeat(20_000)
        );
        assert!(request(proxy.port(), &big).starts_with("HTTP/1.1 431"));
        let long = format!("CONNECT {}.com:443 HTTP/1.1\r\n\r\n", "a".repeat(20_000));
        assert!(request(proxy.port(), &long).starts_with("HTTP/1.1 431"));
        let many = format!(
            "CONNECT good.com:443 HTTP/1.1\r\n{}\r\n",
            "X: 1\r\n".repeat(100)
        );
        assert!(request(proxy.port(), &many).starts_with("HTTP/1.1 431"));
        let at = request(
            proxy.port(),
            "CONNECT good.com@evil.com:443 HTTP/1.1\r\n\r\n",
        );
        assert!(at.starts_with("HTTP/1.1 400"), "{at}");
        let at2 = request(
            proxy.port(),
            "CONNECT evil.com@good.com:443 HTTP/1.1\r\n\r\n",
        );
        assert!(at2.starts_with("HTTP/1.1 400"), "{at2}");
        drop(proxy);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn allowlisted_host_passes_and_unlisted_is_refused_and_audited() {
        let d = std::env::temp_dir().join(format!("knobler-egress-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let log_path = d.join("audit.jsonl");
        let _ = std::fs::remove_file(&log_path);
        let log = AuditLog::open(&log_path).unwrap();
        let (oport, oh) = origin();
        let proxy =
            EgressProxy::start("sbx", vec![Destination::new("127.0.0.1", Some(oport))], log)
                .unwrap();
        let ok = request(
            proxy.port(),
            &format!("GET http://127.0.0.1:{oport}/hello HTTP/1.1\r\nHost: x\r\n\r\n"),
        );
        assert!(ok.ends_with("knobler-ok"), "{ok}");
        oh.join().unwrap();
        let no = request(
            proxy.port(),
            "CONNECT example.com:443 HTTP/1.1\r\nHost: example.com\r\n\r\n",
        );
        assert!(no.starts_with("HTTP/1.1 403"), "{no}");
        let no2 = request(
            proxy.port(),
            &format!(
                "GET http://127.0.0.1:{}/ HTTP/1.1\r\n\r\n",
                oport.wrapping_add(1)
            ),
        );
        assert!(no2.starts_with("HTTP/1.1 403"), "{no2}");
        drop(proxy);
        let recs = audit::read(&log_path).unwrap();
        let kinds: Vec<_> = recs
            .iter()
            .map(|r| format!("{} {}", r.decision, r.detail))
            .collect();
        assert!(kinds[0].starts_with("allow GET 127.0.0.1:"), "{kinds:?}");
        assert!(
            kinds[1].starts_with("deny CONNECT example.com:443 not on the egress allowlist"),
            "{kinds:?}"
        );
        assert_eq!(audit::verify(&log_path), Ok(3));
        std::fs::remove_dir_all(&d).unwrap();
    }
}

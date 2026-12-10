//! Authenticated loopback gateway. Every HTTP request, including the WebSocket
//! upgrade, must name this listener in `Host` (defeats DNS rebinding), carry
//! no foreign `Origin` (an upgrade must carry ours) and present a live web
//! session minted over the private Unix socket. Anything else fails closed.

use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    thread,
    time::Duration,
};

use knobler_proto::Wire;
use tungstenite::{
    Message, WebSocket,
    handshake::derive_accept_key,
    protocol::{CloseFrame, Role, WebSocketConfig, frame::coding::CloseCode},
};

use crate::rpc::{Session, Shared};

const HEAD_LIMIT: usize = 16 * 1024;
const POLL: Duration = Duration::from_millis(50);
const COOKIE: &str = "knobler_session";

#[derive(Clone)]
pub struct Policy {
    hosts: [String; 2],
    origins: [String; 2],
}

impl Policy {
    pub fn new(port: u16) -> Self {
        Self {
            hosts: [format!("127.0.0.1:{port}"), format!("localhost:{port}")],
            origins: [
                format!("http://127.0.0.1:{port}"),
                format!("http://localhost:{port}"),
            ],
        }
    }
}

pub fn serve(listener: TcpListener, runtime: Shared, policy: Policy) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let runtime = runtime.clone();
        let policy = policy.clone();
        thread::spawn(move || {
            let _ = handle(stream, &runtime, &policy);
        });
    }
}

struct Head {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    rest: Vec<u8>,
}

impl Head {
    /// Returns `Err(())` when a security-relevant header is repeated.
    fn single(&self, name: &str) -> Result<Option<&str>, ()> {
        let mut values = self
            .headers
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_str());
        let first = values.next();
        if values.next().is_some() {
            Err(())
        } else {
            Ok(first)
        }
    }
}

fn read_head(stream: &mut TcpStream) -> io::Result<Option<Head>> {
    let mut buffer = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    loop {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Ok(None);
        }
        buffer.extend_from_slice(&chunk[..count]);
        let mut headers = [httparse::EMPTY_HEADER; 48];
        let mut request = httparse::Request::new(&mut headers);
        match request.parse(&buffer) {
            Ok(httparse::Status::Complete(length)) => {
                let target = request.path.unwrap_or("");
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                let mut parsed = Vec::new();
                for header in request.headers.iter() {
                    let Ok(value) = std::str::from_utf8(header.value) else {
                        return Ok(None);
                    };
                    parsed.push((header.name.to_ascii_lowercase(), value.trim().to_owned()));
                }
                return Ok(Some(Head {
                    method: request.method.unwrap_or("").to_owned(),
                    path: path.to_owned(),
                    query: query.to_owned(),
                    headers: parsed,
                    rest: buffer[length..].to_vec(),
                }));
            }
            Ok(httparse::Status::Partial) if buffer.len() < HEAD_LIMIT => {}
            _ => return Ok(None),
        }
    }
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    extra: &str,
    content_type: &str,
    body: &str,
) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n{extra}\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

fn refuse(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    respond(stream, status, "", "text/plain", body)
}

fn token_from(head: &Head) -> Option<(String, bool)> {
    if let Ok(Some(value)) = head.single("authorization") {
        if let Some(token) = value.strip_prefix("Bearer ") {
            return Some((token.trim().to_owned(), false));
        }
    }
    if let Some(token) = head
        .query
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
    {
        return Some((token.to_owned(), true));
    }
    head.headers
        .iter()
        .filter(|(name, _)| name == "cookie")
        .flat_map(|(_, value)| value.split(';'))
        .find_map(|pair| {
            pair.trim()
                .strip_prefix(&format!("{COOKIE}="))
                .map(|token| (token.to_owned(), false))
        })
}

fn handle(mut stream: TcpStream, runtime: &Shared, policy: &Policy) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let Some(head) = read_head(&mut stream)? else {
        return refuse(
            &mut stream,
            "400 Bad Request",
            "הבקשה אינה תקינה. דבר לא השתנה. פתחו את הממשק מחדש.\n",
        );
    };
    // DNS rebinding: a foreign name resolving to 127.0.0.1 still sends its own Host.
    let (Ok(host), Ok(origin)) = (head.single("host"), head.single("origin")) else {
        return refuse(
            &mut stream,
            "400 Bad Request",
            "כותרות כפולות נדחו. דבר לא השתנה.\n",
        );
    };
    if !host.is_some_and(|host| policy.hosts.iter().any(|allowed| allowed == host)) {
        return refuse(
            &mut stream,
            "421 Misdirected Request",
            "שם המארח אינו מוכר ולכן הבקשה נדחתה. דבר לא השתנה. פתחו את הכתובת שהפקודה kn web מציגה.\n",
        );
    }
    let upgrade = head
        .single("upgrade")
        .ok()
        .flatten()
        .is_some_and(|value| value.eq_ignore_ascii_case("websocket"));
    let origin_ok =
        origin.is_some_and(|origin| policy.origins.iter().any(|allowed| allowed == origin));
    if (origin.is_some() || upgrade) && !origin_ok {
        return refuse(
            &mut stream,
            "403 Forbidden",
            "מקור הבקשה אינו מורשה. דבר לא השתנה. פתחו את הממשק מהכתובת המקומית בלבד.\n",
        );
    }
    let Some((token, from_query)) = token_from(&head) else {
        return refuse(
            &mut stream,
            "401 Unauthorized",
            "נדרשת הפעלה מאומתת. דבר לא השתנה. הריצו kn web כדי לקבל כתובת חדשה.\n",
        );
    };
    let Some(session) = runtime
        .lock()
        .map_err(|_| io::Error::other("runtime poisoned"))?
        .authenticate(&token)
    else {
        return refuse(
            &mut stream,
            "401 Unauthorized",
            "ההפעלה אינה תקפה או שפגה. דבר לא השתנה. הריצו kn web כדי לקבל כתובת חדשה.\n",
        );
    };
    if head.method != "GET" {
        return refuse(
            &mut stream,
            "405 Method Not Allowed",
            "השיטה אינה נתמכת. דבר לא השתנה.\n",
        );
    }
    match (head.path.as_str(), upgrade) {
        ("/kcp", true) => {
            let key = head.single("sec-websocket-key").ok().flatten();
            let version = head.single("sec-websocket-version").ok().flatten();
            let connection = head.single("connection").ok().flatten().unwrap_or("");
            let Some(key) = key.filter(|_| {
                version == Some("13")
                    && connection
                        .split(',')
                        .any(|part| part.trim().eq_ignore_ascii_case("upgrade"))
            }) else {
                return refuse(
                    &mut stream,
                    "400 Bad Request",
                    "בקשת WebSocket אינה תקינה. דבר לא השתנה.\n",
                );
            };
            write!(
                stream,
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Accept: {}\r\n\r\n",
                derive_accept_key(key.as_bytes())
            )?;
            stream.flush()?;
            websocket(stream, head.rest, runtime, &token, session)
        }
        ("/", false) => {
            let cookie = if from_query {
                format!(
                    "Set-Cookie: {COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}\r\n",
                    crate::rpc::SESSION_TTL
                )
            } else {
                String::new()
            };
            let body = format!(
                "<!doctype html><html lang=\"he\" dir=\"rtl\"><meta charset=\"utf-8\"><title>KNOBLER</title>\
                 <p>השער המקומי פעיל עבור הפרויקט <bdi>{}</bdi>. לקוח הרשת מתחבר לנתיב <bdi dir=\"ltr\">/kcp</bdi>.</p></html>",
                html_escape(&session.project)
            );
            respond(&mut stream, "200 OK", &cookie, "text/html", &body)
        }
        _ => refuse(
            &mut stream,
            "404 Not Found",
            "הנתיב אינו קיים. דבר לא השתנה.\n",
        ),
    }
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn would_block(error: &tungstenite::Error) -> bool {
    matches!(error, tungstenite::Error::Io(error)
        if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
}

fn websocket(
    stream: TcpStream,
    rest: Vec<u8>,
    runtime: &Shared,
    token: &str,
    session: Session,
) -> io::Result<()> {
    stream.set_read_timeout(Some(POLL))?;
    let config = WebSocketConfig::default()
        .max_message_size(Some(knoblerd::FRAME_LIMIT))
        .max_frame_size(Some(knoblerd::FRAME_LIMIT));
    let mut socket = WebSocket::from_partially_read(stream, rest, Role::Server, Some(config));
    let mut cursor = None;
    loop {
        let mut outgoing = Vec::new();
        match socket.read() {
            Ok(Message::Text(text)) => {
                let mut runtime = runtime
                    .lock()
                    .map_err(|_| io::Error::other("runtime poisoned"))?;
                if runtime.authenticate(token).is_none() {
                    drop(runtime);
                    let _ = socket.close(Some(CloseFrame {
                        code: CloseCode::Policy,
                        reason: "session expired".into(),
                    }));
                    let _ = socket.flush();
                    return Ok(());
                }
                let reply = runtime.handle(text.as_str(), Some(&session), &mut cursor);
                outgoing.push(reply.response.to_json());
                outgoing.extend(reply.events.iter().map(|event| event.encode().to_json()));
            }
            Ok(Message::Binary(_)) => {
                let _ = socket.close(Some(CloseFrame {
                    code: CloseCode::Unsupported,
                    reason: "text only".into(),
                }));
            }
            Ok(_) => {}
            Err(error) if would_block(&error) => {}
            Err(_) => return Ok(()),
        }
        {
            let runtime = runtime
                .lock()
                .map_err(|_| io::Error::other("runtime poisoned"))?;
            // Revalidate on every turn so an expired session stops receiving data.
            if runtime.authenticate(token).is_none() {
                drop(runtime);
                let _ = socket.close(Some(CloseFrame {
                    code: CloseCode::Policy,
                    reason: "session expired".into(),
                }));
                let _ = socket.flush();
                return Ok(());
            }
            if let Ok(events) = runtime.events(&mut cursor) {
                outgoing.extend(events.iter().map(|event| event.encode().to_json()));
            }
        }
        for text in outgoing {
            if let Err(error) = socket.send(Message::text(text)) {
                if !would_block(&error) {
                    return Ok(());
                }
            }
        }
        if let Err(error) = socket.flush() {
            if !would_block(&error) {
                return Ok(());
            }
        }
    }
}

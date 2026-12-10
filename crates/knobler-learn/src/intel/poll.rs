//! Conditional polling. A transport returns one representation. `HttpTransport`
//! sends `If-None-Match` and refuses to follow a redirect, so a body cannot
//! cause a second hop.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use super::types::{IntelError, MAX_BODY};

/// One HTTP result. Status `304` means the stored representation is unchanged.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PollResponse {
    pub status: u16,
    pub etag: Option<String>,
    pub body: Vec<u8>,
}

pub trait Transport {
    fn conditional_get(&self, url: &str, etag: Option<&str>) -> Result<PollResponse, IntelError>;
}

/// In-memory pages keyed by the pin URL. Matching `If-None-Match` yields 304.
#[derive(Clone, Debug, Default)]
pub struct ScriptedTransport {
    pub pages: BTreeMap<String, ScriptedPage>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptedPage {
    pub etag: String,
    pub body: Vec<u8>,
}

impl Transport for ScriptedTransport {
    fn conditional_get(&self, url: &str, etag: Option<&str>) -> Result<PollResponse, IntelError> {
        let Some(page) = self.pages.get(url) else {
            return Err(IntelError::Transport {
                code: "missing",
                detail: "no scripted page".into(),
            });
        };
        if etag == Some(page.etag.as_str()) {
            return Ok(PollResponse {
                status: 304,
                etag: Some(page.etag.clone()),
                body: Vec::new(),
            });
        }
        Ok(PollResponse {
            status: 200,
            etag: Some(page.etag.clone()),
            body: page.body.clone(),
        })
    }
}

/// HTTP/1.1 client for `http://` URLs. HTTPS is left to the caller-supplied
/// transport so this crate does not add a TLS stack. Redirects are not followed.
#[derive(Clone, Debug)]
pub struct HttpTransport {
    pub timeout: Duration,
    pub max_body: usize,
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(2),
            max_body: MAX_BODY,
        }
    }
}

impl Transport for HttpTransport {
    fn conditional_get(&self, url: &str, etag: Option<&str>) -> Result<PollResponse, IntelError> {
        let target = parse_http_url(url)?;
        if let Some(validator) = etag {
            if validator.bytes().any(|byte| byte < 0x20 || byte == b' ') {
                return Err(IntelError::Transport {
                    code: "header",
                    detail: "etag contains a control character".into(),
                });
            }
        }
        let mut stream =
            TcpStream::connect((target.host.as_str(), target.port)).map_err(|error| {
                IntelError::Transport {
                    code: "connect",
                    detail: error.to_string(),
                }
            })?;
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;
        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nAccept: text/plain, application/json;q=0.9, */*;q=0.1\r\nUser-Agent: knobler-intel/0\r\nConnection: close\r\n",
            path = target.path,
            host = target.host_header,
        );
        if let Some(validator) = etag {
            request.push_str("If-None-Match: ");
            request.push_str(validator);
            request.push_str("\r\n");
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes())?;
        read_response(&mut stream, self.max_body)
    }
}

struct HttpUrl {
    host: String,
    host_header: String,
    port: u16,
    path: String,
}

fn parse_http_url(url: &str) -> Result<HttpUrl, IntelError> {
    if url.starts_with("https://") {
        return Err(IntelError::Transport {
            code: "https-unsupported",
            detail: "https is fetched by the supplied transport".into(),
        });
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return Err(IntelError::Transport {
            code: "bad-url",
            detail: "only http URLs are fetched here".into(),
        });
    };
    if rest.contains('@')
        || rest
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte < 0x20)
    {
        return Err(IntelError::Transport {
            code: "bad-url",
            detail: "userinfo and controls are refused".into(),
        });
    }
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = format!("/{path}");
    if path.contains(' ') {
        return Err(IntelError::Transport {
            code: "bad-url",
            detail: "path contains a space".into(),
        });
    }
    let (host, port) = if let Some(host) = authority.strip_prefix('[') {
        let Some((host, rest)) = host.split_once(']') else {
            return Err(IntelError::Transport {
                code: "bad-url",
                detail: "bad ipv6 host".into(),
            });
        };
        let port = if let Some(port) = rest.strip_prefix(':') {
            parse_port(port)?
        } else if rest.is_empty() {
            80
        } else {
            return Err(IntelError::Transport {
                code: "bad-url",
                detail: "bad ipv6 host".into(),
            });
        };
        (host.to_string(), port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if host.contains(':') {
            return Err(IntelError::Transport {
                code: "bad-url",
                detail: "bad host".into(),
            });
        }
        (host.to_string(), parse_port(port)?)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return Err(IntelError::Transport {
            code: "bad-url",
            detail: "empty host".into(),
        });
    }
    let host_header = if port == 80 {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    Ok(HttpUrl {
        host,
        host_header,
        port,
        path,
    })
}

fn parse_port(value: &str) -> Result<u16, IntelError> {
    value.parse::<u16>().map_err(|_| IntelError::Transport {
        code: "bad-url",
        detail: "bad port".into(),
    })
}

fn read_response(stream: &mut TcpStream, max_body: usize) -> Result<PollResponse, IntelError> {
    let mut reader = std::io::BufReader::new(stream);
    let mut status_line = String::new();
    std::io::BufRead::read_line(&mut reader, &mut status_line)?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| IntelError::Transport {
            code: "status",
            detail: "missing status".into(),
        })?;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        std::io::BufRead::read_line(&mut reader, &mut line)?;
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
        if line.len() > 8192 || headers.len() > 64 {
            return Err(IntelError::Transport {
                code: "header",
                detail: "headers too large".into(),
            });
        }
        headers.push(line);
    }
    if (300..400).contains(&status) {
        return Ok(PollResponse {
            status,
            etag: None,
            body: Vec::new(),
        });
    }
    let etag = header(&headers, "etag").map(str::to_string);
    if let Some(encoding) = header(&headers, "transfer-encoding") {
        if !encoding.eq_ignore_ascii_case("identity") {
            return Err(IntelError::Transport {
                code: "encoding",
                detail: "chunked responses are refused".into(),
            });
        }
    }
    let mut body = Vec::new();
    if status != 304 {
        if let Some(length) = header(&headers, "content-length") {
            let length: usize = length.parse().map_err(|_| IntelError::Transport {
                code: "header",
                detail: "bad content-length".into(),
            })?;
            if length > max_body {
                return Err(IntelError::Transport {
                    code: "too-large",
                    detail: "body exceeds the cap".into(),
                });
            }
            body.resize(length, 0);
            reader.read_exact(&mut body)?;
        } else {
            reader.take(max_body as u64 + 1).read_to_end(&mut body)?;
            if body.len() > max_body {
                return Err(IntelError::Transport {
                    code: "too-large",
                    detail: "body exceeds the cap".into(),
                });
            }
        }
    }
    Ok(PollResponse { status, etag, body })
}

fn header<'a>(headers: &'a [String], name: &str) -> Option<&'a str> {
    headers.iter().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if key.eq_ignore_ascii_case(name) {
            Some(value.trim().trim_end_matches(['\r', '\n']))
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[test]
    fn conditional_get_sends_etag_and_does_not_follow_redirects() {
        let hits = Arc::new(Mutex::new(Vec::<String>::new()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let record = Arc::clone(&hits);
        thread::spawn(move || {
            for _ in 0..3 {
                let mut stream = listener.accept().unwrap().0;
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap();
                let text = String::from_utf8_lossy(&buf[..n]);
                let path = text.split_whitespace().nth(1).unwrap_or("").to_string();
                record.lock().unwrap().push(path.clone());
                if path.starts_with("/redirect") {
                    write!(stream, "HTTP/1.1 302 Found\r\nLocation: /secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                } else if text.to_ascii_lowercase().contains("if-none-match: \"v1\"") {
                    write!(stream, "HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                } else {
                    let body = b"hello";
                    write!(stream, "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
                    stream.write_all(body).unwrap();
                }
            }
        });
        let client = HttpTransport::default();
        let url = format!("http://127.0.0.1:{port}/pin");
        let first = client.conditional_get(&url, None).unwrap();
        assert_eq!(first.status, 200);
        assert_eq!(first.body, b"hello");
        assert_eq!(first.etag.as_deref(), Some("\"v1\""));
        let second = client.conditional_get(&url, first.etag.as_deref()).unwrap();
        assert_eq!(second.status, 304);
        assert!(second.body.is_empty());
        let redirect = client
            .conditional_get(&format!("http://127.0.0.1:{port}/redirect"), None)
            .unwrap();
        assert_eq!(redirect.status, 302);
        let seen = hits.lock().unwrap().clone();
        assert_eq!(
            seen,
            vec![
                "/pin".to_string(),
                "/pin".to_string(),
                "/redirect".to_string()
            ]
        );
    }
}

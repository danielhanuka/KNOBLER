//! Local APNs stub: an HTTP/2 server that records what it receives and can fail on demand.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    thread,
};

use bytes::Bytes;
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};

#[derive(Clone, Debug)]
pub struct Seen {
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub token_valid: bool,
}

#[derive(Default)]
pub struct Script {
    /// Statuses to answer with, front first; 200 once empty.
    pub statuses: Vec<u16>,
}

pub struct Stub {
    pub addr: SocketAddr,
    pub seen: Arc<Mutex<Vec<Seen>>>,
    pub script: Arc<Mutex<Script>>,
}

fn b64url(text: &str) -> Vec<u8> {
    let std = text.replace('-', "+").replace('_', "/");
    knoblerd::notify::apns::unbase64(&std).unwrap()
}

pub fn start(verifying: VerifyingKey) -> Stub {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let script = Arc::new(Mutex::new(Script::default()));
    let (s2, sc2) = (seen.clone(), script.clone());
    thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            loop {
                let (sock, _) = listener.accept().await.unwrap();
                let (seen, script) = (s2.clone(), sc2.clone());
                tokio::spawn(async move {
                    let mut conn = h2::server::handshake(sock).await.unwrap();
                    while let Some(Ok((req, mut respond))) = conn.accept().await {
                        let (parts, mut body) = req.into_parts();
                        let mut data = Vec::new();
                        while let Some(chunk) = body.data().await {
                            let chunk = chunk.unwrap();
                            let _ = body.flow_control().release_capacity(chunk.len());
                            data.extend_from_slice(&chunk);
                        }
                        let headers: Vec<(String, String)> = parts
                            .headers
                            .iter()
                            .map(|(k, v)| (k.to_string(), v.to_str().unwrap().to_string()))
                            .collect();
                        let token_valid = headers
                            .iter()
                            .find(|(k, _)| k == "authorization")
                            .and_then(|(_, v)| v.strip_prefix("bearer "))
                            .is_some_and(|t| {
                                let parts: Vec<&str> = t.split('.').collect();
                                parts.len() == 3 && {
                                    let sig = Signature::from_slice(&b64url(parts[2])).unwrap();
                                    verifying
                                        .verify(
                                            format!("{}.{}", parts[0], parts[1]).as_bytes(),
                                            &sig,
                                        )
                                        .is_ok()
                                }
                            });
                        seen.lock().unwrap().push(Seen {
                            path: parts.uri.path().to_string(),
                            headers,
                            body: data,
                            token_valid,
                        });
                        let status = {
                            let mut s = script.lock().unwrap();
                            if s.statuses.is_empty() {
                                200
                            } else {
                                s.statuses.remove(0)
                            }
                        };
                        let resp = http::Response::builder().status(status).body(()).unwrap();
                        let mut stream = respond.send_response(resp, false).unwrap();
                        let _ = stream.send_data(Bytes::from_static(b"{}"), true);
                    }
                });
            }
        });
    });
    Stub { addr, seen, script }
}

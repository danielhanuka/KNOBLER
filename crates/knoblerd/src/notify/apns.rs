//! APNs sender: provider-token (ES256) authentication, end-to-end encrypted
//! payloads and an HTTP/2 transport (`docs/CONNECTIVITY.md`, D-04).
//!
//! The alert shown if the phone's Notification Service Extension cannot run is a
//! fixed generic string; title, body, kind and ids travel only inside an
//! AES-256-GCM ciphertext under the per-device key. APNs (and anything on the
//! path) sees the device token, topic and ciphertext, nothing else.

use std::{io, net::SocketAddr, time::Duration};

use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Payload},
};
use bytes::Bytes;
use knobler_proto::{Object, Value};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use p256::pkcs8::DecodePrivateKey;

use super::{Device, Kind, Notice};

/// Provider tokens must be refreshed between 20 and 60 minutes; use 40.
const TOKEN_LIFETIME_S: u64 = 40 * 60;
/// Shown when the extension cannot decrypt. Carries no information.
pub const GENERIC_ALERT: &str = "KNOBLER";
pub const GENERIC_BODY: &str = "התראה חדשה";

#[derive(Clone, Debug)]
pub struct ApnsRequest {
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApnsResponse {
    pub status: u16,
    pub reason: Option<String>,
}

pub trait Transport {
    fn send(&mut self, request: &ApnsRequest) -> io::Result<ApnsResponse>;
}

pub type NonceSource = Box<dyn FnMut() -> [u8; 12] + Send>;

/// Production nonce source: system randomness.
pub fn random_nonce() -> NonceSource {
    Box::new(|| {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).expect("system randomness unavailable");
        nonce
    })
}

pub fn base64(bytes: &[u8]) -> String {
    encode(
        bytes,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/",
        true,
    )
}

pub fn base64url(bytes: &[u8]) -> String {
    encode(
        bytes,
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_",
        false,
    )
}

fn encode(bytes: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(alphabet[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        if pad {
            for _ in chunk.len()..3 {
                out.push('=');
            }
        }
    }
    out
}

pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let v = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits & 0xff) as u8);
        }
    }
    Some(out)
}

fn string(text: &str) -> Value {
    Value::String(text.into())
}

fn aad(notice: &Notice) -> Vec<u8> {
    format!("knobler-notice-v1|{}|{}", notice.device, notice.id).into_bytes()
}

/// Plaintext that only the phone sees.
fn plaintext(notice: &Notice) -> Vec<u8> {
    let mut o = Object::new();
    o.insert("id".into(), Value::Number(notice.id.to_string()));
    o.insert("event".into(), string(&notice.event_id));
    o.insert("kind".into(), string(notice.kind.tag()));
    o.insert("title".into(), string(&notice.title));
    o.insert("body".into(), string(&notice.body));
    o.insert("at".into(), Value::Number(notice.created_ms.to_string()));
    Value::Object(o).to_json().into_bytes()
}

/// Decrypts a `k.c` field the way the Notification Service Extension does.
/// Used by tests and by the Mac helper's own reconcile path.
pub fn open_payload(
    key: &[u8; 32],
    notice_id: u64,
    device: &str,
    nonce: &[u8],
    ct: &[u8],
) -> Option<String> {
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    if nonce.len() != 12 {
        return None;
    }
    let aad = format!("knobler-notice-v1|{device}|{notice_id}").into_bytes();
    let plain = cipher
        .decrypt(nonce.into(), Payload { msg: ct, aad: &aad })
        .ok()?;
    String::from_utf8(plain).ok()
}

pub struct Sealer {
    signing: SigningKey,
    key_id: String,
    team_id: String,
    topic: String,
    nonce: NonceSource,
    token: Option<(String, u64)>,
}

impl Sealer {
    /// `p8_pem` is the owner's APNs auth key (PKCS#8 PEM, from the Keychain).
    pub fn new(
        p8_pem: &str,
        key_id: &str,
        team_id: &str,
        topic: &str,
        nonce: NonceSource,
    ) -> io::Result<Self> {
        let signing = SigningKey::from_pkcs8_pem(p8_pem)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid APNs auth key"))?;
        Ok(Self {
            signing,
            key_id: key_id.into(),
            team_id: team_id.into(),
            topic: topic.into(),
            nonce,
            token: None,
        })
    }

    /// ES256 provider token, reused until it is 40 minutes old.
    pub fn provider_token(&mut self, now_ms: u64) -> String {
        let now = now_ms / 1000;
        if let Some((token, iat)) = &self.token {
            if now >= *iat && now < iat.saturating_add(TOKEN_LIFETIME_S) {
                return token.clone();
            }
        }
        let header = format!(r#"{{"alg":"ES256","kid":"{}"}}"#, self.key_id);
        let claims = format!(r#"{{"iss":"{}","iat":{now}}}"#, self.team_id);
        let signing_input = format!(
            "{}.{}",
            base64url(header.as_bytes()),
            base64url(claims.as_bytes())
        );
        let signature: Signature = self.signing.sign(signing_input.as_bytes());
        let token = format!("{signing_input}.{}", base64url(&signature.to_bytes()));
        self.token = Some((token.clone(), now));
        token
    }

    pub fn request(
        &mut self,
        notice: &Notice,
        device: &Device,
        now_ms: u64,
    ) -> io::Result<ApnsRequest> {
        let cipher = Aes256Gcm::new_from_slice(&device.key)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad device key"))?;
        let nonce = (self.nonce)();
        let ciphertext = cipher
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: &plaintext(notice),
                    aad: &aad(notice),
                },
            )
            .map_err(|_| io::Error::other("encryption failed"))?;

        let mut alert = Object::new();
        alert.insert("title".into(), string(GENERIC_ALERT));
        alert.insert("body".into(), string(GENERIC_BODY));
        let mut aps = Object::new();
        aps.insert("alert".into(), Value::Object(alert));
        aps.insert("mutable-content".into(), Value::Number("1".into()));
        aps.insert("sound".into(), string("default"));
        if notice.kind == Kind::Approval {
            aps.insert("interruption-level".into(), string("time-sensitive"));
        }
        let mut sealed = Object::new();
        sealed.insert("v".into(), Value::Number("1".into()));
        sealed.insert("id".into(), Value::Number(notice.id.to_string()));
        sealed.insert("n".into(), string(&base64(&nonce)));
        sealed.insert("c".into(), string(&base64(&ciphertext)));
        let mut root = Object::new();
        root.insert("aps".into(), Value::Object(aps));
        root.insert("k".into(), Value::Object(sealed));

        let token = self.provider_token(now_ms);
        let (priority, expiration) = match notice.kind {
            Kind::Approval => ("10", (notice.created_ms / 1000) + 3600),
            Kind::Result => ("5", (notice.created_ms / 1000) + 24 * 3600),
        };
        // The collapse id lets APNs and the phone merge a repeated push.
        let collapse = format!("n{}", notice.id);
        Ok(ApnsRequest {
            path: format!("/3/device/{}", device.token),
            headers: vec![
                ("authorization".into(), format!("bearer {token}")),
                ("apns-topic".into(), self.topic.clone()),
                ("apns-push-type".into(), "alert".into()),
                ("apns-priority".into(), priority.into()),
                ("apns-expiration".into(), expiration.to_string()),
                ("apns-collapse-id".into(), collapse),
            ],
            body: Value::Object(root).to_json().into_bytes(),
        })
    }
}

/// HTTP/2 transport. `plain` speaks cleartext HTTP/2 with prior knowledge for the
/// local stub; the TLS connector for `api.push.apple.com` is wired in T74.
pub struct H2Transport {
    runtime: tokio::runtime::Runtime,
    addr: SocketAddr,
    authority: String,
    timeout: Duration,
}

impl H2Transport {
    pub fn plain(addr: SocketAddr, authority: &str) -> io::Result<Self> {
        Ok(Self {
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?,
            addr,
            authority: authority.into(),
            timeout: Duration::from_secs(10),
        })
    }
}

impl Transport for H2Transport {
    fn send(&mut self, request: &ApnsRequest) -> io::Result<ApnsResponse> {
        let (addr, authority, timeout) = (self.addr, self.authority.clone(), self.timeout);
        let fut = async move {
            let tcp = tokio::net::TcpStream::connect(addr).await?;
            let (mut client, connection) =
                h2::client::handshake(tcp).await.map_err(io::Error::other)?;
            tokio::spawn(async move {
                let _ = connection.await;
            });
            let mut builder = http::Request::builder()
                .method("POST")
                .uri(format!("http://{authority}{}", request.path));
            for (name, value) in &request.headers {
                builder = builder.header(name.as_str(), value.as_str());
            }
            let req = builder.body(()).map_err(io::Error::other)?;
            let (response, mut stream) =
                client.send_request(req, false).map_err(io::Error::other)?;
            stream
                .send_data(Bytes::copy_from_slice(&request.body), true)
                .map_err(io::Error::other)?;
            let response = response.await.map_err(io::Error::other)?;
            let status = response.status().as_u16();
            let mut body = response.into_body();
            let mut data = Vec::new();
            while let Some(chunk) = body.data().await {
                data.extend_from_slice(&chunk.map_err(io::Error::other)?);
            }
            let reason = Value::parse(&String::from_utf8_lossy(&data))
                .ok()
                .and_then(|v| match v {
                    Value::Object(o) => match o.get("reason") {
                        Some(Value::String(s)) => Some(s.clone()),
                        _ => None,
                    },
                    _ => None,
                });
            Ok(ApnsResponse { status, reason })
        };
        self.runtime.block_on(async {
            tokio::time::timeout(timeout, fut)
                .await
                .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "APNs request timed out"))?
        })
    }
}

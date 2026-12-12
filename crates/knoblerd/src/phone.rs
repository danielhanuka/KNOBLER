//! Phone transport: the wire codec for KCP over the mutual-TLS device channel,
//! and the peer side used by tests and by any native client.
//!
//! One frame is one length-prefixed record (see `LanConn`). Two connection
//! kinds exist, told apart by the TLS client key:
//!
//! * pairing: the key was announced to the Mac with `device.pair`. The only
//!   frame is a `pair.request`; the answer is a `pair.confirm` or a refusal.
//! * session: the key belongs to a live paired device. Every frame is a signed
//!   `DeviceMessage` whose payload is one KCP command; the answer is a `reply`
//!   frame (response plus events) or a `refused` frame followed by a close.

use std::net::SocketAddr;

use knobler_policy::pairing::{
    DeviceMessage, IssuedOffer, LanConn, PairConfirm, PairError, PairRequest, PhoneIdentity,
    PinnedPeer, connect_mutual,
};
use knobler_proto::{Object, Value, Wire};

/// Longest a pairing code stays valid, in seconds.
pub const CODE_TTL: u64 = 120;
/// How long a paired device is trusted before it must pair again.
pub const TRUST_TTL: u64 = 90 * 24 * 60 * 60;
/// Budget for one reply frame; the transport frame limit is 64 KiB.
pub const REPLY_BUDGET: usize = 48 * 1024;

/// Methods a paired phone may call. Everything else is refused.
pub fn phone_method(method: &str) -> bool {
    matches!(
        method,
        "project.get"
            | "events.subscribe"
            | "plan.approve"
            | "plan.reject"
            | "run.stop"
            | "workspace.pty.list"
            | "workspace.pty.read"
            | "workspace.pty.write"
    )
}

pub fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (index, chunk) in text.as_bytes().chunks(2).enumerate() {
        out[index] = u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
    }
    Some(out)
}

fn text(object: &Object, key: &str) -> Option<String> {
    object.get(key).and_then(|value| String::decode(value).ok())
}

fn number(object: &Object, key: &str) -> Option<u64> {
    object.get(key).and_then(|value| u64::decode(value).ok())
}

fn array<const N: usize>(object: &Object, key: &str) -> Option<[u8; N]> {
    unhex(&text(object, key)?)
}

fn frame(kind: &str, mut object: Object) -> Vec<u8> {
    object.insert("type".into(), kind.to_string().encode());
    Value::Object(object).to_json().into_bytes()
}

fn parse(bytes: &[u8]) -> Option<Object> {
    let value = Value::parse(std::str::from_utf8(bytes).ok()?).ok()?;
    value.as_object().ok().cloned()
}

pub fn encode_pair_request(request: &PairRequest) -> Vec<u8> {
    let mut object = Object::new();
    object.insert("device_id".into(), request.device_id.clone().encode());
    object.insert(
        "device_public".into(),
        crate::hex(&request.device_public).encode(),
    );
    object.insert("se_public".into(), crate::hex(&request.se_public).encode());
    object.insert("code".into(), request.code.clone().encode());
    object.insert("code_expires_at".into(), request.code_expires_at.encode());
    object.insert("mac_id".into(), request.mac_id.clone().encode());
    object.insert(
        "mac_public".into(),
        crate::hex(&request.mac_public).encode(),
    );
    object.insert("signature".into(), crate::hex(&request.signature).encode());
    frame("pair.request", object)
}

pub fn decode_pair_request(bytes: &[u8]) -> Option<PairRequest> {
    let object = parse(bytes)?;
    if text(&object, "type")? != "pair.request" {
        return None;
    }
    Some(PairRequest {
        device_id: text(&object, "device_id")?,
        device_public: array(&object, "device_public")?,
        se_public: array(&object, "se_public")?,
        code: text(&object, "code")?,
        code_expires_at: number(&object, "code_expires_at")?,
        mac_id: text(&object, "mac_id")?,
        mac_public: array(&object, "mac_public")?,
        signature: array(&object, "signature")?,
    })
}

pub fn encode_pair_confirm(confirm: &PairConfirm) -> Vec<u8> {
    let mut object = Object::new();
    object.insert("mac_id".into(), confirm.mac_id.clone().encode());
    object.insert(
        "mac_public".into(),
        crate::hex(&confirm.mac_public).encode(),
    );
    object.insert("device_id".into(), confirm.device_id.clone().encode());
    object.insert(
        "device_public".into(),
        crate::hex(&confirm.device_public).encode(),
    );
    object.insert("se_public".into(), crate::hex(&confirm.se_public).encode());
    object.insert("trust_expires_at".into(), confirm.trust_expires_at.encode());
    object.insert("signature".into(), crate::hex(&confirm.signature).encode());
    frame("pair.confirm", object)
}

pub fn decode_pair_confirm(bytes: &[u8]) -> Option<PairConfirm> {
    let object = parse(bytes)?;
    if text(&object, "type")? != "pair.confirm" {
        return None;
    }
    Some(PairConfirm {
        mac_id: text(&object, "mac_id")?,
        mac_public: array(&object, "mac_public")?,
        device_id: text(&object, "device_id")?,
        device_public: array(&object, "device_public")?,
        se_public: array(&object, "se_public")?,
        trust_expires_at: number(&object, "trust_expires_at")?,
        signature: array(&object, "signature")?,
    })
}

/// A refusal. The connection is closed right after it is written.
pub fn refusal(kind: &str, message: &str, next_seq: Option<u64>) -> Vec<u8> {
    let mut object = Object::new();
    object.insert("kind".into(), kind.to_string().encode());
    object.insert("message".into(), message.to_string().encode());
    if let Some(next) = next_seq {
        object.insert("next_seq".into(), next.encode());
    }
    frame("refused", object)
}

/// Stable kind and Hebrew text for a pairing or device-message failure.
pub fn describe(error: PairError) -> (&'static str, &'static str) {
    match error {
        PairError::Revoked => (
            "device_revoked",
            "המכשיר בוטל. הבקשה נדחתה והחיבור נסגר. יש להתאים אותו מחדש.",
        ),
        PairError::Replayed => (
            "replayed",
            "ההודעה כבר התקבלה (מספר רצף ישן). הבקשה נדחתה והחיבור נסגר.",
        ),
        PairError::Expired | PairError::TimestampExpired | PairError::CodeExpired => (
            "expired",
            "תוקף ההתאמה או ההודעה פג. הבקשה נדחתה והחיבור נסגר.",
        ),
        PairError::OffLanDenied => (
            "off_lan",
            "החיבור מחוץ לרשת המקומית המאושרת נדחה. דבר לא השתנה.",
        ),
        PairError::CodeMismatch | PairError::CodeUsed => (
            "code_rejected",
            "קוד ההתאמה נדחה. הפיקו קוד חדש עם kn device pair.",
        ),
        PairError::BadSignature | PairError::Unsigned | PairError::BiometricRequired => {
            ("bad_signature", "החתימה נדחתה. הבקשה נדחתה והחיבור נסגר.")
        }
        PairError::UnknownDevice => ("unknown_device", "המכשיר אינו מוכר. החיבור נסגר."),
        _ => ("invalid", "הבקשה אינה תקינה. דבר לא השתנה והחיבור נסגר."),
    }
}

/// A reply frame: the response plus any events, already trimmed to the budget.
pub fn reply_frame(response: Value, events: Vec<Value>) -> Vec<u8> {
    let mut object = Object::new();
    object.insert("response".into(), response);
    object.insert("events".into(), Value::Array(events));
    frame("reply", object)
}

/// Parsed answer on a session connection.
#[derive(Clone, Debug)]
pub enum Answer {
    Reply { response: Value, events: Vec<Value> },
    Refused { kind: String, next_seq: Option<u64> },
}

pub fn decode_answer(bytes: &[u8]) -> Option<Answer> {
    let object = parse(bytes)?;
    match text(&object, "type")?.as_str() {
        "reply" => Some(Answer::Reply {
            response: object.get("response")?.clone(),
            events: match object.get("events")? {
                Value::Array(items) => items.clone(),
                _ => return None,
            },
        }),
        "refused" => Some(Answer::Refused {
            kind: text(&object, "kind")?,
            next_seq: number(&object, "next_seq"),
        }),
        _ => None,
    }
}

fn pin(public: [u8; 32]) -> PinnedPeer {
    PinnedPeer {
        public,
        trust_expires_at: u64::MAX,
        off_lan: false,
    }
}

fn far_future(now: u64) -> u64 {
    now.saturating_add(TRUST_TTL)
}

/// Pair a phone identity with the Mac that issued `offer`. The phone's key
/// must have been announced with `device.pair`; the Mac key is pinned from the offer.
pub fn pair(
    addr: SocketAddr,
    identity: &PhoneIdentity,
    offer: &IssuedOffer,
    now: u64,
) -> Result<PairConfirm, PairError> {
    let tls = identity.tls(far_future(now))?;
    let mut conn = connect_mutual(addr, &tls, &pin(offer.mac_public))?;
    conn.write_frame(&encode_pair_request(&identity.pairing_request(offer)?))?;
    let bytes = conn.read_frame()?;
    let confirm = decode_pair_confirm(&bytes).ok_or(PairError::Invalid)?;
    identity.verify_confirm(offer, &confirm)?;
    Ok(confirm)
}

/// A phone's session connection to the Mac.
pub struct PhoneSession {
    conn: LanConn,
}

impl PhoneSession {
    pub fn connect(
        addr: SocketAddr,
        identity: &PhoneIdentity,
        mac_public: [u8; 32],
        now: u64,
    ) -> Result<Self, PairError> {
        let tls = identity.tls(far_future(now))?;
        Ok(Self {
            conn: connect_mutual(addr, &tls, &pin(mac_public))?,
        })
    }

    /// Send one signed message and read the answer. An error means the
    /// connection was closed or broke.
    pub fn exchange(&mut self, message: &DeviceMessage) -> Result<Answer, PairError> {
        self.conn.write_frame(&message.encode())?;
        let bytes = self.conn.read_frame()?;
        decode_answer(&bytes).ok_or(PairError::Invalid)
    }

    /// Read one frame without sending; used to observe that the Mac closed the socket.
    pub fn read(&mut self) -> Result<Vec<u8>, PairError> {
        self.conn.read_frame()
    }
}

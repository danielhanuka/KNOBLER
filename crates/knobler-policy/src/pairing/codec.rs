use sha2::{Digest, Sha256};

pub(crate) const MAX_CODE_TTL: u64 = 180;
pub(crate) const MAX_TRUST_TTL: u64 = 366 * 24 * 60 * 60;
pub(crate) const MESSAGE_MAX_AGE: u64 = 120;
pub(crate) const MESSAGE_FUTURE_SKEW: u64 = 30;
pub(crate) const MAX_CODE_FAILURES: u8 = 3;
pub(crate) const MAX_PAYLOAD: usize = 64 * 1024;

pub(crate) fn canonical(domain: &[u8], fields: &[&[u8]]) -> Vec<u8> {
    let mut out =
        Vec::with_capacity(domain.len() + 1 + fields.iter().map(|f| 8 + f.len()).sum::<usize>());
    out.extend_from_slice(domain);
    out.push(0);
    for field in fields {
        out.extend_from_slice(&(field.len() as u64).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0xf) as usize] as char);
    }
    out
}

pub(crate) fn unhex_32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.as_bytes().iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, chunk) in text.as_bytes().chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
    }
    Some(out)
}

pub(crate) fn ct_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right) {
        diff |= a ^ b;
    }
    diff == 0
}

pub(crate) fn valid_device_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=64).contains(&bytes.len())
        && bytes
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

pub(crate) fn code_hash(code: &str) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(b"KNOBLER pairing-code v1\0");
    digest.update(code.as_bytes());
    digest.finalize().into()
}

pub(crate) fn message_bytes(
    sender: &str,
    recipient: &str,
    seq: u64,
    sent_at: u64,
    payload: &[u8],
) -> Vec<u8> {
    canonical(
        b"KNOBLER device-msg v1",
        &[
            sender.as_bytes(),
            recipient.as_bytes(),
            &seq.to_be_bytes(),
            &sent_at.to_be_bytes(),
            payload,
        ],
    )
}

pub(crate) fn approval_bytes(
    plan_digest: &[u8; 32],
    revision: u64,
    expires_at: u64,
    device_id: &str,
) -> Vec<u8> {
    canonical(
        b"KNOBLER se-approval v1",
        &[
            plan_digest,
            &revision.to_be_bytes(),
            &expires_at.to_be_bytes(),
            device_id.as_bytes(),
        ],
    )
}

pub(crate) fn request_bytes(
    device_id: &str,
    device_public: &[u8; 32],
    se_public: &[u8; 32],
    code: &str,
    code_expires_at: u64,
    mac_id: &str,
    mac_public: &[u8; 32],
) -> Vec<u8> {
    canonical(
        b"KNOBLER pair-request v1",
        &[
            device_id.as_bytes(),
            device_public,
            se_public,
            code.as_bytes(),
            &code_expires_at.to_be_bytes(),
            mac_id.as_bytes(),
            mac_public,
        ],
    )
}

pub(crate) fn confirm_bytes(
    code_hash: &[u8; 32],
    trust_expires_at: u64,
    device_id: &str,
    device_public: &[u8; 32],
    se_public: &[u8; 32],
    mac_id: &str,
    mac_public: &[u8; 32],
) -> Vec<u8> {
    canonical(
        b"KNOBLER pair-confirm v1",
        &[
            code_hash,
            &trust_expires_at.to_be_bytes(),
            device_id.as_bytes(),
            device_public,
            se_public,
            mac_id.as_bytes(),
            mac_public,
        ],
    )
}

/// `v1` snapshot of the public pairing record. No code and no private key.
pub(crate) fn record_payload(record: &Record) -> String {
    format!(
        "v1 {} {} {} {} {} {} {} {}",
        record.mac_id,
        hex(&record.device_public),
        hex(&record.se_public),
        record.trust_expires_at,
        u8::from(record.off_lan),
        u8::from(record.revoked),
        record.next_seq,
        hex(&record.msg_hash),
    )
}

pub(crate) fn parse_record(payload: &str) -> Option<Record> {
    let mut parts = payload.split(' ');
    if parts.next()? != "v1" {
        return None;
    }
    let mac_id = parts.next()?.to_owned();
    let device_public = unhex_32(parts.next()?)?;
    let se_public = unhex_32(parts.next()?)?;
    let trust_expires_at = parts.next()?.parse().ok()?;
    let off_lan = match parts.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let revoked = match parts.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let next_seq = parts.next()?.parse().ok()?;
    let msg_hash = unhex_32(parts.next()?)?;
    if parts.next().is_some() || !valid_device_id(&mac_id) || next_seq == 0 {
        return None;
    }
    Some(Record {
        mac_id,
        device_public,
        se_public,
        trust_expires_at,
        off_lan,
        revoked,
        next_seq,
        msg_hash,
        rev: 0,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Record {
    pub mac_id: String,
    pub device_public: [u8; 32],
    pub se_public: [u8; 32],
    pub trust_expires_at: u64,
    pub off_lan: bool,
    pub revoked: bool,
    pub next_seq: u64,
    pub msg_hash: [u8; 32],
    pub rev: i64,
}

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

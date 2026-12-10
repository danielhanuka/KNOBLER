use knobler_store::{EntityType, Store};

use crate::pairing::{PairError, PairingRegistry};

use super::error::RemoteError;

/// Public fields of a paired device, including a revoked row.
pub struct DeviceMaterial {
    pub public: [u8; 32],
    pub trust_expires_at: u64,
    pub off_lan: bool,
    pub revoked: bool,
}

/// Read the journaled device row before any application byte is trusted.
/// The `v1` text matches the pairing record. A row this parser does not understand
/// is rejected.
pub fn load(
    registry: &PairingRegistry,
    store: &Store,
    device_id: &str,
) -> Result<DeviceMaterial, RemoteError> {
    let Some(event) = store
        .state(registry.project(), EntityType::Grant, device_id)
        .map_err(store_err)?
    else {
        return Err(PairError::UnknownDevice.into());
    };
    if !matches!(
        event.kind.as_str(),
        "device.pair" | "device.revoke" | "device.cursor" | "device.off_lan"
    ) {
        return Err(PairError::UnknownDevice.into());
    }
    let bytes = store.read_payload(&event.payload).map_err(store_err)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| RemoteError::Pair(PairError::Invalid))?;
    parse_live(text).ok_or(RemoteError::Pair(PairError::Invalid))
}

/// Revocation, expiry and the off-LAN flag. This does not look at a handshake.
pub fn screen(
    registry: &PairingRegistry,
    store: &Store,
    device_id: &str,
    now: u64,
    off_lan_required: bool,
) -> Result<DeviceMaterial, RemoteError> {
    let live = load(registry, store, device_id)?;
    if live.revoked {
        return Err(PairError::Revoked.into());
    }
    if now >= live.trust_expires_at {
        return Err(PairError::Expired.into());
    }
    if off_lan_required && !live.off_lan {
        return Err(PairError::OffLanDenied.into());
    }
    Ok(live)
}

pub fn admit(
    registry: &PairingRegistry,
    store: &Store,
    device_id: &str,
    authenticated: &[u8; 32],
    now: u64,
    off_lan_required: bool,
) -> Result<(), RemoteError> {
    let live = screen(registry, store, device_id, now, off_lan_required)?;
    if !ct_eq(&live.public, authenticated) {
        return Err(PairError::BadSignature.into());
    }
    Ok(())
}

fn parse_live(payload: &str) -> Option<DeviceMaterial> {
    let mut parts = payload.split(' ');
    if parts.next()? != "v1" {
        return None;
    }
    let _mac_id = parts.next()?;
    let device_public = unhex_32(parts.next()?)?;
    let _se_public = parts.next()?;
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
    let _next_seq = parts.next()?;
    let _msg_hash = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(DeviceMaterial {
        revoked,
        off_lan,
        trust_expires_at,
        public: device_public,
    })
}

fn unhex_32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let bytes = text.as_bytes();
    for i in 0..32 {
        let hi = hex_val(bytes[i * 2])?;
        let lo = hex_val(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn ct_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right) {
        diff |= a ^ b;
    }
    diff == 0
}

pub fn store_err(err: knobler_store::Error) -> RemoteError {
    let detail = match err {
        knobler_store::Error::Invalid(detail) | knobler_store::Error::Integrity(detail) => detail,
        knobler_store::Error::StaleRevision { .. } => "stale revision",
        knobler_store::Error::CompletedStep => "completed step",
        knobler_store::Error::Sqlite(_) => "sqlite",
        knobler_store::Error::Io(_) => "io",
    };
    RemoteError::Pair(PairError::Store(detail))
}

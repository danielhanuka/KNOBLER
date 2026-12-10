use std::fmt;

/// Failure of device pairing, a paired-device request, or a Secure Enclave approval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PairError {
    /// The pairing code is past its exclusive expiry.
    CodeExpired,
    /// The code does not match an open offer, or the offer was locked after repeated failures.
    CodeMismatch,
    /// The code was already consumed.
    CodeUsed,
    /// The device was revoked. Later requests are rejected even when the signature is valid.
    Revoked,
    /// The message or approval was already accepted.
    Replayed,
    /// The message timestamp is outside the acceptance window.
    TimestampExpired,
    /// A paired device, or an approval, is past its exclusive expiry.
    Expired,
    /// The approval carries no Secure Enclave signature.
    Unsigned,
    /// The approval was not produced after a biometric check.
    BiometricRequired,
    /// The signature does not verify under the paired key.
    BadSignature,
    /// The peer address is not on the approved LAN, and the owner has not allowed off-LAN.
    OffLanDenied,
    /// A signature verifies but names a different plan digest or revision than the daemon's.
    Stale,
    /// No paired device matches this id.
    UnknownDevice,
    /// The input or the journal operation is not usable.
    Invalid,
    /// The peer's key is not ECDSA P-256, for example an Ed25519 key from before D-17.
    UnsupportedKey,
    /// The journal rejected the write. The detail is a static reason, never key material.
    Store(&'static str),
    /// The TLS handshake or the LAN socket failed. No key material is included.
    Tls,
}

impl fmt::Display for PairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CodeExpired => write!(f, "pairing code expired"),
            Self::CodeMismatch => write!(f, "pairing code rejected"),
            Self::CodeUsed => write!(f, "pairing code already used"),
            Self::Revoked => write!(f, "device revoked"),
            Self::Replayed => write!(f, "replayed message"),
            Self::TimestampExpired => write!(f, "message timestamp expired"),
            Self::Expired => write!(f, "expired"),
            Self::Unsigned => write!(f, "approval is unsigned"),
            Self::BiometricRequired => write!(f, "approval requires biometric"),
            Self::BadSignature => write!(f, "signature rejected"),
            Self::OffLanDenied => write!(f, "off-LAN transport denied"),
            Self::Stale => write!(f, "approval does not match the current plan"),
            Self::UnknownDevice => write!(f, "unknown device"),
            Self::Invalid => write!(f, "invalid pairing operation"),
            Self::UnsupportedKey => write!(f, "unsupported device key type; pair again"),
            Self::Store(detail) => write!(f, "journal error: {detail}"),
            Self::Tls => write!(f, "tls handshake failed"),
        }
    }
}

impl std::error::Error for PairError {}

pub(crate) fn map_store(err: knobler_store::Error) -> PairError {
    match err {
        knobler_store::Error::Invalid(detail) => PairError::Store(detail),
        knobler_store::Error::Integrity(detail) => PairError::Store(detail),
        knobler_store::Error::StaleRevision { .. } => PairError::Store("stale revision"),
        knobler_store::Error::CompletedStep => PairError::Store("completed step"),
        knobler_store::Error::Sqlite(_) => PairError::Store("sqlite"),
        knobler_store::Error::Io(_) => PairError::Store("io"),
    }
}

use std::fmt;

use crate::pairing::PairError;

/// Failure of the off-LAN link. Pairing failures keep their original reason.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RemoteError {
    Pair(PairError),
    /// The TCP peer did not complete mutual authentication.
    Unauthenticated,
    /// Direct and relay were both unavailable, or the socket could not be bound.
    Unreachable,
    /// Ciphertext, a nonce, or a handshake field was rejected.
    Rejected,
    /// A listener was asked to bind every interface, or a public address the owner did not allow.
    PublicBind,
}

impl From<PairError> for RemoteError {
    fn from(err: PairError) -> Self {
        Self::Pair(err)
    }
}

impl fmt::Display for RemoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pair(err) => write!(f, "{err}"),
            Self::Unauthenticated => write!(f, "link authentication failed"),
            Self::Unreachable => write!(f, "remote link unreachable"),
            Self::Rejected => write!(f, "remote frame rejected"),
            Self::PublicBind => write!(f, "refusing an unauthenticated public bind"),
        }
    }
}

impl std::error::Error for RemoteError {}

pub(crate) fn pair_code(err: PairError) -> u8 {
    match err {
        PairError::CodeExpired => 1,
        PairError::CodeMismatch => 2,
        PairError::CodeUsed => 3,
        PairError::Revoked => 4,
        PairError::Replayed => 5,
        PairError::TimestampExpired => 6,
        PairError::Expired => 7,
        PairError::Unsigned => 8,
        PairError::BiometricRequired => 9,
        PairError::BadSignature => 10,
        PairError::OffLanDenied => 11,
        PairError::Stale => 12,
        PairError::UnknownDevice => 13,
        PairError::Invalid => 14,
        PairError::Store(_) => 15,
        PairError::Tls => 16,
        PairError::UnsupportedKey => 17,
    }
}

pub(crate) fn pair_from_code(code: u8) -> PairError {
    match code {
        1 => PairError::CodeExpired,
        2 => PairError::CodeMismatch,
        3 => PairError::CodeUsed,
        4 => PairError::Revoked,
        5 => PairError::Replayed,
        6 => PairError::TimestampExpired,
        7 => PairError::Expired,
        8 => PairError::Unsigned,
        9 => PairError::BiometricRequired,
        10 => PairError::BadSignature,
        11 => PairError::OffLanDenied,
        12 => PairError::Stale,
        13 => PairError::UnknownDevice,
        15 => PairError::Store("journal"),
        16 => PairError::Tls,
        17 => PairError::UnsupportedKey,
        _ => PairError::Invalid,
    }
}

//! ECDSA P-256 with SHA-256 device keys (decision D-17).
//!
//! A device public key is the 32-byte x-coordinate of the P-256 point (the bytes
//! of CryptoKit's `compactRepresentation`). A signature is the 64-byte `r || s`
//! form (CryptoKit's `rawRepresentation`). The two points that share an
//! x-coordinate belong to the private scalars `d` and `n - d`, so accepting
//! either parity admits only the holder of that one key. A device key may have
//! either parity: every verifier, the phone included, must try `02 || x` and
//! `03 || x` instead of letting a compact decoder pick one.

use std::sync::Arc;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use rustls::pki_types::CertificateDer;
use rustls::{
    CertificateError, DigitallySignedStruct, Error, OtherError, PeerIncompatible, SignatureScheme,
};

use super::error::PairError;

/// id-ecPublicKey followed by the prime256v1 curve name.
const P256_ALGORITHM: &[u8] = &[
    0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d,
    0x03, 0x01, 0x07,
];

/// Schemes announced to the peer. Ed25519 is listed only so that a peer from
/// before D-17 sends its certificate and is refused with a typed error. No
/// Ed25519 key or signature is ever accepted.
pub(crate) fn offered_schemes() -> Vec<SignatureScheme> {
    vec![
        SignatureScheme::ECDSA_NISTP256_SHA256,
        SignatureScheme::ED25519,
    ]
}

pub(crate) fn verify(
    public: &[u8; 32],
    message: &[u8],
    signature: &[u8; 64],
) -> Result<(), PairError> {
    let ok = [0x02u8, 0x03].into_iter().any(|parity| {
        let mut point = [0u8; 33];
        point[0] = parity;
        point[1..].copy_from_slice(public);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point.as_slice())
            .verify(message, signature)
            .is_ok()
    });
    if ok {
        Ok(())
    } else {
        Err(PairError::BadSignature)
    }
}

/// Subject public key of a P-256 certificate.
///
/// The key is read from the subjectPublicKeyInfo field only. An earlier copy of
/// the same bytes, such as one planted in the subject name, is not the device
/// key. A well-formed certificate for another key type is `UnsupportedKey`.
pub(crate) fn certificate_public(cert: &[u8]) -> Result<[u8; 32], PairError> {
    let (algorithm, bits) = subject_key(cert).ok_or(PairError::Invalid)?;
    if algorithm != P256_ALGORITHM {
        return Err(PairError::UnsupportedKey);
    }
    // No unused bits, then the uncompressed point 04 || x || y.
    if bits.len() != 66 || bits[0] != 0 || bits[1] != 0x04 {
        return Err(PairError::Invalid);
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bits[2..34]);
    Ok(key)
}

/// A refusal that [`handshake_refusal`] can recover after rustls returns it.
pub(crate) fn refusal(error: PairError) -> Error {
    Error::InvalidCertificate(match error {
        PairError::Invalid => CertificateError::BadEncoding,
        other => CertificateError::Other(OtherError(Arc::new(other))),
    })
}

/// The typed reason of a failed handshake, when this side knows one.
pub(crate) fn handshake_refusal(error: &std::io::Error) -> Option<PairError> {
    match error.get_ref()?.downcast_ref::<Error>()? {
        Error::InvalidCertificate(CertificateError::Other(other)) => {
            other.0.downcast_ref::<PairError>().copied()
        }
        // An Ed25519-only peer announces no scheme this side's key can use.
        Error::PeerIncompatible(PeerIncompatible::NoSignatureSchemesInCommon) => {
            Some(PairError::UnsupportedKey)
        }
        _ => None,
    }
}

pub(crate) fn verify_handshake_signature(
    message: &[u8],
    cert: &CertificateDer<'_>,
    dss: &DigitallySignedStruct,
    schemes: &rustls::crypto::WebPkiSupportedAlgorithms,
) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
    if dss.scheme != SignatureScheme::ECDSA_NISTP256_SHA256 {
        return Err(refusal(PairError::UnsupportedKey));
    }
    rustls::crypto::verify_tls13_signature(message, cert, dss, schemes)
}

/// The algorithm identifier and key bit string of the subjectPublicKeyInfo.
fn subject_key(cert: &[u8]) -> Option<(&[u8], &[u8])> {
    let (tag, body, rest) = read_tlv(cert)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (tag, tbs, after_tbs) = read_tlv(body)?;
    if tag != 0x30 || after_tbs.is_empty() {
        return None;
    }
    let mut cursor = tbs;
    if cursor.first() == Some(&0xa0) {
        cursor = skip_tlv(cursor)?;
    }
    // serial, signature algorithm, issuer, validity, subject
    for _ in 0..5 {
        cursor = skip_tlv(cursor)?;
    }
    let (tag, spki, _) = read_tlv(cursor)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, algorithm, spki_rest) = read_tlv(spki)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, bits, end) = read_tlv(spki_rest)?;
    if tag != 0x03 || !end.is_empty() {
        return None;
    }
    Some((algorithm, bits))
}

fn read_tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (tag, rest) = input.split_first()?;
    let (len, rest) = read_len(rest)?;
    if rest.len() < len {
        return None;
    }
    Some((*tag, &rest[..len], &rest[len..]))
}

fn read_len(input: &[u8]) -> Option<(usize, &[u8])> {
    let (first, rest) = input.split_first()?;
    if *first < 0x80 {
        return Some((*first as usize, rest));
    }
    let nbytes = (*first & 0x7f) as usize;
    if nbytes == 0 || nbytes > 3 || rest.len() < nbytes {
        return None;
    }
    let mut len = 0usize;
    for byte in &rest[..nbytes] {
        len = (len << 8) | usize::from(*byte);
    }
    let minimal = if nbytes == 1 {
        len >= 0x80
    } else {
        len >= (1usize << (8 * (nbytes - 1)))
    };
    if !minimal {
        return None;
    }
    Some((len, &rest[nbytes..]))
}

fn skip_tlv(input: &[u8]) -> Option<&[u8]> {
    let (_, _, rest) = read_tlv(input)?;
    Some(rest)
}

#[cfg(test)]
mod tests {
    use super::{P256_ALGORITHM, certificate_public};
    use crate::pairing::PairError;

    fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        let len = content.len();
        if len < 0x80 {
            out.push(len as u8);
        } else if len < 256 {
            out.extend_from_slice(&[0x81, len as u8]);
        } else {
            out.push(0x82);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        out.extend_from_slice(content);
        out
    }

    fn spki(x: u8) -> Vec<u8> {
        let mut bits = vec![0x00, 0x04];
        bits.extend_from_slice(&[x; 64]);
        tlv(
            0x30,
            &[tlv(0x30, P256_ALGORITHM), tlv(0x03, &bits)].concat(),
        )
    }

    /// A certificate whose subject holds one key while the real
    /// subjectPublicKeyInfo holds another.
    #[test]
    fn a_key_planted_in_the_subject_is_not_the_device_key() {
        let oid = tlv(0x30, P256_ALGORITHM);
        let tbs = tlv(
            0x30,
            &[
                tlv(0x02, &[0x01]),
                oid.clone(),
                tlv(0x30, &[]),
                tlv(0x30, &[]),
                tlv(0x30, &spki(0x11)),
                spki(0x22),
            ]
            .concat(),
        );
        let cert = tlv(0x30, &[tbs, oid, tlv(0x03, &[0x00])].concat());
        assert_eq!(certificate_public(&cert), Ok([0x22; 32]));
        assert_eq!(certificate_public(&cert[1..]), Err(PairError::Invalid));
    }
}

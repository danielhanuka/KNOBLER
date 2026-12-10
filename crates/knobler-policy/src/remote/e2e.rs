use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::agreement::{self, UnparsedPublicKey, agree};
use aws_lc_rs::hkdf::{HKDF_SHA256, Salt};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::pairing::{DaemonIdentity, PairError, PhoneIdentity, p256};

use super::error::{RemoteError, pair_from_code};

/// Length-prefixed frame. The direct path and the relay use the same limit.
const FRAME_LIMIT: usize = 64 * 1024 + 256;

pub trait Frame {
    fn write_frame(&mut self, bytes: &[u8]) -> Result<(), RemoteError>;
    fn read_frame(&mut self) -> Result<Vec<u8>, RemoteError>;
}

pub fn write_framed(mut sink: impl std::io::Write, bytes: &[u8]) -> Result<(), RemoteError> {
    if bytes.is_empty() || bytes.len() > FRAME_LIMIT {
        return Err(PairError::Invalid.into());
    }
    let len = u32::try_from(bytes.len()).map_err(|_| RemoteError::Pair(PairError::Invalid))?;
    sink.write_all(&len.to_be_bytes())
        .map_err(|_| RemoteError::Rejected)?;
    sink.write_all(bytes).map_err(|_| RemoteError::Rejected)?;
    sink.flush().map_err(|_| RemoteError::Rejected)?;
    Ok(())
}

pub fn read_framed(mut source: impl std::io::Read) -> Result<Vec<u8>, RemoteError> {
    let mut len_buf = [0u8; 4];
    source
        .read_exact(&mut len_buf)
        .map_err(|_| RemoteError::Rejected)?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > FRAME_LIMIT {
        return Err(PairError::Invalid.into());
    }
    let mut body = vec![0u8; len];
    source
        .read_exact(&mut body)
        .map_err(|_| RemoteError::Rejected)?;
    Ok(body)
}

/// Phone-to-Mac and Mac-to-phone keys. Private material is wiped on drop.
pub struct Crypter {
    send: [u8; 32],
    recv: [u8; 32],
    send_counter: u64,
    recv_counter: u64,
    last_plain: Option<Vec<u8>>,
    last_sealed: Option<Vec<u8>>,
}

impl Drop for Crypter {
    fn drop(&mut self) {
        self.send.zeroize();
        self.recv.zeroize();
    }
}

impl Crypter {
    pub fn seal(&mut self, plain: &[u8]) -> Result<Vec<u8>, RemoteError> {
        let counter = self
            .send_counter
            .checked_add(1)
            .ok_or(RemoteError::Rejected)?;
        let frame = seal_with(&self.send, counter, plain)?;
        self.send_counter = counter;
        self.last_plain = Some(plain.to_vec());
        self.last_sealed = Some(frame.clone());
        Ok(frame)
    }

    pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, RemoteError> {
        let counter = frame_counter(frame)?;
        if counter != self.recv_counter.saturating_add(1) {
            return Err(RemoteError::Rejected);
        }
        let plain = open_with(&self.recv, frame)?;
        self.recv_counter = counter;
        Ok(plain)
    }

    pub fn last_plain(&self) -> Option<&[u8]> {
        self.last_plain.as_deref()
    }

    pub fn last_sealed(&self) -> Option<&[u8]> {
        self.last_sealed.as_deref()
    }
}

/// Authenticated phone hello. The caller decides revocation, expiry and
/// off-LAN from the journal before parsing this frame. A refused device is
/// dropped before [`finish_mac`] and before any command is read.
pub struct PhoneHello {
    pub public: [u8; 32],
    eph: [u8; 32],
    signature: [u8; 64],
}

/// Parse a hello that was already read. A refusal decided from the journal
/// drops the frame instead of calling this.
pub fn hello_from_frame(hello: &[u8], mac_public: &[u8; 32]) -> Result<PhoneHello, RemoteError> {
    if let Some(err) = nak_error(hello) {
        return Err(err);
    }
    let phone = parse_phone_hello(hello)?;
    verify_sig(
        &phone.public,
        &phone_transcript_parts(&phone.public, mac_public, &phone.eph),
        &phone.signature,
    )?;
    Ok(phone)
}

pub fn finish_mac(
    send: &mut impl Frame,
    mac: &DaemonIdentity,
    phone: &PhoneHello,
) -> Result<Crypter, RemoteError> {
    let (private, mac_eph) = ephemeral()?;
    let transcript = mac_transcript(&phone.public, &mac.public(), &phone.eph, &mac_eph);
    let signature = mac
        .key()
        .sign(&transcript)
        .map_err(|_| RemoteError::Pair(PairError::Invalid))?;
    let mut reply = b"KH1M".to_vec();
    reply.extend_from_slice(&mac_eph);
    reply.extend_from_slice(&signature);
    send.write_frame(&reply)?;
    derive_mac(&private, phone, &mac.public(), &mac_eph)
}

pub fn reject_phone(send: &mut impl Frame, err: PairError) -> Result<(), RemoteError> {
    let mut nak = b"NAK1".to_vec();
    nak.push(super::error::pair_code(err));
    send.write_frame(&nak)
}

pub fn open_as_phone(
    send: &mut impl Frame,
    recv: &mut impl Frame,
    phone: &PhoneIdentity,
    mac_public: &[u8; 32],
) -> Result<Crypter, RemoteError> {
    let (private, phone_eph) = ephemeral()?;
    let claimed = PhoneHello {
        public: phone.device_public(),
        eph: phone_eph,
        signature: phone
            .sign_device(&phone_transcript_parts(
                &phone.device_public(),
                mac_public,
                &phone_eph,
            ))
            .map_err(|_| RemoteError::Pair(PairError::Invalid))?,
    };
    let mut hello = b"KH1P".to_vec();
    hello.extend_from_slice(&claimed.public);
    hello.extend_from_slice(&claimed.eph);
    hello.extend_from_slice(&claimed.signature);
    send.write_frame(&hello)?;
    let reply = recv.read_frame()?;
    if let Some(err) = nak_error(&reply) {
        return Err(err);
    }
    let mac_hello = parse_mac_hello(&reply)?;
    verify_sig(
        mac_public,
        &mac_transcript(&claimed.public, mac_public, &claimed.eph, &mac_hello.eph),
        &mac_hello.signature,
    )?;
    derive_phone(&private, &claimed, mac_public, &mac_hello.eph)
}

struct MacHello {
    eph: [u8; 32],
    signature: [u8; 64],
}

fn parse_phone_hello(bytes: &[u8]) -> Result<PhoneHello, RemoteError> {
    if bytes.len() != 4 + 32 + 32 + 64 || &bytes[..4] != b"KH1P" {
        return Err(RemoteError::Rejected);
    }
    let mut public = [0u8; 32];
    let mut eph = [0u8; 32];
    let mut signature = [0u8; 64];
    public.copy_from_slice(&bytes[4..36]);
    eph.copy_from_slice(&bytes[36..68]);
    signature.copy_from_slice(&bytes[68..132]);
    Ok(PhoneHello {
        public,
        eph,
        signature,
    })
}

fn nak_error(bytes: &[u8]) -> Option<RemoteError> {
    if bytes.len() == 5 && &bytes[..4] == b"NAK1" {
        Some(RemoteError::Pair(pair_from_code(bytes[4])))
    } else {
        None
    }
}

fn parse_mac_hello(bytes: &[u8]) -> Result<MacHello, RemoteError> {
    if bytes.len() != 4 + 32 + 64 || &bytes[..4] != b"KH1M" {
        return Err(RemoteError::Rejected);
    }
    let mut eph = [0u8; 32];
    let mut signature = [0u8; 64];
    eph.copy_from_slice(&bytes[4..36]);
    signature.copy_from_slice(&bytes[36..100]);
    Ok(MacHello { eph, signature })
}

fn phone_transcript_parts(
    phone_pub: &[u8; 32],
    mac_pub: &[u8; 32],
    phone_eph: &[u8; 32],
) -> Vec<u8> {
    let mut out = b"KNOBLER remote-e2e phone-hello v1\0".to_vec();
    out.extend_from_slice(phone_pub);
    out.extend_from_slice(mac_pub);
    out.extend_from_slice(phone_eph);
    out
}

fn mac_transcript(
    phone_pub: &[u8; 32],
    mac_pub: &[u8; 32],
    phone_eph: &[u8; 32],
    mac_eph: &[u8; 32],
) -> Vec<u8> {
    let mut out = b"KNOBLER remote-e2e mac-hello v1\0".to_vec();
    out.extend_from_slice(phone_pub);
    out.extend_from_slice(mac_pub);
    out.extend_from_slice(phone_eph);
    out.extend_from_slice(mac_eph);
    out
}

fn verify_sig(public: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> Result<(), RemoteError> {
    p256::verify(public, message, signature).map_err(RemoteError::Pair)
}

fn ephemeral() -> Result<(agreement::PrivateKey, [u8; 32]), RemoteError> {
    let private =
        agreement::PrivateKey::generate(&agreement::X25519).map_err(|_| RemoteError::Rejected)?;
    let public = private
        .compute_public_key()
        .map_err(|_| RemoteError::Rejected)?;
    let bytes = public.as_ref();
    if bytes.len() != 32 {
        return Err(RemoteError::Rejected);
    }
    let mut eph = [0u8; 32];
    eph.copy_from_slice(bytes);
    Ok((private, eph))
}

fn derive_mac(
    private: &agreement::PrivateKey,
    phone: &PhoneHello,
    mac_pub: &[u8; 32],
    mac_eph: &[u8; 32],
) -> Result<Crypter, RemoteError> {
    let (p2m, m2p) = derive_keys(
        private,
        &phone.eph,
        &phone.public,
        mac_pub,
        &phone.eph,
        mac_eph,
    )?;
    Ok(Crypter {
        send: m2p,
        recv: p2m,
        send_counter: 0,
        recv_counter: 0,
        last_plain: None,
        last_sealed: None,
    })
}

fn derive_phone(
    private: &agreement::PrivateKey,
    phone: &PhoneHello,
    mac_pub: &[u8; 32],
    mac_eph: &[u8; 32],
) -> Result<Crypter, RemoteError> {
    let (p2m, m2p) = derive_keys(
        private,
        mac_eph,
        &phone.public,
        mac_pub,
        &phone.eph,
        mac_eph,
    )?;
    Ok(Crypter {
        send: p2m,
        recv: m2p,
        send_counter: 0,
        recv_counter: 0,
        last_plain: None,
        last_sealed: None,
    })
}

fn derive_keys(
    private: &agreement::PrivateKey,
    peer_eph: &[u8; 32],
    phone_pub: &[u8; 32],
    mac_pub: &[u8; 32],
    phone_eph: &[u8; 32],
    mac_eph: &[u8; 32],
) -> Result<([u8; 32], [u8; 32]), RemoteError> {
    let peer = UnparsedPublicKey::new(&agreement::X25519, peer_eph.as_slice());
    let mut shared = agree(private, peer, RemoteError::Rejected, |secret| {
        Ok(secret.to_vec())
    })?;
    let mut salt_input = b"KNOBLER remote-e2e keys v1\0".to_vec();
    salt_input.extend_from_slice(phone_pub);
    salt_input.extend_from_slice(mac_pub);
    salt_input.extend_from_slice(phone_eph);
    salt_input.extend_from_slice(mac_eph);
    let salt_bytes = Sha256::digest(&salt_input);
    let salt = Salt::new(HKDF_SHA256, &salt_bytes);
    let prk = salt.extract(&shared);
    shared.zeroize();
    let mut p2m = [0u8; 32];
    let mut m2p = [0u8; 32];
    prk.expand(&[b"knobler-remote-phone-to-mac-v1"], &AES_256_GCM)
        .map_err(|_| RemoteError::Rejected)?
        .fill(&mut p2m)
        .map_err(|_| RemoteError::Rejected)?;
    prk.expand(&[b"knobler-remote-mac-to-phone-v1"], &AES_256_GCM)
        .map_err(|_| RemoteError::Rejected)?
        .fill(&mut m2p)
        .map_err(|_| RemoteError::Rejected)?;
    Ok((p2m, m2p))
}

fn seal_with(key: &[u8; 32], counter: u64, plain: &[u8]) -> Result<Vec<u8>, RemoteError> {
    let nonce_bytes = nonce(counter);
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| RemoteError::Rejected)?;
    let aead = LessSafeKey::new(unbound);
    let mut body = plain.to_vec();
    aead.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce_bytes),
        Aad::from(nonce_bytes),
        &mut body,
    )
    .map_err(|_| RemoteError::Rejected)?;
    let mut frame = Vec::with_capacity(1 + 8 + body.len());
    frame.push(2);
    frame.extend_from_slice(&counter.to_be_bytes());
    frame.extend_from_slice(&body);
    if frame.len() > FRAME_LIMIT {
        return Err(PairError::Invalid.into());
    }
    Ok(frame)
}

fn open_with(key: &[u8; 32], frame: &[u8]) -> Result<Vec<u8>, RemoteError> {
    let counter = frame_counter(frame)?;
    let nonce_bytes = nonce(counter);
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| RemoteError::Rejected)?;
    let aead = LessSafeKey::new(unbound);
    let mut body = frame[9..].to_vec();
    let plain = aead
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(nonce_bytes),
            &mut body,
        )
        .map_err(|_| RemoteError::Rejected)?;
    Ok(plain.to_vec())
}

fn frame_counter(frame: &[u8]) -> Result<u64, RemoteError> {
    if frame.len() < 1 + 8 + 16 || frame[0] != 2 {
        return Err(RemoteError::Rejected);
    }
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&frame[1..9]);
    let counter = u64::from_be_bytes(raw);
    if counter == 0 {
        return Err(RemoteError::Rejected);
    }
    Ok(counter)
}

fn nonce(counter: u64) -> [u8; 12] {
    let mut out = [0u8; 12];
    out[4..].copy_from_slice(&counter.to_be_bytes());
    out
}

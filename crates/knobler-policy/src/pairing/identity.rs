use std::fmt;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use zeroize::Zeroize;

use super::codec::{
    MAX_PAYLOAD, approval_bytes, code_hash, confirm_bytes, message_bytes, request_bytes,
    valid_device_id,
};
use super::error::PairError;
pub(crate) use super::p256::verify;
use super::registry::{ApprovalProof, DeviceMessage, IssuedOffer, PairConfirm, PairRequest};
use super::tls::TlsIdentity;

/// ECDSA P-256 key generated for one device. The private key is the PKCS#8
/// encoding the caller would otherwise have unwrapped from the Keychain. It is
/// wiped on drop and is not written to the journal. [`DeviceKey::public`] is the
/// x-coordinate of the public point.
pub struct DeviceKey {
    pkcs8: Vec<u8>,
    public: [u8; 32],
}

impl Drop for DeviceKey {
    fn drop(&mut self) {
        self.pkcs8.zeroize();
    }
}

impl fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceKey")
            .field("public", &super::codec::hex(&self.public))
            .finish()
    }
}

impl DeviceKey {
    pub fn generate() -> Result<Self, PairError> {
        let rng = SystemRandom::new();
        let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| PairError::Invalid)?;
        let mut key = Self {
            pkcs8: document.as_ref().to_vec(),
            public: [0u8; 32],
        };
        let parsed = key.pair()?;
        // The uncompressed point is 04 || x || y.
        let x = parsed
            .public_key()
            .as_ref()
            .get(1..33)
            .ok_or(PairError::Invalid)?;
        key.public.copy_from_slice(x);
        Ok(key)
    }

    fn pair(&self) -> Result<EcdsaKeyPair, PairError> {
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &self.pkcs8)
            .map_err(|_| PairError::Invalid)
    }

    pub fn public(&self) -> [u8; 32] {
        self.public
    }

    pub(crate) fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    pub fn sign(&self, message: &[u8]) -> Result<[u8; 64], PairError> {
        let signature = self
            .pair()?
            .sign(&SystemRandom::new(), message)
            .map_err(|_| PairError::Invalid)?;
        let bytes = signature.as_ref();
        let mut out = [0u8; 64];
        if bytes.len() != 64 {
            return Err(PairError::Invalid);
        }
        out.copy_from_slice(bytes);
        Ok(out)
    }
}

/// The Mac side of a pair. The daemon supplies this key from the Keychain.
pub struct DaemonIdentity {
    id: String,
    key: DeviceKey,
}

impl DaemonIdentity {
    pub fn generate(id: &str) -> Result<Self, PairError> {
        if !valid_device_id(id) {
            return Err(PairError::Invalid);
        }
        Ok(Self {
            id: id.to_owned(),
            key: DeviceKey::generate()?,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn public(&self) -> [u8; 32] {
        self.key.public()
    }

    pub(crate) fn key(&self) -> &DeviceKey {
        &self.key
    }

    /// TLS certificate derived from the device key. There is no CA.
    pub fn tls(&self, not_after: u64) -> Result<TlsIdentity, PairError> {
        TlsIdentity::issue(&self.id, &self.key, not_after)
    }

    pub(crate) fn random_bytes(dest: &mut [u8]) -> Result<(), PairError> {
        use aws_lc_rs::rand::SecureRandom;
        SystemRandom::new()
            .fill(dest)
            .map_err(|_| PairError::Invalid)
    }
}

/// The phone side: a device key for the channel, and a distinct Secure Enclave
/// key that signs high-risk approvals only after a biometric check.
pub struct PhoneIdentity {
    id: String,
    device: DeviceKey,
    se: DeviceKey,
}

impl PhoneIdentity {
    pub fn generate(id: &str) -> Result<Self, PairError> {
        if !valid_device_id(id) {
            return Err(PairError::Invalid);
        }
        let device = DeviceKey::generate()?;
        let se = DeviceKey::generate()?;
        if device.public() == se.public() {
            return Err(PairError::Invalid);
        }
        Ok(Self {
            id: id.to_owned(),
            device,
            se,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn device_public(&self) -> [u8; 32] {
        self.device.public()
    }

    pub fn se_public(&self) -> [u8; 32] {
        self.se.public()
    }

    pub fn tls(&self, not_after: u64) -> Result<TlsIdentity, PairError> {
        TlsIdentity::issue(&self.id, &self.device, not_after)
    }

    pub fn approval_signing_bytes(
        &self,
        plan_digest: [u8; 32],
        revision: u64,
        expires_at: u64,
    ) -> Vec<u8> {
        approval_bytes(&plan_digest, revision, expires_at, &self.id)
    }

    /// Sign an arbitrary message with the device key. This cannot produce an
    /// approval: approvals are verified under the Secure Enclave key.
    pub fn sign_device(&self, message: &[u8]) -> Result<[u8; 64], PairError> {
        self.device.sign(message)
    }

    pub fn pairing_request(&self, offer: &IssuedOffer) -> Result<PairRequest, PairError> {
        let message = request_bytes(
            &self.id,
            &self.device.public(),
            &self.se.public(),
            &offer.code,
            offer.code_expires_at,
            &offer.mac_id,
            &offer.mac_public,
        );
        Ok(PairRequest {
            device_id: self.id.clone(),
            device_public: self.device.public(),
            se_public: self.se.public(),
            code: offer.code.clone(),
            code_expires_at: offer.code_expires_at,
            mac_id: offer.mac_id.clone(),
            mac_public: offer.mac_public,
            signature: self.device.sign(&message)?,
        })
    }

    pub fn verify_confirm(
        &self,
        offer: &IssuedOffer,
        confirm: &PairConfirm,
    ) -> Result<(), PairError> {
        if confirm.device_id != self.id
            || confirm.device_public != self.device.public()
            || confirm.se_public != self.se.public()
            || confirm.mac_id != offer.mac_id
            || confirm.mac_public != offer.mac_public
        {
            return Err(PairError::BadSignature);
        }
        let message = confirm_bytes(
            &code_hash(&offer.code),
            confirm.trust_expires_at,
            &confirm.device_id,
            &confirm.device_public,
            &confirm.se_public,
            &confirm.mac_id,
            &confirm.mac_public,
        );
        verify(&confirm.mac_public, &message, &confirm.signature)
    }

    pub fn sign_message(
        &self,
        recipient_id: &str,
        seq: u64,
        sent_at: u64,
        payload: &[u8],
    ) -> Result<DeviceMessage, PairError> {
        if payload.len() > MAX_PAYLOAD || !valid_device_id(recipient_id) || seq == 0 {
            return Err(PairError::Invalid);
        }
        let message = message_bytes(&self.id, recipient_id, seq, sent_at, payload);
        Ok(DeviceMessage {
            device_id: self.id.clone(),
            recipient_id: recipient_id.to_owned(),
            seq,
            sent_at,
            payload: payload.to_vec(),
            signature: self.device.sign(&message)?,
        })
    }

    /// Sign a high-risk approval. The Secure Enclave key is used only when
    /// `biometric` is true, which stands in for a successful Face ID or Touch ID
    /// check on the device that holds the key.
    pub fn sign_approval(
        &self,
        plan_digest: [u8; 32],
        revision: u64,
        expires_at: u64,
        biometric: bool,
    ) -> Result<ApprovalProof, PairError> {
        if !biometric {
            return Err(PairError::BiometricRequired);
        }
        let message = approval_bytes(&plan_digest, revision, expires_at, &self.id);
        Ok(ApprovalProof {
            plan_digest,
            revision,
            expires_at,
            device_id: self.id.clone(),
            biometric: true,
            signature: Some(self.se.sign(&message)?),
        })
    }
}

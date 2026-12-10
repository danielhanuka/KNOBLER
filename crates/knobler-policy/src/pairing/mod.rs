//! Device pairing at the daemon boundary.
//!
//! The phone and the Mac authenticate with distinct ECDSA P-256 device keys (D-17). A
//! short-lived pairing code binds the two keys on the approved LAN. After that,
//! requests carry a monotonic sequence and a timestamp, and high-risk approvals
//! must be signed by the phone's Secure Enclave key over the plan digest,
//! revision and expiry. Private keys are never written to the journal.
//!
//! Off-LAN transport is refused unless the owner recorded `device.off_lan` for
//! that device. Pairing itself is always LAN-only. TLS 1.3 uses a certificate
//! derived from the device key and pins that key; there is no certificate authority.
//! A public key on the wire is the 32-byte x-coordinate and a signature is the
//! 64-byte `r || s`. A peer with any other key type, Ed25519 included, is refused
//! with [`PairError::UnsupportedKey`] and must pair again.

mod codec;
mod error;
mod identity;
mod lan;
pub(crate) mod p256;
mod registry;
mod tls;

pub use error::PairError;
pub use identity::{DaemonIdentity, DeviceKey, PhoneIdentity};
pub use lan::is_approved_lan;
pub use registry::{
    ApprovalProof, DeviceMessage, IssuedOffer, PairConfirm, PairRequest, PairingRegistry,
};
pub use tls::{LanConn, PinnedPeer, TlsIdentity, accept_mutual, bind_approved_lan, connect_mutual};

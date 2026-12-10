//! Off-LAN link between the Mac and a paired phone.
//!
//! Direct mutual TLS is tried first. If that socket is down and the owner has
//! allowed `device.off_lan`, the phone falls back to an owner-hosted relay.
//! The relay authenticates the paired keys and copies frames. Those frames are
//! an X25519 + AES-GCM session between the two devices, so the relay operator
//! sees ciphertext and the endpoint public keys, not approval or STOP text.
//!
//! iroh is the measured candidate in `evidence/T36/ADR.md`. It is not linked:
//! its tree pulls Unicode-3.0 and CDLA-Permissive-2.0, which are outside the
//! dependency allow-list. QUIC hole punching stays on that owner procedure.
//!
//! Approval and STOP are ordinary paired-device messages. They are accepted
//! only after the handshake, never as TLS 0-RTT. Replay, revocation, expiry
//! and the off-LAN flag are the pairing journal's checks.

mod e2e;
mod error;
mod pipe;
mod record;
mod relay;
mod session;

pub use error::RemoteError;
pub use relay::HostedRelay;
pub use session::{
    DaemonClock, DialPlan, DirectListener, LinkEvent, MacCmd, MacServe, PLAINTEXT_MARKER, PathKind,
    PhoneSession, PlanBinding, RelayService, RunGate, serve_direct, serve_relay, unix_now,
};

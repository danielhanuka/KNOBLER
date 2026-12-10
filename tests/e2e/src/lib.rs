//! End-to-end suites for KNOBLER (T21).
//!
//! `daemon_clients` drives the real `knoblerd` with two distinct transports —
//! the native Unix socket used by the Mac app and the authenticated loopback
//! WebSocket used by the web client. Direct engine tests are not substitutes
//! for the real-daemon approval, dispatch and emergency-STOP acceptance flows.

/// Package name.
pub const NAME: &str = "knobler-e2e";

//! Provenance tags, the quarantined reader and privileged-sink checks (SEC-03).
//!
//! The reader assigns a tag from the channel the bytes arrived on. Content cannot
//! name its own origin, clear its taint bit, mint a grant or become instructions
//! for a child agent. Child agents receive tainted values on a separate data
//! channel. A tainted value that reaches a shell, network egress, the credential
//! store or `git push` is `Ask`, the same rule as [`crate::authorize`].

mod channel;
mod grant;
mod reader;
mod sink;
mod tag;

pub use channel::{ChildHandoff, open_child};
pub use grant::reject_grant_mint;
pub use reader::{Quarantine, Source};
pub use sink::{SinkScreen, screen_privileged_sinks};
pub use tag::{Origin, Provenance, TaggedValue, any_tainted};

use knobler_store::{Change, EntityType, Hash, Store};
use sha2::{Digest, Sha256};

/// A taint decision could not be recorded, or the instruction channel was refused.
#[derive(Debug)]
pub enum Error {
    Store(knobler_store::Error),
    /// Instructions were tainted, or they quoted a tainted data value in full.
    TaintedInstruction,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => error.fmt(f),
            Self::TaintedInstruction => {
                write!(f, "tainted value refused as child instructions")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<knobler_store::Error> for Error {
    fn from(error: knobler_store::Error) -> Self {
        Self::Store(error)
    }
}

pub(super) fn journal(
    store: &mut Store,
    project: &str,
    check_id: &str,
    now: u64,
    kind: &str,
    payload: &str,
) -> knobler_store::Result<()> {
    // Oversized payloads would become attachments and break the equality check
    // below; journal a fixed-size digest of them instead.
    let shortened;
    let payload = if payload.len() > knobler_store::INLINE_LIMIT {
        shortened = format!(
            "{} oversized len={} sha256={}",
            kind,
            payload.len(),
            hex_bytes(&sha256_bytes(payload.as_bytes()))
        );
        shortened.as_str()
    } else {
        payload
    };
    let at = now.to_string();
    let operation = format!("policy.taint/{check_id}");
    let event = store.append(Change {
        project_id: project,
        entity_type: EntityType::PolicyDecision,
        entity_id: check_id,
        expected_rev: 0,
        kind,
        at: &at,
        causation_op_id: &operation,
        complete_step: false,
        payload: payload.as_bytes(),
        search_text: None,
    })?;
    if event.entity_type != "policy_decision"
        || event.entity_id != check_id
        || event.kind != kind
        || event.at != at
        || event.payload != knobler_store::Payload::Inline(payload.as_bytes().to_vec())
    {
        return Err(knobler_store::Error::Invalid("policy check ID reused"));
    }
    Ok(())
}

pub(super) fn sha256_bytes(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

pub(super) fn hex_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

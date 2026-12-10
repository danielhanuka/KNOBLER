//! knobler-providers: the adapter kit (ORC-13). A manifest plus shared plumbing is an adapter.

pub mod adapter;
pub mod classify;
pub mod contract;
pub mod manifest;
pub mod policy;
pub mod recording;
pub mod redact;

use knobler_proto::{
    ErrorKind, ProviderCapabilities, ProviderEvent, ProviderHealth, ProviderTurn, QuotaStatus,
    ResumeSpec, SessionRef, SessionSpec,
};

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-providers";

/// The ProviderAdapter contract of docs/CONTRACTS.md as a trait, so one suite covers the live
/// adapter, the replay adapter and the sim provider.
pub trait Provider {
    fn capabilities(&self) -> ProviderCapabilities;
    fn health(&self) -> ProviderHealth;
    fn quota_status(&self) -> QuotaStatus;
    fn start_session(&mut self, spec: SessionSpec) -> Result<SessionRef, ErrorKind>;
    fn send(&mut self, turn: ProviderTurn) -> Result<(), ErrorKind>;
    /// Events up to the end of the turn (live adapters wait for it, bounded by a timeout).
    fn stream_events(&mut self) -> Vec<ProviderEvent>;
    fn cancel(&mut self) -> Result<(), ErrorKind>;
    fn resume(&mut self, spec: ResumeSpec) -> Result<(), ErrorKind>;
    fn has_grants(&self) -> bool;
    /// How many times the provider process was started; a quota error must not raise it.
    fn spawn_count(&self) -> usize;
}

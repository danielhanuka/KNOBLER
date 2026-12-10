//! Technology intelligence (LRN-04).
//!
//! Conditional polling watches pinned upstreams, licenses, provider terms,
//! NVD and GHSA advisories, package registries and arXiv. Deterministic filters
//! run before any summary. A decision change is evaluated in an isolated git
//! worktree and reported in Hebrew. The phone is alerted only when that
//! decision token changes. A provider CLI upgrade replays recorded sessions
//! before the new version can be adopted. Summaries go through the quarantined
//! reader and do not gain write, shell or network capability.

mod brief;
mod catalog;
mod document;
mod engine;
mod evaluate;
mod filter;
mod poll;
mod reader;
mod replay;
mod state;
mod types;

pub use brief::iso_week;
pub use catalog::{Pin, PinCatalog};
pub use document::feed_document;
pub use engine::{ChangeReport, CycleReport, HebrewBrief, Intel, PhoneAlert, PinFault};
pub use poll::{HttpTransport, PollResponse, ScriptedPage, ScriptedTransport, Transport};
pub use reader::{QuarantineSummary, summarize};
pub use replay::{MapReplay, NoReplay, RecordedSession, Replay, ReplayScript};
pub use types::{Finding, FindingClass, IntelError, SourceKind, sha256_hex};

//! knobler-context: context packs (ORC-12, architecture decision A19).
//!
//! For every dispatched step KNOBLER builds a deterministic, budgeted bundle:
//! the approved step, the failing evidence, prior decisions from memory and
//! file and symbol excerpts ranked from a rebuildable repository index. The
//! bundle is a KCP [`knobler_proto::ContextPack`] whose digest is recorded in
//! the dispatch receipt ([`PackReceipt`]). Every adapter receives the same
//! pack ([`deliver`]); tainted items (repository content, tool output,
//! evidence) only travel on the data channel.
//!
//! Determinism: the pack is a pure function of the step, the repository
//! content, the visible decisions, the evidence and the budget. Ordering is
//! always explicit (sorted paths, integer scores with path tie-breaks); no
//! clock, randomness, hash-map iteration order or floating point reaches the
//! digest.
//!
//! The feature remains off ([`feature::Feature`]) until authenticated
//! gate-runner session evidence can support a token comparison showing fewer
//! input tokens without lower verified completion. Caller-supplied benchmark
//! labels and counters are diagnostic only.

pub mod bench;
pub mod decisions;
pub mod deliver;
pub mod digest;
pub mod feature;
pub mod index;
pub mod pack;
pub mod rank;
pub mod symbols;
pub mod terms;
pub mod tokens;

pub use bench::SessionSource;
pub use decisions::{Decision, DecisionSource, MemoryDecisions};
pub use deliver::{AdapterProfile, Channel, Delivery, Transport};
pub use feature::{Feature, FeatureDecision};
pub use index::{IndexOptions, RefreshStats, RepoIndex};
pub use pack::{
    Budget, BuiltPack, Evidence, PackError, PackReceipt, StepSpec, build_pack, verify_digest,
};

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-context";

/// Version tag of the canonical pack encoding that the digest covers.
pub const PACK_FORMAT: &str = "knobler-context-pack/1";

#[cfg(test)]
mod tests {
    #[test]
    fn skeleton_links() {
        assert_eq!(super::NAME, "knobler-context");
    }
}

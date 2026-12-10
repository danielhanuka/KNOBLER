//! knobler-manager: the Manager proposes, policy authorizes, the gate runner decides DONE.
//!
//! ORC-01, ORC-02 and ORC-09 (Hebrew intake, the selected executor, cross-family critique)
//! live in [`manager`]. Nothing there writes a worktree or dispatches before the owner
//! approves the exact plan revision.
//!
//! ORC-04, ORC-10 and LRN-03 (rule routing, cascade, race, statistics) live in [`routing`].
//!
//! ORC-03 and ORC-04 (scoped parallel specialists, the merge queue, provider handoff)
//! live in [`orchestrate`]. A specialist finishing does not mark a step done; only a gate
//! pass on the up-to-date integration branch does.

pub mod confine;
pub mod critique;
pub mod handoff;
pub mod intake;
pub mod manager;
pub mod models;
pub mod orchestrate;
pub mod plan;
pub mod queue;
pub mod quota;
pub mod routines;
pub mod routing;
mod sha256;
pub mod sim;
pub mod tree;

pub use sha256::hex as sha256_hex;

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-manager";

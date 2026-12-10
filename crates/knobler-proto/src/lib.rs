//! Generated KCP v0 wire types and dependency-free JSON codec.

mod generated;
pub mod json;

pub use generated::*;
pub use json::{Object, Value, Wire};

/// Crate name, used by the skeleton smoke test.
pub const NAME: &str = "knobler-proto";

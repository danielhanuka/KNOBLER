//! Versioned global and project harness registry.
//!
//! KNOBLER files under the global root (`~/.knobler/harness/`) and the project
//! root (`<project>/.knobler/`) are the source of truth. The effective manifest
//! is their ordered merge. Every dispatch pins that manifest's digest in a
//! journal receipt.
//!
//! A skill or a hook is active only after every test it declares has passed
//! against its current bytes. Changing the entry or a bound test runs those
//! tests again. A failure leaves the entry inactive.
//!
//! Hook execution is decided by [`decide_hook`] from the structured hook record
//! and that activation result. Instruction files, skill bodies and text supplied
//! at dispatch are reported as ignored directives. They are not an input to the
//! decision.

//! [`Registry::compile`] renders the same harness into one adapter's native
//! files ([`Target`]) and reports what that adapter cannot enforce.

mod activate;
mod compile;
mod constraint;
mod dispatch;
mod hooks;
mod import;
mod manifest;
mod model;
mod parse;
mod registry;
mod scan;
mod target;

pub const NAME: &str = "knobler-harness";

pub use activate::{ReconcileReport, Rejection, SubjectRef, TestExecution};
pub use compile::{
    Boundary, Compilation, CompileRequest, EnforcedBy, Finding, Materialized, OutFile, Purpose,
};
pub use constraint::{Body, Constraint, Effect, Severity};
pub use dispatch::{DispatchOutcome, DispatchReceipt, DispatchRequest, receipt_digest};
pub use hooks::{GateReport, HookDecision, HookDeny, HookView, IgnoredDirective, decide_hook};
pub use import::{ImportReport, import_repository};
pub use manifest::{EffectiveEntry, EffectiveManifest, SourceManifest, SourceView};
pub use model::{Error, Kind, LoadError, Result, SCHEMA_VERSION, Scope};
pub use registry::{CompiledDispatch, ReadyDispatch, Registry};
pub use target::{Feature, Layout, Target};

#[cfg(test)]
mod tests {
    #[test]
    fn skeleton_links() {
        assert_eq!(super::NAME, "knobler-harness");
    }
}

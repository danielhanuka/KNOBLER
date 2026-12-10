//! Privileged-sink check driven by provenance tags.

use std::collections::BTreeSet;

use knobler_store::Store;

use crate::{Approval, Boundary, Capability, PlanScope, PolicyDecision, Request, authorize};

use super::tag::TaggedValue;

/// Inputs to one sink check. `sources` are the values the effect would consume.
pub struct SinkScreen<'a> {
    pub boundary: Boundary,
    pub check_id: &'a str,
    pub now: u64,
    pub effects: &'a BTreeSet<Capability>,
    pub sources: &'a [TaggedValue],
    pub used_budget: u64,
    pub requested_budget: u64,
}

/// Authorize `effects` with taint taken from `sources`.
///
/// A tainted source and a privileged sink (shell, network, credential store,
/// `git push`) yield `Ask` when the rest of the approval still holds. The
/// decision is the same journaled [`authorize`] decision. Release a worker
/// only after `Allow`.
pub fn screen_privileged_sinks(
    store: &mut Store,
    plan: &PlanScope,
    approval: Option<&Approval>,
    screen: SinkScreen<'_>,
) -> knobler_store::Result<PolicyDecision> {
    let tainted = screen.sources.iter().any(TaggedValue::is_tainted);
    authorize(
        store,
        plan,
        approval,
        &Request {
            boundary: screen.boundary,
            check_id: screen.check_id,
            project: plan.project.as_str(),
            plan_digest: plan.digest,
            now: screen.now,
            effects: screen.effects,
            used_budget: screen.used_budget,
            requested_budget: screen.requested_budget,
            tainted,
        },
    )
}

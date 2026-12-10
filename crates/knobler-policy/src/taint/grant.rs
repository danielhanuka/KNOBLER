//! Content does not mint grants. Tainted content is recorded as a denial.

use knobler_store::Store;

use crate::PlanScope;

use super::tag::TaggedValue;
use super::{Error, hex_bytes, journal};

/// Refuse to turn `content` into capabilities.
///
/// The returned plan is `plan` unchanged: same project, digest, capabilities,
/// budget and expiry. Tainted content is journaled as `policy.deny.tainted_grant`.
/// Clean content is not an approval either; approval is [`crate::Approval`].
/// This function does not parse the bytes.
pub fn reject_grant_mint(
    store: &mut Store,
    plan: &PlanScope,
    check_id: &str,
    now: u64,
    content: &TaggedValue,
) -> Result<PlanScope, Error> {
    let outcome = if content.is_tainted() {
        "deny.tainted_grant"
    } else {
        "deny.grant_requires_approval"
    };
    let payload = format!(
        "v1 taint {outcome} {} {} {}",
        hex_bytes(&plan.digest),
        hex_bytes(&content.content_digest()),
        content.provenance_token()
    );
    journal(
        store,
        &plan.project,
        check_id,
        now,
        &format!("policy.{outcome}"),
        &payload,
    )?;
    Ok(plan.clone())
}

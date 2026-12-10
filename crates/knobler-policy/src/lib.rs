//! Daemon-side authorization for proposed worker effects.
//!
//! Use the current daemon-owned plan, approval and budget usage at each boundary.
//! The caller serializes authorization with budget reservation and worker release,
//! and applies the approved scope through OS confinement before releasing a worker.
//! Untrusted web pages, files, tool output and issue text are tagged in [`taint`];
//! those tags, not the bytes, decide whether a value may reach a privileged sink.

use std::{
    collections::BTreeSet,
    path::{Component, Path},
};

use knobler_store::{Change, EntityType, Hash, Store};
use sha2::{Digest, Sha256};

pub mod redact;

pub const NAME: &str = "knobler-policy";

pub mod taint;
pub mod triage;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Capability {
    Read(String),
    Write(String),
    Tool(String),
    Shell(String),
    Network(String),
    Git(String),
    CredentialStore,
}

impl Capability {
    fn valid(&self) -> bool {
        match self {
            Self::Read(path) | Self::Write(path) => {
                let path = Path::new(path);
                path.is_absolute()
                    && !path.as_os_str().as_encoded_bytes().contains(&0)
                    && !path.components().any(|part| part == Component::ParentDir)
            }
            Self::Tool(name) | Self::Shell(name) | Self::Network(name) | Self::Git(name) => {
                !name.is_empty() && !name.contains('\0')
            }
            Self::CredentialStore => true,
        }
    }

    fn covers(&self, effect: &Self) -> bool {
        match (self, effect) {
            (Self::Read(root), Self::Read(path)) | (Self::Write(root), Self::Write(path)) => {
                Path::new(path).starts_with(root)
            }
            _ => self == effect,
        }
    }

    fn privileged_sink(&self) -> bool {
        matches!(
            self,
            Self::Shell(_) | Self::Network(_) | Self::CredentialStore
        ) || matches!(self, Self::Git(operation) if operation
            .split_whitespace()
            .any(|word| word.eq_ignore_ascii_case("push")))
    }

    fn hash_into(&self, digest: &mut Sha256) {
        let (tag, target) = match self {
            Self::Read(target) => (0, target.as_str()),
            Self::Write(target) => (1, target.as_str()),
            Self::Tool(target) => (2, target.as_str()),
            Self::Shell(target) => (3, target.as_str()),
            Self::Network(target) => (4, target.as_str()),
            Self::Git(target) => (5, target.as_str()),
            Self::CredentialStore => (6, ""),
        };
        digest.update([tag]);
        digest.update((target.len() as u64).to_be_bytes());
        digest.update(target);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanScope {
    pub project: String,
    pub digest: Hash,
    pub capabilities: BTreeSet<Capability>,
    /// Maximum daemon-accounted units for the plan.
    pub budget: u64,
    /// Exclusive expiry in Unix seconds, using the daemon clock.
    pub expires_at: u64,
}

/// Snapshot the exact plan scope when the owner approves it. Supply only the
/// current approval from daemon state, or None after revocation.
pub struct Approval(PlanScope);

impl Approval {
    pub fn from_owner_approval(scope: &PlanScope) -> Self {
        Self(scope.clone())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Boundary {
    Dispatch,
    Resume,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Denial {
    ApprovalRequired,
    ApprovalMismatch,
    Expired,
    Scope,
    Budget,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyDecision {
    Allow,
    Ask,
    Deny(Denial),
}

/// Metadata comes from the daemon. Filesystem effects are absolute targets
/// resolved by the confinement layer, including symlinks and creation parents.
/// List every effect of the operation, including its tool and privileged sinks.
pub struct Request<'a> {
    pub boundary: Boundary,
    pub check_id: &'a str,
    pub project: &'a str,
    pub plan_digest: Hash,
    pub now: u64,
    pub effects: &'a BTreeSet<Capability>,
    pub used_budget: u64,
    pub requested_budget: u64,
    /// True when any value consumed by `effects` carries an untrusted provenance
    /// tag. Set it from [`taint::any_tainted`] or call [`taint::screen_privileged_sinks`],
    /// which derives it. Bytes that say they are trusted do not clear the bit.
    pub tainted: bool,
}

/// Recheck the approval and scope before each dispatch or resume. Use a new
/// check ID each time. Release a worker only after a successful Allow result.
pub fn authorize(
    store: &mut Store,
    plan: &PlanScope,
    approval: Option<&Approval>,
    request: &Request<'_>,
) -> knobler_store::Result<PolicyDecision> {
    let decision = evaluate(plan, approval, request);
    let phase = match request.boundary {
        Boundary::Dispatch => "dispatch",
        Boundary::Resume => "resume",
    };
    let outcome = match decision {
        PolicyDecision::Allow => "allow",
        PolicyDecision::Ask => "ask.tainted_sink",
        PolicyDecision::Deny(Denial::ApprovalRequired) => "deny.approval_required",
        PolicyDecision::Deny(Denial::ApprovalMismatch) => "deny.approval_mismatch",
        PolicyDecision::Deny(Denial::Expired) => "deny.expired",
        PolicyDecision::Deny(Denial::Scope) => "deny.scope",
        PolicyDecision::Deny(Denial::Budget) => "deny.budget",
    };
    let plan_digest = hex(&request.plan_digest);
    let plan_binding = scope_digest(plan);
    let approval_binding =
        approval.map_or_else(|| "none".into(), |approval| scope_digest(&approval.0));
    let payload = format!(
        "v1 {phase} {outcome} {plan_digest} {plan_binding} {approval_binding} {} {}",
        request.used_budget, request.requested_budget
    );
    let operation = format!("policy.check/{}", request.check_id);
    let at = request.now.to_string();
    let kind = format!("policy.{outcome}");
    let event = store.append(Change {
        project_id: request.project,
        entity_type: EntityType::PolicyDecision,
        entity_id: request.check_id,
        expected_rev: 0,
        kind: &kind,
        at: &at,
        causation_op_id: &operation,
        complete_step: false,
        payload: payload.as_bytes(),
        search_text: None,
    })?;
    // Store::append can return an existing row for the same operation ID.
    if event.entity_type != "policy_decision"
        || event.entity_id != request.check_id
        || event.kind != kind
        || event.at != at
        || event.payload != knobler_store::Payload::Inline(payload.into_bytes())
    {
        return Err(knobler_store::Error::Invalid("policy check ID reused"));
    }
    Ok(decision)
}

fn evaluate(
    plan: &PlanScope,
    approval: Option<&Approval>,
    request: &Request<'_>,
) -> PolicyDecision {
    use PolicyDecision::{Allow, Ask, Deny};

    if request.project != plan.project || request.plan_digest != plan.digest {
        return Deny(Denial::ApprovalMismatch);
    }
    let Some(Approval(approved)) = approval else {
        return Deny(Denial::ApprovalRequired);
    };
    if approved != plan {
        return Deny(Denial::ApprovalMismatch);
    }
    if request.now >= plan.expires_at {
        return Deny(Denial::Expired);
    }
    if request.effects.is_empty()
        || plan.capabilities.iter().any(|grant| !grant.valid())
        || request.effects.iter().any(|effect| {
            !effect.valid() || !plan.capabilities.iter().any(|grant| grant.covers(effect))
        })
    {
        return Deny(Denial::Scope);
    }
    if request.requested_budget > plan.budget.saturating_sub(request.used_budget)
        || request.used_budget > plan.budget
    {
        return Deny(Denial::Budget);
    }
    if request.tainted && request.effects.iter().any(Capability::privileged_sink) {
        return Ask;
    }
    Allow
}

fn scope_digest(scope: &PlanScope) -> String {
    let mut digest = Sha256::new();
    digest.update(b"KNOBLER policy scope v1\0");
    digest.update((scope.project.len() as u64).to_be_bytes());
    digest.update(&scope.project);
    digest.update(scope.digest);
    digest.update(scope.budget.to_be_bytes());
    digest.update(scope.expires_at.to_be_bytes());
    for capability in &scope.capabilities {
        capability.hash_into(&mut digest);
    }
    hex(&digest.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub mod pairing;
pub mod remote;

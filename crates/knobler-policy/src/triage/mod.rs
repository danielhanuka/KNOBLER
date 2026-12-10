//! Conservative owner-rule triage for requests that otherwise need a prompt.
//!
//! A model classifier is only an additional veto: the owner rule is always
//! required. This module never turns a denial into an approval and never
//! auto-approves tainted input, a privileged sink, or a timed-out request.

use std::collections::BTreeSet;

use knobler_store::{Change, EntityType, Store};

use crate::{
    Approval, Capability, PlanScope, PolicyDecision, Request, evaluate, hex, scope_digest,
};

/// Exact, owner-authored match for a set of effects and a maximum request budget.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OwnerRule {
    id: String,
    effects: BTreeSet<Capability>,
    max_requested_budget: u64,
}

impl OwnerRule {
    /// Create a rule from owner-controlled policy configuration.
    pub fn new(
        id: impl Into<String>,
        effects: BTreeSet<Capability>,
        max_requested_budget: u64,
    ) -> Result<Self, RuleError> {
        let id = id.into();
        if !valid_id(&id) || effects.is_empty() {
            return Err(RuleError::InvalidRule);
        }
        if effects
            .iter()
            .any(|effect| !effect.valid() || effect.privileged_sink())
        {
            return Err(RuleError::PrivilegedEffect);
        }
        Ok(Self {
            id,
            effects,
            max_requested_budget,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleError {
    InvalidRule,
    PrivilegedEffect,
    DuplicateId,
    InvalidIdentifier,
}

/// Live owner rules. Removing/revoking a rule affects the next boundary check.
#[derive(Clone, Debug, Default)]
pub struct OwnerRules {
    rules: Vec<OwnerRule>,
    revoked: BTreeSet<String>,
}

impl OwnerRules {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, rule: OwnerRule) -> Result<(), RuleError> {
        if self.rules.iter().any(|existing| existing.id == rule.id) {
            return Err(RuleError::DuplicateId);
        }
        self.rules.push(rule);
        Ok(())
    }

    /// Revoke a rule in the live policy set. Use `revoke_owner_rule` when the
    /// revocation must also be written to the audit journal.
    pub fn revoke(&mut self, rule_id: &str) -> bool {
        self.has_active_rule(rule_id) && self.revoked.insert(rule_id.to_owned())
    }

    fn has_active_rule(&self, rule_id: &str) -> bool {
        self.rules.iter().any(|rule| rule.id == rule_id) && !self.revoked.contains(rule_id)
    }

    fn matching(&self, request: &Request<'_>) -> Option<&OwnerRule> {
        self.rules.iter().find(|rule| {
            !self.revoked.contains(&rule.id)
                && rule.effects == *request.effects
                && request.requested_budget <= rule.max_requested_budget
        })
    }
}

/// Optional classifier response. Anything but `LowRisk` leaves the request at Ask.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClassifierVerdict {
    LowRisk,
    ElevatedRisk,
    TimedOut,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TriageOptions {
    /// The caller has an ordinary, non-taint reason to request owner approval.
    pub requires_prompt: bool,
    /// The operation itself timed out. A timeout is never auto-approved.
    pub timed_out: bool,
    /// Optional model output. It can only veto an owner rule match.
    pub classifier: Option<ClassifierVerdict>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriageOutcome {
    pub decision: PolicyDecision,
    /// Hebrew user-facing explanation, also included in the audit record.
    pub explanation_he: String,
    pub matched_rule: Option<String>,
}

/// Recheck the full existing boundary policy, then triage an ordinary Ask.
///
/// The `requires_prompt` bit is only meaningful after the caller has elected to
/// ask for owner confirmation for an otherwise in-scope effect. Hard denials
/// and the existing tainted-sink Ask cannot be overridden by triage.
pub fn authorize_with_triage(
    store: &mut Store,
    plan: &PlanScope,
    approval: Option<&Approval>,
    request: &Request<'_>,
    rules: &OwnerRules,
    options: TriageOptions,
) -> knobler_store::Result<TriageOutcome> {
    let baseline = evaluate(plan, approval, request);
    let eligible_for_rules = baseline == PolicyDecision::Allow
        && options.requires_prompt
        && !options.timed_out
        && !request.tainted
        && !request.effects.iter().any(Capability::privileged_sink);
    let matched = eligible_for_rules
        .then(|| rules.matching(request))
        .flatten();
    let classifier_allows = match options.classifier {
        None | Some(ClassifierVerdict::LowRisk) => true,
        Some(ClassifierVerdict::ElevatedRisk | ClassifierVerdict::TimedOut) => false,
    };

    let (decision, matched_rule, explanation_he, outcome) = if baseline != PolicyDecision::Allow {
        let (tag, explanation) = match baseline {
            PolicyDecision::Ask => (
                "ask",
                "נדרשת החלטת בעלים; בקשה המבוססת על קלט לא מהימן או יעד רגיש לעולם אינה מאושרת אוטומטית.".to_owned(),
            ),
            PolicyDecision::Deny(_) => (
                "deny",
                "הבקשה נחסמה בבדיקת המדיניות. לא בוצעה פעולה אוטומטית.".to_owned(),
            ),
            PolicyDecision::Allow => unreachable!(),
        };
        (baseline, None, explanation, format!("triage.{tag}"))
    } else if !options.requires_prompt {
        (
            PolicyDecision::Allow,
            None,
            "הפעולה אושרה לפי ההרשאה הפעילה.".to_owned(),
            "triage.allow".to_owned(),
        )
    } else if let Some(rule) = matched.filter(|_| classifier_allows) {
        let explanation = format!(
            "אושרה אוטומטית לפי כלל הבעלים {}. אפשר לבטל את הכלל כדי לדרוש אישור ידני.",
            rule.id
        );
        (
            PolicyDecision::Allow,
            Some(rule.id.clone()),
            explanation,
            "triage.auto_approved".to_owned(),
        )
    } else {
        let explanation = if options.timed_out
            || options.classifier == Some(ClassifierVerdict::TimedOut)
        {
            "נדרשת החלטת בעלים: הבקשה או מסווג הסיכון הסתיימו בזמן קצוב, ולכן לא אושרה אוטומטית."
        } else if request.tainted || request.effects.iter().any(Capability::privileged_sink) {
            "נדרשת החלטת בעלים: קלט לא מהימן או יעד רגיש מונעים אישור אוטומטי."
        } else if options.classifier == Some(ClassifierVerdict::ElevatedRisk) {
            "נדרשת החלטת בעלים: מסווג הסיכון סימן את הבקשה כסיכון מוגבר."
        } else {
            "נדרשת החלטת בעלים: לא נמצא כלל בעלים פעיל שתואם במדויק לבקשה."
        };
        (
            PolicyDecision::Ask,
            None,
            explanation.to_owned(),
            "triage.ask".to_owned(),
        )
    };

    record_triage(
        store,
        plan,
        approval,
        request,
        &outcome,
        matched_rule.as_deref(),
        &explanation_he,
    )?;
    Ok(TriageOutcome {
        decision,
        explanation_he,
        matched_rule,
    })
}

/// Revoke an owner rule for future boundary checks and record the revocation.
pub fn revoke_owner_rule(
    store: &mut Store,
    rules: &mut OwnerRules,
    project: &str,
    rule_id: &str,
    check_id: &str,
    now: u64,
) -> knobler_store::Result<bool> {
    if !valid_id(rule_id) || !valid_id(check_id) || project.is_empty() {
        return Err(knobler_store::Error::Invalid(
            "invalid triage revocation identifier",
        ));
    }
    if !rules.has_active_rule(rule_id) {
        return Ok(false);
    }
    let at = now.to_string();
    let operation = format!("policy.triage.revoke/{check_id}");
    let payload =
        format!("v1 triage rule_revoked {rule_id} הכלל בוטל; בקשות עתידיות ידרשו בדיקה מחדש.");
    let kind = "policy.triage.rule_revoked";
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
        || event.payload != knobler_store::Payload::Inline(payload.into_bytes())
    {
        return Err(knobler_store::Error::Invalid("triage revocation ID reused"));
    }
    // Apply to the live set only after the immutable revocation audit succeeds.
    let revoked = rules.revoke(rule_id);
    debug_assert!(revoked, "active rule disappeared during revocation");
    Ok(true)
}

fn record_triage(
    store: &mut Store,
    plan: &PlanScope,
    approval: Option<&Approval>,
    request: &Request<'_>,
    outcome: &str,
    matched_rule: Option<&str>,
    explanation_he: &str,
) -> knobler_store::Result<()> {
    let phase = match request.boundary {
        crate::Boundary::Dispatch => "dispatch",
        crate::Boundary::Resume => "resume",
    };
    let rule = matched_rule.unwrap_or("none");
    let plan_digest = hex(&request.plan_digest);
    let plan_binding = scope_digest(plan);
    let approval_binding =
        approval.map_or_else(|| "none".into(), |approval| scope_digest(&approval.0));
    let payload = format!(
        "v1 {phase} {outcome} {plan_digest} {plan_binding} {approval_binding} {} {} rule={rule} explanation_he={explanation_he}",
        request.used_budget, request.requested_budget
    );
    let operation = format!("policy.triage/{}", request.check_id);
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
    if event.entity_type != "policy_decision"
        || event.entity_id != request.check_id
        || event.kind != kind
        || event.at != at
        || event.payload != knobler_store::Payload::Inline(payload.into_bytes())
    {
        return Err(knobler_store::Error::Invalid("triage check ID reused"));
    }
    Ok(())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

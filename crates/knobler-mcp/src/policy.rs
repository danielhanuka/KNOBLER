//! Policy configuration and audit-logged authorization gate for MCP operations.
//!
//! Every MCP tool invocation (server-side or policy-gated client-side) passes
//! through `knobler_policy::authorize`, which appends a hash-chained
//! `policy_decision` event into `knobler_store::Store`.

use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use knobler_policy::{Approval, Boundary, Capability, Denial, PlanScope, PolicyDecision, Request};
use knobler_proto::{Value, Wire};
use knobler_store::{EntityType, Hash, Store};
use knoblerd::iso;

/// Serializable policy specification loaded by `knobler-mcp-server` or tests.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyConfig {
    pub project: String,
    pub plan_digest: Hash,
    pub approved: bool,
    pub budget: u64,
    pub expires_at: u64,
    pub capabilities: BTreeSet<Capability>,
}

impl PolicyConfig {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read policy file {}: {err}", path.display()))?;
        Self::from_json(&raw)
    }

    pub fn from_json(input: &str) -> Result<Self, String> {
        let value = Value::parse(input)?;
        let obj = value.as_object()?;
        let project = obj
            .get("project")
            .ok_or_else(|| "policy missing 'project'".to_string())
            .and_then(String::decode)?;
        if project.is_empty() {
            return Err("policy 'project' must not be empty".into());
        }
        let digest_hex = obj
            .get("plan_digest")
            .ok_or_else(|| "policy missing 'plan_digest'".to_string())
            .and_then(String::decode)?;
        let plan_digest = parse_hex_hash(&digest_hex)?;
        let approved = obj
            .get("approved")
            .map(bool::decode)
            .transpose()?
            .unwrap_or(false);
        let budget = obj
            .get("budget")
            .ok_or_else(|| "policy missing 'budget'".to_string())
            .and_then(u64::decode)?;
        let expires_at = obj
            .get("expires_at")
            .ok_or_else(|| "policy missing 'expires_at'".to_string())
            .and_then(u64::decode)?;
        let caps_raw = obj
            .get("capabilities")
            .ok_or_else(|| "policy missing 'capabilities'".to_string())?;
        let mut capabilities = BTreeSet::new();
        match caps_raw {
            Value::Array(items) => {
                for item in items {
                    let spec = String::decode(item)?;
                    capabilities.insert(parse_capability(&spec)?);
                }
            }
            _ => return Err("policy 'capabilities' must be an array".into()),
        }
        Ok(Self {
            project,
            plan_digest,
            approved,
            budget,
            expires_at,
            capabilities,
        })
    }

    pub fn into_gate(self, fixed_now: Option<u64>) -> PolicyGate {
        let plan = PlanScope {
            project: self.project,
            digest: self.plan_digest,
            capabilities: self.capabilities,
            budget: self.budget,
            expires_at: self.expires_at,
        };
        let approval = self
            .approved
            .then(|| Approval::from_owner_approval(&plan));
        let mut gate = PolicyGate::new(plan, approval);
        gate.set_now(fixed_now);
        gate
    }
}

/// Parses a capability string into a `knobler_policy::Capability`.
///
/// Supported forms:
/// - `tool:<name>`
/// - `read:<absolute-path>`
/// - `write:<absolute-path>`
/// - `shell:<command>`
/// - `network:<destination>`
/// - `git:<operation>`
/// - `credential_store`
pub fn parse_capability(spec: &str) -> Result<Capability, String> {
    if spec == "credential_store" {
        return Ok(Capability::CredentialStore);
    }
    let Some((kind, target)) = spec.split_once(':') else {
        return Err(format!("invalid capability syntax: {spec}"));
    };
    if target.is_empty() || target.contains('\0') {
        return Err(format!("invalid capability target in: {spec}"));
    }
    match kind {
        "tool" => Ok(Capability::Tool(target.into())),
        "read" => Ok(Capability::Read(target.into())),
        "write" => Ok(Capability::Write(target.into())),
        "shell" => Ok(Capability::Shell(target.into())),
        "network" => Ok(Capability::Network(target.into())),
        "git" => Ok(Capability::Git(target.into())),
        _ => Err(format!("unknown capability kind '{kind}'")),
    }
}

/// Parses a 64-character hexadecimal SHA-256 hash.
pub fn parse_hex_hash(hex: &str) -> Result<Hash, String> {
    if hex.len() != 64 {
        return Err("plan_digest must be 64 hex characters".into());
    }
    let mut out = [0u8; 32];
    for (idx, chunk) in hex.as_bytes().chunks_exact(2).enumerate() {
        let pair = std::str::from_utf8(chunk).map_err(|_| "invalid hex in plan_digest")?;
        out[idx] =
            u8::from_str_radix(pair, 16).map_err(|_| "invalid hex character in plan_digest")?;
    }
    Ok(out)
}

/// Result of a single policy authorization check, including its audit journal reference.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyCheckOutcome {
    pub decision: PolicyDecision,
    pub check_id: String,
    pub audit_seq: i64,
    pub audit_kind: String,
}

/// Runtime policy boundary holding the active plan scope, owner approval, and budget counter.
pub struct PolicyGate {
    plan: PlanScope,
    approval: Option<Approval>,
    used_budget: u64,
    check_counter: u64,
    fixed_now: Option<u64>,
    session_nonce: String,
}

impl PolicyGate {
    pub fn new(plan: PlanScope, approval: Option<Approval>) -> Self {
        let nonce = knoblerd::random_id()
            .map(|id| id[..16].to_string())
            .unwrap_or_else(|_| "0000000000000000".into());
        Self {
            plan,
            approval,
            used_budget: 0,
            check_counter: 0,
            fixed_now: None,
            session_nonce: nonce,
        }
    }

    pub fn with_fixed_now(mut self, now: u64) -> Self {
        self.fixed_now = Some(now);
        self
    }

    pub fn set_now(&mut self, now: Option<u64>) {
        self.fixed_now = now;
    }

    pub fn revoke_approval(&mut self) {
        self.approval = None;
    }

    pub fn plan(&self) -> &PlanScope {
        &self.plan
    }

    pub fn used_budget(&self) -> u64 {
        self.used_budget
    }

    pub fn current_time(&self) -> u64 {
        self.fixed_now.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        })
    }

    /// Evaluates policy and appends an immutable `policy_decision` event to `store`.
    pub fn authorize_call(
        &mut self,
        store: &mut Store,
        project_override: Option<&str>,
        boundary: Boundary,
        effects: &BTreeSet<Capability>,
        requested_budget: u64,
        tainted: bool,
    ) -> Result<PolicyCheckOutcome, String> {
        let project = project_override.unwrap_or(&self.plan.project);
        if project.is_empty() {
            return Err("project_id must not be empty".into());
        }
        self.check_counter = self.check_counter.saturating_add(1);
        let check_id = format!("mcp-{}-{}", self.session_nonce, self.check_counter);
        let now = self.current_time();
        let request = Request {
            boundary,
            check_id: &check_id,
            project,
            plan_digest: self.plan.digest,
            now,
            effects,
            used_budget: self.used_budget,
            requested_budget,
            tainted,
        };
        let decision = knobler_policy::authorize(store, &self.plan, self.approval.as_ref(), &request)
            .map_err(|err| format!("policy audit store failure: {err}"))?;
        let audit_event = store
            .state(project, EntityType::PolicyDecision, &check_id)
            .map_err(|err| format!("failed to read policy audit event: {err}"))?
            .ok_or_else(|| "policy decision was not recorded in journal".to_string())?;
        if decision == PolicyDecision::Allow {
            self.used_budget = self.used_budget.saturating_add(requested_budget);
        }
        Ok(PolicyCheckOutcome {
            decision,
            check_id,
            audit_seq: audit_event.seq,
            audit_kind: audit_event.kind,
        })
    }
}

/// Machine-readable `(decision, reason)` tags for JSON-RPC error payloads.
pub fn decision_labels(decision: PolicyDecision) -> (&'static str, &'static str) {
    match decision {
        PolicyDecision::Allow => ("allow", "ok"),
        PolicyDecision::Ask => ("ask", "tainted_sink"),
        PolicyDecision::Deny(Denial::ApprovalRequired) => ("deny", "approval_required"),
        PolicyDecision::Deny(Denial::ApprovalMismatch) => ("deny", "approval_mismatch"),
        PolicyDecision::Deny(Denial::Expired) => ("deny", "expired"),
        PolicyDecision::Deny(Denial::Scope) => ("deny", "scope"),
        PolicyDecision::Deny(Denial::Budget) => ("deny", "budget"),
    }
}

/// Hebrew-first error message following `docs/HEBREW_UX.md` rules 3 and 10:
/// states what happened, what was preserved, and what to do next, with isolated values.
pub fn hebrew_denial_message(tool_name: &str, decision: PolicyDecision) -> String {
    let tool = iso(tool_name);
    match decision {
        PolicyDecision::Allow => format!("הפעלת הכלי {tool} אושרה."),
        PolicyDecision::Ask => format!(
            "הפעלת הכלי {tool} נעצרה לאישור ידני משום שקלט לא מהימן (tainted) הגיע ליעד רגיש. דבר לא בוצע והניסיון תועד ביומן הביקורת. אשרו את הפעולה במפורש ב-KNOBLER לפני ניסיון חוזר."
        ),
        PolicyDecision::Deny(Denial::ApprovalRequired) => format!(
            "הפעלת הכלי {tool} נחסמה משום שאין אישור בעלים פעיל לתוכנית. דבר לא בוצע והניסיון תועד ביומן הביקורת. אשרו את התוכנית ב-KNOBLER ונסו שוב."
        ),
        PolicyDecision::Deny(Denial::ApprovalMismatch) => format!(
            "הפעלת הכלי {tool} נחסמה עקב אי-התאמה בין הפרויקט או טביעת התוכנית לאישור הפעיל. דבר לא בוצע והניסיון תועד ביומן הביקורת. בדקו את מזהה הפרויקט ואישור התוכנית."
        ),
        PolicyDecision::Deny(Denial::Expired) => format!(
            "הפעלת הכלי {tool} נחסמה משום שתוקף ההרשאה פג. דבר לא בוצע והניסיון תועד ביומן הביקורת. חדשו את אישור התוכנית ונסו שוב."
        ),
        PolicyDecision::Deny(Denial::Scope) => format!(
            "הפעלת הכלי {tool} נחסמה על ידי מדיניות ההרשאות (חריגה מתחום ההרשאות המותר). דבר לא בוצע והניסיון תועד ביומן הביקורת. הוסיפו את ההרשאה לתוכנית מאושרת אם הפעולה נדרשת."
        ),
        PolicyDecision::Deny(Denial::Budget) => format!(
            "הפעלת הכלי {tool} נחסמה משום שתקציב הפעולות המאושר מוצה. דבר לא בוצע והניסיון תועד ביומן הביקורת. עדכנו את מגבלת התקציב בתוכנית מאושרת."
        ),
    }
}

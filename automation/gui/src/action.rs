//! App-scope grants and sensitive-action approvals. The ledgers are the source
//! of truth; callers reload them before every step so a revoke is visible after
//! reconnect. Benign actions need a per-app grant; sensitive actions always Ask
//! and run only under an unused approval for that exact action, app and target.
//! One approval allows one execution.

use crate::disk;
use crate::text;
use crate::workflow::Step;
use crate::{Error, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const GRANT_HEADER: &str = "knobler-gui-grants 1";
const APPROVAL_HEADER: &str = "knobler-gui-approvals 2";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GAction {
    Focus,
    Click,
    Read,
    Type,
    Delete,
    Export,
    RevealSecret,
    Install,
    Send,
}

impl GAction {
    pub fn as_str(self) -> &'static str {
        match self {
            GAction::Focus => "focus",
            GAction::Click => "click",
            GAction::Read => "read",
            GAction::Type => "type",
            GAction::Delete => "delete",
            GAction::Export => "export",
            GAction::RevealSecret => "reveal-secret",
            GAction::Install => "install",
            GAction::Send => "send",
        }
    }

    pub fn parse(s: &str) -> Option<GAction> {
        Some(match s {
            "focus" => GAction::Focus,
            "click" => GAction::Click,
            "read" => GAction::Read,
            "type" => GAction::Type,
            "delete" => GAction::Delete,
            "export" => GAction::Export,
            "reveal-secret" => GAction::RevealSecret,
            "install" => GAction::Install,
            "send" => GAction::Send,
            _ => return None,
        })
    }

    pub fn is_sensitive(self) -> bool {
        matches!(
            self,
            GAction::Delete
                | GAction::Export
                | GAction::RevealSecret
                | GAction::Install
                | GAction::Send
        )
    }
}

/// `Allow`, or `Ask` / `Deny` with a stable code and a Hebrew owner message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask { code: &'static str, message: String },
    Deny { code: &'static str, message: String },
}

impl Decision {
    pub fn code(&self) -> &'static str {
        match self {
            Decision::Allow => "ok",
            Decision::Ask { code, .. } | Decision::Deny { code, .. } => code,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Decision::Allow => text::allow(),
            Decision::Ask { message, .. } | Decision::Deny { message, .. } => message.clone(),
        }
    }

    pub fn is_allow(&self) -> bool {
        matches!(self, Decision::Allow)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppGrant {
    pub id: String,
    pub bundle_id: String,
    pub actions: BTreeSet<GAction>,
    pub revoked: bool,
}

impl AppGrant {
    pub fn parse(id: &str, bundle_id: &str, actions: &[GAction]) -> Result<AppGrant> {
        if !valid_id(id) {
            return Err(Error::Protocol(format!("invalid grant id {id}")));
        }
        if !valid_bundle(bundle_id) {
            return Err(Error::Protocol(format!("invalid bundle id {bundle_id}")));
        }
        if actions.is_empty() {
            return Err(Error::Protocol("grant needs at least one action".into()));
        }
        Ok(AppGrant {
            id: id.to_string(),
            bundle_id: bundle_id.to_string(),
            actions: actions.iter().copied().collect(),
            revoked: false,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approval {
    pub id: String,
    pub action: GAction,
    pub bundle_id: String,
    pub target: String,
    pub state: ApprovalState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalState {
    Active,
    Used,
    Revoked,
}

impl ApprovalState {
    fn as_str(self) -> &'static str {
        match self {
            ApprovalState::Active => "active",
            ApprovalState::Used => "used",
            ApprovalState::Revoked => "revoked",
        }
    }
}

impl Approval {
    pub fn parse(id: &str, action: &str, bundle_id: &str, target: &str) -> Result<Approval> {
        if !valid_id(id) {
            return Err(Error::Protocol(format!("invalid approval id {id}")));
        }
        let action = GAction::parse(action)
            .ok_or_else(|| Error::Protocol(format!("bad action {action}")))?;
        if !action.is_sensitive() {
            return Err(Error::Protocol(format!(
                "{} is not a sensitive action",
                action.as_str()
            )));
        }
        if !valid_bundle(bundle_id) {
            return Err(Error::Protocol(format!("invalid bundle id {bundle_id}")));
        }
        if !valid_token(target) {
            return Err(Error::Protocol(format!("bad target {target}")));
        }
        Ok(Approval {
            id: id.to_string(),
            action,
            bundle_id: bundle_id.to_string(),
            target: target.to_string(),
            state: ApprovalState::Active,
        })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn valid_bundle(id: &str) -> bool {
    valid_token(id) && id.contains('.')
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

/// Decide one step from the ledger snapshots. `suspended` wins over Ask.
pub fn decide(
    grants: &[AppGrant],
    approvals: &[Approval],
    suspended: bool,
    step: &Step,
    current: Option<&str>,
) -> Decision {
    if suspended {
        return Decision::Deny {
            code: "suspended",
            message: text::suspended_inflight(),
        };
    }
    match step {
        Step::Focus { app } => decide_focus(grants, app),
        Step::Click { .. } => decide_current(grants, GAction::Click, current),
        Step::Read { .. } => decide_current(grants, GAction::Read, current),
        Step::Type { .. } => decide_current(grants, GAction::Type, current),
        Step::Delete { id }
        | Step::Export { id }
        | Step::RevealSecret { id }
        | Step::Install { id }
        | Step::Send { id } => match step.sensitive() {
            Some(action) => decide_sensitive(grants, approvals, action, id, current),
            None => unreachable!("every verb in this arm is sensitive"),
        },
        Step::Hold | Step::WaitFile { .. } => Decision::Allow,
    }
}

fn decide_focus(grants: &[AppGrant], app: &str) -> Decision {
    decide_app(grants, GAction::Focus, app)
}

fn decide_current(grants: &[AppGrant], action: GAction, current: Option<&str>) -> Decision {
    match current {
        Some(bundle) => decide_app(grants, action, bundle),
        None => Decision::Deny {
            code: "no_app",
            message: text::no_app(),
        },
    }
}

fn decide_app(grants: &[AppGrant], action: GAction, bundle: &str) -> Decision {
    let matched: Vec<&AppGrant> = grants.iter().filter(|g| g.bundle_id == bundle).collect();
    if matched
        .iter()
        .any(|g| !g.revoked && g.actions.contains(&action))
    {
        return Decision::Allow;
    }
    if matched.iter().any(|g| !g.revoked) {
        return Decision::Deny {
            code: "action_not_granted",
            message: text::action_not_granted(action.as_str(), bundle),
        };
    }
    if matched.iter().any(|g| g.revoked) {
        return Decision::Deny {
            code: "app_revoked",
            message: text::app_revoked(bundle),
        };
    }
    Decision::Deny {
        code: "app_not_granted",
        message: text::app_not_granted(bundle),
    }
}

/// The app must be focused under a live grant, and the owner must have approved
/// this action on this target in this app.
fn decide_sensitive(
    grants: &[AppGrant],
    approvals: &[Approval],
    action: GAction,
    target: &str,
    current: Option<&str>,
) -> Decision {
    let focus = decide_current(grants, GAction::Focus, current);
    let Some(app) = current.filter(|_| focus.is_allow()) else {
        return focus;
    };
    if approvals.iter().any(|a| a.matches(action, app, target)) {
        return Decision::Allow;
    }
    Decision::Ask {
        code: "ask_sensitive",
        message: text::ask_sensitive(action.as_str(), app, target),
    }
}

impl Approval {
    fn matches(&self, action: GAction, bundle_id: &str, target: &str) -> bool {
        self.state == ApprovalState::Active
            && self.action == action
            && self.bundle_id == bundle_id
            && self.target == target
    }
}

#[derive(Clone, Debug)]
pub struct AppLedger {
    path: PathBuf,
    grants: Vec<AppGrant>,
}

impl AppLedger {
    pub fn create(path: &Path) -> Result<AppLedger> {
        disk::write_atomic(path, format!("{GRANT_HEADER}\n").as_bytes())?;
        Ok(AppLedger {
            path: path.to_path_buf(),
            grants: Vec::new(),
        })
    }

    pub fn load(path: &Path) -> Result<AppLedger> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        if header != GRANT_HEADER {
            return Err(Error::Session(format!("grant ledger header rejected: {header}")));
        }
        let mut grants = Vec::new();
        for (n, line) in lines.enumerate() {
            if line.is_empty() {
                continue;
            }
            grants.push(
                parse_grant_line(line)
                    .map_err(|e| Error::Session(format!("grant ledger line {}: {e}", n + 2)))?,
            );
        }
        Ok(AppLedger {
            path: path.to_path_buf(),
            grants,
        })
    }

    pub fn grants(&self) -> &[AppGrant] {
        &self.grants
    }

    pub fn insert(&mut self, grant: AppGrant) -> Result<()> {
        if self.grants.iter().any(|g| g.id == grant.id) {
            return Err(Error::Protocol(format!("grant {} already exists", grant.id)));
        }
        self.grants.push(grant);
        self.store()
    }

    pub fn revoke(&mut self, id: &str) -> Result<()> {
        let grant = self
            .grants
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| Error::Protocol(format!("unknown grant {id}")))?;
        grant.revoked = true;
        self.store()
    }

    fn store(&self) -> Result<()> {
        let mut out = String::from(GRANT_HEADER);
        out.push('\n');
        for grant in &self.grants {
            let actions = grant
                .actions
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let state = if grant.revoked { "revoked" } else { "active" };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\n",
                grant.id, grant.bundle_id, actions, state
            ));
        }
        disk::write_atomic(&self.path, out.as_bytes())?;
        Ok(())
    }
}

fn parse_grant_line(line: &str) -> std::result::Result<AppGrant, String> {
    let parts: Vec<&str> = line.split('\t').collect();
    if parts.len() != 4 {
        return Err(format!("want 4 fields, got {}", parts.len()));
    }
    let (id, bundle_id, actions, state) = (parts[0], parts[1], parts[2], parts[3]);
    if !valid_id(id) {
        return Err(format!("bad id {id}"));
    }
    if !valid_bundle(bundle_id) {
        return Err(format!("bad bundle id {bundle_id}"));
    }
    let mut set = BTreeSet::new();
    if actions.is_empty() {
        return Err("no actions".into());
    }
    for action in actions.split(',') {
        set.insert(GAction::parse(action).ok_or_else(|| format!("bad action {action}"))?);
    }
    let revoked = match state {
        "active" => false,
        "revoked" => true,
        other => return Err(format!("bad state {other}")),
    };
    Ok(AppGrant {
        id: id.to_string(),
        bundle_id: bundle_id.to_string(),
        actions: set,
        revoked,
    })
}

#[derive(Clone, Debug)]
pub struct ApprovalLedger {
    path: PathBuf,
    approvals: Vec<Approval>,
}

impl ApprovalLedger {
    pub fn create(path: &Path) -> Result<ApprovalLedger> {
        disk::write_atomic(path, format!("{APPROVAL_HEADER}\n").as_bytes())?;
        Ok(ApprovalLedger {
            path: path.to_path_buf(),
            approvals: Vec::new(),
        })
    }

    pub fn load(path: &Path) -> Result<ApprovalLedger> {
        let text = fs::read_to_string(path)?;
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        if header != APPROVAL_HEADER {
            return Err(Error::Session(format!(
                "approval ledger header rejected: {header}"
            )));
        }
        let mut approvals = Vec::new();
        for (n, line) in lines.enumerate() {
            if line.is_empty() {
                continue;
            }
            approvals.push(
                parse_approval_line(line).map_err(|e| {
                    Error::Session(format!("approval ledger line {}: {e}", n + 2))
                })?,
            );
        }
        Ok(ApprovalLedger {
            path: path.to_path_buf(),
            approvals,
        })
    }

    pub fn approvals(&self) -> &[Approval] {
        &self.approvals
    }

    /// Load, change and store under an exclusive file lock, so a revoke is
    /// never overwritten by a concurrent consume.
    pub fn update<T>(path: &Path, change: impl FnOnce(&mut ApprovalLedger) -> Result<T>) -> Result<T> {
        let _lock = disk::FileLock::acquire(&path.with_extension("lock"))?;
        change(&mut ApprovalLedger::load(path)?)
    }

    pub fn consume(&mut self, action: GAction, bundle_id: &str, target: &str) -> Result<()> {
        let approval = self
            .approvals
            .iter_mut()
            .find(|a| a.matches(action, bundle_id, target))
            .ok_or_else(|| Error::Protocol("no unused approval to consume".into()))?;
        approval.state = ApprovalState::Used;
        self.store()
    }

    pub fn insert(&mut self, approval: Approval) -> Result<()> {
        if self.approvals.iter().any(|a| a.id == approval.id) {
            return Err(Error::Protocol(format!(
                "approval {} already exists",
                approval.id
            )));
        }
        self.approvals.push(approval);
        self.store()
    }

    pub fn revoke(&mut self, id: &str) -> Result<()> {
        let approval = self
            .approvals
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| Error::Protocol(format!("unknown approval {id}")))?;
        approval.state = ApprovalState::Revoked;
        self.store()
    }

    fn store(&self) -> Result<()> {
        let mut out = String::from(APPROVAL_HEADER);
        out.push('\n');
        for approval in &self.approvals {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                approval.id,
                approval.action.as_str(),
                approval.bundle_id,
                approval.target,
                approval.state.as_str()
            ));
        }
        disk::write_atomic(&self.path, out.as_bytes())?;
        Ok(())
    }
}

fn parse_approval_line(line: &str) -> std::result::Result<Approval, String> {
    let parts: Vec<&str> = line.split('\t').collect();
    if parts.len() != 5 {
        return Err(format!("want 5 fields, got {}", parts.len()));
    }
    let (id, action, bundle_id, target, state) = (parts[0], parts[1], parts[2], parts[3], parts[4]);
    if !valid_id(id) {
        return Err(format!("bad id {id}"));
    }
    let action = GAction::parse(action).ok_or_else(|| format!("bad action {action}"))?;
    if !action.is_sensitive() {
        return Err(format!("{} is not sensitive", action.as_str()));
    }
    if !valid_bundle(bundle_id) {
        return Err(format!("bad bundle id {bundle_id}"));
    }
    if !valid_token(target) {
        return Err(format!("bad target {target}"));
    }
    let state = match state {
        "active" => ApprovalState::Active,
        "used" => ApprovalState::Used,
        "revoked" => ApprovalState::Revoked,
        other => return Err(format!("bad state {other}")),
    };
    Ok(Approval {
        id: id.to_string(),
        action,
        bundle_id: bundle_id.to_string(),
        target: target.to_string(),
        state,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(bundle: &str, actions: &[GAction]) -> AppGrant {
        AppGrant::parse("g1", bundle, actions).unwrap()
    }

    fn approval(action: GAction, target: &str) -> Approval {
        Approval::parse("a1", action.as_str(), "com.example.notes", target).unwrap()
    }

    #[test]
    fn benign_action_needs_a_grant_and_current_app() {
        let grants = vec![grant("com.example.notes", &[GAction::Focus, GAction::Read])];
        let read = Step::Read {
            id: "title".into(),
            expect: None,
        };
        assert_eq!(decide(&grants, &[], false, &read, None).code(), "no_app");
        assert!(decide(&grants, &[], false, &read, Some("com.example.notes")).is_allow());
        let click = Step::Click { id: "x".into() };
        assert_eq!(
            decide(&grants, &[], false, &click, Some("com.example.notes")).code(),
            "action_not_granted"
        );
    }

    #[test]
    fn sensitive_action_asks_without_approval_and_runs_with_one() {
        let export = Step::Export { id: "draft".into() };
        let grants = vec![grant("com.example.notes", &[GAction::Focus])];
        let app = Some("com.example.notes");
        let ask = decide(&grants, &[], false, &export, app);
        assert_eq!(ask.code(), "ask_sensitive");
        assert!(!ask.is_allow());
        let approvals = vec![approval(GAction::Export, "draft")];
        assert!(decide(&grants, &approvals, false, &export, app).is_allow());
    }

    #[test]
    fn approval_is_bound_to_a_granted_focused_app() {
        let export = Step::Export { id: "draft".into() };
        let approvals = vec![approval(GAction::Export, "draft")];
        let mut grants = vec![
            grant("com.example.notes", &[GAction::Focus]),
            AppGrant::parse("g2", "com.example.mail", &[GAction::Focus]).unwrap(),
        ];
        let other = decide(&grants, &approvals, false, &export, Some("com.example.mail"));
        assert_eq!(other.code(), "ask_sensitive");
        assert_eq!(decide(&grants, &approvals, false, &export, None).code(), "no_app");
        grants[0].revoked = true;
        let revoked = decide(&grants, &approvals, false, &export, Some("com.example.notes"));
        assert_eq!(revoked.code(), "app_revoked");
    }

    #[test]
    fn suspended_beats_ask_and_spent_approvals_do_not_run() {
        let export = Step::Export { id: "draft".into() };
        let grants = vec![grant("com.example.notes", &[GAction::Focus])];
        let app = Some("com.example.notes");
        assert_eq!(decide(&grants, &[], true, &export, app).code(), "suspended");
        for state in [ApprovalState::Used, ApprovalState::Revoked] {
            let mut a = approval(GAction::Export, "draft");
            a.state = state;
            assert_eq!(decide(&grants, &[a], false, &export, app).code(), "ask_sensitive");
        }
    }

    #[test]
    fn focus_without_grant_is_denied() {
        let focus = Step::Focus {
            app: "com.example.notes".into(),
        };
        assert_eq!(decide(&[], &[], false, &focus, None).code(), "app_not_granted");
        let grants = vec![grant("com.example.notes", &[GAction::Focus])];
        assert!(decide(&grants, &[], false, &focus, None).is_allow());
    }

    #[test]
    fn approval_rejects_non_sensitive_action() {
        assert!(Approval::parse("a", "read", "com.example.notes", "x").is_err());
        assert!(AppGrant::parse("g", "nobundle", &[GAction::Read]).is_err());
    }
}

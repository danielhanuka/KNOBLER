//! Phone access to daemon PTYs (IOS-07): read-only by default, typing only
//! under an explicit, bounded, in-memory grant issued from the local socket.
//!
//! Grants are not persisted: a PTY does not survive the daemon, so neither
//! does the permission to type into it. Every change is journaled as an event
//! (`device.grant.issued`, `.expired`, `.revoked`) on the `grant` entity
//! `pty-grant/<device>/<pty>` so both Mac and phone see it.

use knobler_proto::{Object, Value, Wire};
use knobler_store::{Change, EntityType};

use super::{
    Fault, Runtime, denied, fault, invalid, now_rfc3339, optional_str, phone::row, unavailable,
};

pub const MAX_GRANT_SECONDS: u64 = 3600;
pub const DEFAULT_GRANT_SECONDS: u64 = 300;
/// One phone read is capped so the escaped reply always fits a transport frame.
const PHONE_READ_LIMIT: u64 = 8 * 1024;

/// (project, device, pty) -> unix second the grant stops being valid.
pub type Grants = std::collections::BTreeMap<(String, String, String), u64>;

fn entity(device: &str, pty: &str) -> String {
    format!("pty-grant/{device}/{pty}")
}

impl Runtime {
    pub fn with_workspace(mut self, workspace: crate::workspace::Shared) -> Self {
        self.workspace = Some(workspace);
        self
    }

    fn workspace_call(
        &self,
        project: &str,
        method: &str,
        payload: &Object,
    ) -> Result<Object, Fault> {
        let shared = self.workspace.as_ref().ok_or_else(unavailable)?;
        let mut service = shared.lock().map_err(|_| unavailable())?;
        service.call(project, method, payload).map_err(|error| {
            // A PTY or workspace that does not exist for this project is the same
            // answer whether it belongs to nobody or to another project.
            let _ = error;
            invalid()
        })
    }

    fn grant_event(
        &mut self,
        project: &str,
        device: &str,
        pty: &str,
        kind: &str,
        expires_at: u64,
    ) -> Result<(), Fault> {
        let store = self.store.as_mut().map_err(|_| unavailable())?;
        let id = entity(device, pty);
        let rev = store
            .state(project, EntityType::Grant, &id)
            .map_err(fault)?
            .map_or(0, |existing| existing.rev);
        let mut payload = Object::new();
        payload.insert("grantee".into(), device.to_string().encode());
        payload.insert("pty_id".into(), pty.to_string().encode());
        payload.insert("expires_at".into(), expires_at.encode());
        let at = now_rfc3339()?;
        let op = format!(
            "{kind}/{}",
            knoblerd::random_id().map_err(|_| unavailable())?
        );
        self.workflow
            .record(
                store,
                Change {
                    project_id: project,
                    entity_type: EntityType::Grant,
                    entity_id: &id,
                    expected_rev: rev,
                    kind,
                    at: &at,
                    causation_op_id: &op,
                    complete_step: false,
                    payload: &[],
                    search_text: None,
                },
                &payload,
            )
            .map(|_| ())
            .map_err(fault)
    }

    /// Emit `device.grant.expired` for every grant whose time has passed.
    pub fn sweep_grants(&mut self) {
        let now = (self.clock)();
        let due: Vec<_> = self
            .grants
            .iter()
            .filter(|(_, until)| now >= **until)
            .map(|(key, until)| (key.clone(), *until))
            .collect();
        for ((project, device, pty), until) in due {
            self.grants
                .remove(&(project.clone(), device.clone(), pty.clone()));
            let _ = self.grant_event(&project, &device, &pty, "device.grant.expired", until);
        }
    }

    /// `device.grant`: owner-only. Lets one live device type into one PTY of the project.
    pub(super) fn device_grant(
        &mut self,
        project: &str,
        payload: &Object,
        result: &mut Object,
    ) -> Result<(), Fault> {
        let now = (self.clock)();
        let device = optional_str(payload, "device_id")?.ok_or_else(invalid)?;
        let pty = optional_str(payload, "pty_id")?.ok_or_else(invalid)?;
        let seconds = match payload.get("seconds") {
            None => DEFAULT_GRANT_SECONDS,
            Some(value) => u64::decode(value).map_err(|_| invalid())?,
        };
        if seconds == 0 || seconds > MAX_GRANT_SECONDS {
            return Err(invalid());
        }
        let store = self.store.as_ref().map_err(|_| unavailable())?;
        let live = row(store, project, &device)
            .is_some_and(|found| !found.revoked && now < found.trust_expires_at);
        if !live {
            return Err(invalid());
        }
        // The PTY must exist in this project's workspace.
        let listed = self.workspace_call(project, "workspace.pty.list", &Object::new())?;
        let exists = matches!(listed.get("terminals"), Some(Value::Array(items))
            if items.iter().any(|item| item.as_object().ok()
                .and_then(|o| o.get("id"))
                .and_then(|id| String::decode(id).ok())
                .is_some_and(|id| id == pty)));
        if !exists {
            return Err(invalid());
        }
        let expires_at = now.saturating_add(seconds);
        self.grant_event(project, &device, &pty, "device.grant.issued", expires_at)?;
        self.grants
            .insert((project.to_owned(), device, pty), expires_at);
        result.insert("expires_at".into(), expires_at.encode());
        Ok(())
    }

    /// `device.grant.revoke`: owner-only. One PTY, or every PTY of a device.
    pub(super) fn device_grant_revoke(
        &mut self,
        project: &str,
        payload: &Object,
        result: &mut Object,
    ) -> Result<(), Fault> {
        let device = optional_str(payload, "device_id")?.ok_or_else(invalid)?;
        let pty = optional_str(payload, "pty_id")?;
        let revoked = self.drop_grants(project, Some(&device), pty.as_deref());
        result.insert("revoked".into(), revoked.encode());
        Ok(())
    }

    /// Remove matching grants, journaling each. `device` None means every device of the project.
    pub(super) fn drop_grants(
        &mut self,
        project: &str,
        device: Option<&str>,
        pty: Option<&str>,
    ) -> u64 {
        let keys: Vec<_> = self
            .grants
            .iter()
            .filter(|((p, d, t), _)| {
                p == project && device.is_none_or(|x| x == d) && pty.is_none_or(|x| x == t)
            })
            .map(|(key, until)| (key.clone(), *until))
            .collect();
        let mut count = 0;
        for ((project, device, pty), until) in keys {
            self.grants
                .remove(&(project.clone(), device.clone(), pty.clone()));
            let _ = self.grant_event(&project, &device, &pty, "device.grant.revoked", until);
            count += 1;
        }
        count
    }

    /// `workspace.pty.*` for a paired phone. `list` and `read` are bound to the
    /// session's project (the caller already checked it); `write` needs a live grant.
    pub(super) fn phone_pty(
        &mut self,
        project: &str,
        method: &str,
        payload: &Object,
        result: &mut Object,
    ) -> Result<(), Fault> {
        let mut payload = payload.clone();
        match method {
            "workspace.pty.list" => {}
            "workspace.pty.read" => {
                let limit = match payload.get("limit") {
                    Some(value) => u64::decode(value).unwrap_or(PHONE_READ_LIMIT),
                    None => PHONE_READ_LIMIT,
                };
                payload.insert("limit".into(), limit.clamp(1, PHONE_READ_LIMIT).encode());
            }
            "workspace.pty.write" => {
                self.sweep_grants();
                let device = self.workflow.device.clone().ok_or_else(denied)?;
                let pty = optional_str(&payload, "id")?.ok_or_else(invalid)?;
                let granted = self.grants.contains_key(&(project.to_owned(), device, pty));
                if !granted {
                    self.notice = Some(
                        "אין הרשאת הקלדה במסוף הזה. הבעלים צריך לאשר אותה ב-Mac. דבר לא נשלח למסוף."
                            .into(),
                    );
                    return Err(denied());
                }
            }
            _ => return Err(denied()),
        }
        *result = self.workspace_call(project, method, &payload)?;
        Ok(())
    }
}

//! Daemon side of the phone transport: pairing offers, the device table kept
//! in the journal, and one signed device message at a time.
//!
//! Everything here runs under the runtime lock, so a revoke, a pairing and a
//! message never interleave. The journal (T28 `PairingRegistry`) is the only
//! durable state; the Mac identity and the pending offers live in memory.

use std::{
    collections::BTreeSet,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

use knobler_policy::pairing::{
    DaemonIdentity, DeviceMessage, IssuedOffer, PairConfirm, PairError, PairRequest,
    PairingRegistry, PinnedPeer, TlsIdentity,
};
use knobler_proto::{Object, Value, Wire};
use knobler_store::{EntityType, Store};

use super::{Fault, Runtime, Session, Subscription, denied, invalid, unavailable};
use knoblerd::{
    LanSpec,
    phone::{
        CODE_TTL, REPLY_BUDGET, TRUST_TTL, describe, phone_method, refusal, reply_frame, unhex,
    },
};

const MAX_PENDING: usize = 4;
const DEVICE_KINDS: [&str; 4] = [
    "device.pair",
    "device.revoke",
    "device.cursor",
    "device.off_lan",
];

/// The Mac identity, the TLS certificate derived from it, and open offers.
pub struct Phone {
    identity: DaemonIdentity,
    registries: std::collections::BTreeMap<String, PairingRegistry>,
    pending: Vec<Pending>,
    known: BTreeSet<(String, String)>,
    /// Each configured listener and the address it holds a socket on right now, if any.
    listeners: Vec<(LanSpec, Option<SocketAddr>)>,
}

impl Phone {
    /// Addresses a phone can be told to dial: the bound ones, and a fixed one even while it waits.
    fn addresses(&self) -> Vec<SocketAddr> {
        self.listeners
            .iter()
            .filter_map(|(spec, bound)| match (bound, spec) {
                (Some(bound), _) => Some(*bound),
                (None, LanSpec::Address(address)) => Some(*address),
                (None, LanSpec::Interface { .. }) => None,
            })
            .collect()
    }
}

struct Pending {
    project: String,
    device_public: [u8; 32],
    offer: IssuedOffer,
}

/// What the connection thread does with a session message.
pub enum Outcome {
    /// Write this frame and keep reading.
    Reply(Vec<u8>),
    /// Write this frame, then close the socket.
    Refuse(Vec<u8>),
}

pub enum Mode {
    Paired,
    Pairing,
    Unknown,
}

/// One device record as stored in the journal.
#[derive(Clone, Debug)]
pub struct Row {
    pub project: String,
    pub device_id: String,
    pub device_public: [u8; 32],
    pub trust_expires_at: u64,
    pub off_lan: bool,
    pub revoked: bool,
    pub next_seq: u64,
}

fn parse_row(project: &str, device_id: &str, text: &str) -> Option<Row> {
    let mut parts = text.split(' ');
    if parts.next()? != "v1" {
        return None;
    }
    let _mac = parts.next()?;
    let device_public = unhex::<32>(parts.next()?)?;
    let _se = parts.next()?;
    let trust_expires_at = parts.next()?.parse().ok()?;
    let off_lan = parts.next()? == "1";
    let revoked = parts.next()? == "1";
    let next_seq = parts.next()?.parse().ok()?;
    Some(Row {
        project: project.to_owned(),
        device_id: device_id.to_owned(),
        device_public,
        trust_expires_at,
        off_lan,
        revoked,
        next_seq,
    })
}

pub(super) fn row(store: &Store, project: &str, device_id: &str) -> Option<Row> {
    let event = store.state(project, EntityType::Grant, device_id).ok()??;
    if !DEVICE_KINDS.contains(&event.kind.as_str()) {
        return None;
    }
    let bytes = store.read_payload(&event.payload).ok()?;
    parse_row(project, device_id, std::str::from_utf8(&bytes).ok()?)
}

/// Every device in the journal, current state, in first-paired order.
pub fn scan(store: &Store) -> Vec<Row> {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    let mut after = 0;
    while let Ok(events) = store.events_after(after, 1024) {
        let Some(last) = events.last() else { break };
        after = last.seq;
        for event in &events {
            if event.entity_type == "grant"
                && event.kind == "device.pair"
                && seen.insert((event.project_id.clone(), event.entity_id.clone()))
                && let Some(found) = row(store, &event.project_id, &event.entity_id)
            {
                rows.push(found);
            }
        }
    }
    rows
}

fn registry<'a>(
    registries: &'a mut std::collections::BTreeMap<String, PairingRegistry>,
    project: &str,
) -> Result<&'a mut PairingRegistry, PairError> {
    if !registries.contains_key(project) {
        registries.insert(project.to_owned(), PairingRegistry::open(project)?);
    }
    registries.get_mut(project).ok_or(PairError::Invalid)
}

fn fault(error: PairError) -> Fault {
    match error {
        PairError::Store(_) | PairError::Tls => unavailable(),
        PairError::Revoked | PairError::Expired | PairError::OffLanDenied => denied(),
        _ => invalid(),
    }
}

impl Runtime {
    /// Turn the phone listener's identity on. Idempotent; returns the TLS
    /// identity the listener presents. The Mac key is per process: see REPORT.
    pub fn phone_enable(&mut self, specs: Vec<LanSpec>) -> Result<Arc<TlsIdentity>, PairError> {
        let now = (self.clock)();
        let identity = DaemonIdentity::generate("knobler-mac")?;
        let tls = Arc::new(identity.tls(now.saturating_add(TRUST_TTL * 5))?);
        let known = self
            .store
            .as_ref()
            .map(|store| {
                scan(store)
                    .into_iter()
                    .map(|row| (row.project, row.device_id))
                    .collect()
            })
            .unwrap_or_default();
        self.phone = Some(Phone {
            identity,
            registries: Default::default(),
            pending: Vec::new(),
            known,
            listeners: specs.into_iter().map(|spec| (spec, None)).collect(),
        });
        Ok(tls)
    }

    /// Record the address listener `index` holds a socket on now (`None`: it holds none).
    pub fn phone_listening(&mut self, index: usize, address: Option<SocketAddr>) {
        if let Some(entry) = self
            .phone
            .as_mut()
            .and_then(|phone| phone.listeners.get_mut(index))
        {
            entry.1 = address;
        }
    }

    /// Configured phone listeners and the address each holds a socket on, for `kn doctor`.
    pub fn phone_listeners(&self) -> Vec<(LanSpec, Option<SocketAddr>)> {
        self.phone
            .as_ref()
            .map_or_else(Vec::new, |phone| phone.listeners.clone())
    }

    /// Keys the TLS layer admits right now: live paired devices and the
    /// phones that were announced for an open pairing code.
    pub fn phone_peers(&mut self) -> Vec<PinnedPeer> {
        let now = (self.clock)();
        let (Ok(store), Some(phone)) = (self.store.as_ref(), self.phone.as_mut()) else {
            return Vec::new();
        };
        phone.pending.retain(|p| now < p.offer.code_expires_at);
        let mut peers = Vec::new();
        for (project, id) in &phone.known {
            if let Some(found) = row(store, project, id)
                && !found.revoked
                && now < found.trust_expires_at
            {
                peers.push(PinnedPeer {
                    public: found.device_public,
                    trust_expires_at: found.trust_expires_at,
                    off_lan: found.off_lan,
                });
            }
        }
        for pending in &phone.pending {
            peers.push(PinnedPeer {
                public: pending.device_public,
                trust_expires_at: pending.offer.code_expires_at,
                off_lan: false,
            });
        }
        peers
    }

    pub fn phone_classify(&mut self, public: [u8; 32]) -> Mode {
        let now = (self.clock)();
        let (Ok(store), Some(phone)) = (self.store.as_ref(), self.phone.as_ref()) else {
            return Mode::Unknown;
        };
        let paired = phone.known.iter().any(|(project, id)| {
            row(store, project, id).is_some_and(|found| {
                found.device_public == public && !found.revoked && now < found.trust_expires_at
            })
        });
        if paired {
            Mode::Paired
        } else if phone
            .pending
            .iter()
            .any(|p| p.device_public == public && now < p.offer.code_expires_at)
        {
            Mode::Pairing
        } else {
            Mode::Unknown
        }
    }

    /// `device.pair`: owner-only. Announces the phone key and issues one code.
    pub(super) fn device_pair(
        &mut self,
        project: &str,
        payload: &Object,
        result: &mut Object,
    ) -> Result<(), Fault> {
        let now = (self.clock)();
        let phone = self.phone.as_mut().ok_or_else(unavailable)?;
        let addresses = phone.addresses();
        if addresses.is_empty() {
            return Err(unavailable());
        }
        let device_public = super::optional_str(payload, "device_public")?
            .and_then(|text| unhex::<32>(&text))
            .ok_or_else(invalid)?;
        phone.pending.retain(|p| now < p.offer.code_expires_at);
        if phone.pending.len() >= MAX_PENDING {
            return Err((knobler_proto::ErrorKind::PolicyDenied, None));
        }
        let offer = registry(&mut phone.registries, project)
            .and_then(|reg| reg.issue_code(&phone.identity, now, now + CODE_TTL))
            .map_err(fault)?;
        result.insert("code".into(), offer.code.clone().encode());
        result.insert("code_expires_at".into(), offer.code_expires_at.encode());
        result.insert("mac_id".into(), offer.mac_id.clone().encode());
        result.insert(
            "mac_public".into(),
            knoblerd::hex(&offer.mac_public).encode(),
        );
        result.insert(
            "addresses".into(),
            Value::Array(
                addresses
                    .iter()
                    .map(|addr| addr.to_string().encode())
                    .collect(),
            ),
        );
        result.insert(
            "presentation".into(),
            format!(
                "קוד התאמה: {}\nבתוקף עד: {} (שניות יוניקס)\nהזינו אותו באפליקציה תוך {} שניות. הקוד חד־פעמי.",
                knoblerd::iso(&offer.code),
                knoblerd::iso(offer.code_expires_at),
                CODE_TTL
            )
            .encode(),
        );
        phone.pending.push(Pending {
            project: project.to_owned(),
            device_public,
            offer,
        });
        Ok(())
    }

    /// `device.list`: owner-only view of the devices paired for a project.
    pub(super) fn device_list(&self, project: &str, result: &mut Object) -> Result<(), Fault> {
        let now = (self.clock)();
        let store = self.store.as_ref().map_err(|_| unavailable())?;
        let devices = scan(store)
            .into_iter()
            .filter(|row| row.project == project)
            .map(|row| {
                let state = if row.revoked {
                    "revoked"
                } else if now >= row.trust_expires_at {
                    "expired"
                } else {
                    "active"
                };
                let mut object = Object::new();
                object.insert("device_id".into(), row.device_id.encode());
                object.insert("state".into(), state.to_string().encode());
                object.insert("trust_expires_at".into(), row.trust_expires_at.encode());
                object.insert("off_lan".into(), Value::Bool(row.off_lan));
                object.insert("next_seq".into(), row.next_seq.encode());
                Value::Object(object)
            })
            .collect();
        result.insert("devices".into(), Value::Array(devices));
        Ok(())
    }

    /// Revoke one device, or every live device of the project when `only` is
    /// None. Already-revoked devices count as zero, so a retry is harmless.
    pub(super) fn revoke_devices(
        &mut self,
        project: &str,
        only: Option<&str>,
        op_id: &str,
    ) -> Result<u64, Fault> {
        let now = (self.clock)();
        let store = match self.store.as_mut() {
            Ok(store) => store,
            Err(_) if only.is_none() => return Ok(0),
            Err(_) => return Err(unavailable()),
        };
        let targets: Vec<String> = match only {
            Some(id) => vec![id.to_owned()],
            None => scan(store)
                .into_iter()
                .filter(|row| row.project == project && !row.revoked)
                .map(|row| row.device_id)
                .collect(),
        };
        let mut registry = PairingRegistry::open(project).map_err(fault)?;
        let mut revoked = 0;
        for id in targets {
            match registry.revoke(store, &id, now, &format!("device.revoke/{op_id}/{id}")) {
                Ok(()) => revoked += 1,
                Err(PairError::Revoked) => {}
                Err(PairError::UnknownDevice) => return Err(invalid()),
                Err(error) => return Err(fault(error)),
            }
        }
        Ok(revoked)
    }

    /// Complete a pairing on the TLS channel. `public` is the verified TLS key.
    pub fn phone_pair(
        &mut self,
        public: [u8; 32],
        peer: IpAddr,
        request: &PairRequest,
    ) -> Result<PairConfirm, PairError> {
        let now = (self.clock)();
        let store = self.store.as_mut().map_err(|_| PairError::Invalid)?;
        let phone = self.phone.as_mut().ok_or(PairError::Invalid)?;
        phone.pending.retain(|p| now < p.offer.code_expires_at);
        let at = phone
            .pending
            .iter()
            .position(|p| p.device_public == public && request.device_public == public)
            .ok_or(PairError::CodeMismatch)?;
        let project = phone.pending[at].project.clone();
        let op = format!(
            "device.pair/{}",
            knoblerd::random_id().map_err(|_| PairError::Invalid)?
        );
        let confirm = registry(&mut phone.registries, &project)?.complete(
            store,
            &phone.identity,
            request,
            now,
            peer,
            now + TRUST_TTL,
            &op,
        )?;
        phone.pending.remove(at);
        phone.known.insert((project, request.device_id.clone()));
        Ok(confirm)
    }

    /// One signed device message: authenticate, then run the KCP command
    /// inside under a session bound to the device's project and trust expiry.
    pub fn phone_message(
        &mut self,
        public: [u8; 32],
        peer: IpAddr,
        bytes: &[u8],
        cursor: &mut Option<Subscription>,
    ) -> Outcome {
        let now = (self.clock)();
        let Ok(message) = DeviceMessage::decode(bytes) else {
            let (kind, text) = describe(PairError::Invalid);
            return Outcome::Refuse(refusal(kind, text, None));
        };
        let Ok(store) = self.store.as_mut() else {
            let (kind, text) = describe(PairError::Invalid);
            return Outcome::Refuse(refusal(kind, text, None));
        };
        let Some(phone) = self.phone.as_mut() else {
            let (kind, text) = describe(PairError::Invalid);
            return Outcome::Refuse(refusal(kind, text, None));
        };
        // The TLS key must be the key this device id was paired with.
        let found = phone
            .known
            .iter()
            .filter(|(_, id)| *id == message.device_id)
            .filter_map(|(project, id)| row(store, project, id))
            .find(|found| found.device_public == public);
        let Some(found) = found else {
            let (kind, text) = describe(PairError::UnknownDevice);
            return Outcome::Refuse(refusal(kind, text, None));
        };
        // A fresh operation id per delivery: an exact replay must hit the
        // sequence check, not the journal's same-operation idempotence.
        let Ok(random) = knoblerd::random_id() else {
            let (kind, text) = describe(PairError::Invalid);
            return Outcome::Refuse(refusal(kind, text, None));
        };
        let accepted = registry(&mut phone.registries, &found.project).and_then(|reg| {
            reg.accept_message(store, &message, now, peer, &format!("device.msg/{random}"))
        });
        if let Err(error) = accepted {
            let (kind, text) = describe(error);
            let hint = (error == PairError::Replayed)
                .then(|| row(store, &found.project, &found.device_id).map(|r| r.next_seq))
                .flatten();
            return Outcome::Refuse(refusal(kind, text, hint));
        }
        let session = Session {
            project: found.project,
            expires: found.trust_expires_at,
            device: true,
        };
        let raw = String::from_utf8(message.payload).unwrap_or_default();
        // Everything this command journals names the device that authenticated it.
        self.workflow.device = Some(message.device_id.clone());
        let reply = self.handle(raw.trim_end(), Some(&session), cursor);
        self.workflow.device = None;
        let mut events = reply.events;
        if let Ok(more) = self.events(cursor) {
            events.extend(more);
        }
        let response = reply.response.to_json().len();
        let mut used = response + 256;
        let mut out = Vec::new();
        for event in events {
            let encoded = event.encode();
            used += encoded.to_json().len() + 1;
            if used > REPLY_BUDGET {
                // Anything not sent is read again from the cursor on the next request.
                if let Some(cursor) = cursor {
                    cursor.seq = (event.seq as i64).saturating_sub(1).min(cursor.seq);
                }
                break;
            }
            out.push(encoded);
        }
        Outcome::Reply(reply_frame(reply.response, out))
    }
}

/// True for methods only the local owner may call.
pub fn owner_only(method: &str) -> bool {
    matches!(
        method,
        "device.pair" | "device.list" | "device.grant" | "device.grant.revoke"
    )
}

pub fn session_allows(session: &Session, method: &str) -> bool {
    if session.device {
        phone_method(method)
    } else {
        !method.starts_with("workspace.")
    }
}

use std::net::IpAddr;

use knobler_store::{Change, EntityType, Payload, Store};

use super::codec::{
    MAX_CODE_FAILURES, MAX_CODE_TTL, MAX_PAYLOAD, MAX_TRUST_TTL, MESSAGE_FUTURE_SKEW,
    MESSAGE_MAX_AGE, Record, code_hash, confirm_bytes, ct_eq, message_bytes, parse_record,
    record_payload, request_bytes, sha256, valid_device_id,
};
use super::error::{PairError, map_store};
use super::identity::{DaemonIdentity, verify};
use super::lan::is_approved_lan;

/// Code the owner shows to the phone. The plaintext exists only in this value.
#[derive(Clone, Eq, PartialEq)]
pub struct IssuedOffer {
    pub code: String,
    pub code_expires_at: u64,
    pub mac_id: String,
    pub mac_public: [u8; 32],
}

impl std::fmt::Debug for IssuedOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedOffer")
            .field("code", &"redacted")
            .field("code_expires_at", &self.code_expires_at)
            .field("mac_id", &self.mac_id)
            .finish()
    }
}

/// Phone → daemon pairing request. The signature is under the phone device key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PairRequest {
    pub device_id: String,
    pub device_public: [u8; 32],
    pub se_public: [u8; 32],
    pub code: String,
    pub code_expires_at: u64,
    pub mac_id: String,
    pub mac_public: [u8; 32],
    pub signature: [u8; 64],
}

/// Daemon → phone confirmation. The signature is under the Mac device key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PairConfirm {
    pub mac_id: String,
    pub mac_public: [u8; 32],
    pub device_id: String,
    pub device_public: [u8; 32],
    pub se_public: [u8; 32],
    pub trust_expires_at: u64,
    pub signature: [u8; 64],
}

/// A request on an established pair. `seq` is the phone's monotonic send counter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeviceMessage {
    pub device_id: String,
    pub recipient_id: String,
    pub seq: u64,
    pub sent_at: u64,
    pub payload: Vec<u8>,
    pub signature: [u8; 64],
}

impl DeviceMessage {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"KDM1");
        push_str(&mut out, &self.device_id);
        push_str(&mut out, &self.recipient_id);
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.sent_at.to_be_bytes());
        let len = u32::try_from(self.payload.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&self.payload);
        out.extend_from_slice(&self.signature);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PairError> {
        let rest = bytes.strip_prefix(b"KDM1").ok_or(PairError::Invalid)?;
        let (device_id, rest) = take_str(rest)?;
        let (recipient_id, rest) = take_str(rest)?;
        if rest.len() < 8 + 8 + 4 + 64 {
            return Err(PairError::Invalid);
        }
        let seq = u64::from_be_bytes(rest[0..8].try_into().map_err(|_| PairError::Invalid)?);
        let sent_at = u64::from_be_bytes(rest[8..16].try_into().map_err(|_| PairError::Invalid)?);
        let payload_len =
            u32::from_be_bytes(rest[16..20].try_into().map_err(|_| PairError::Invalid)?) as usize;
        if payload_len > MAX_PAYLOAD || rest.len() != 20 + payload_len + 64 {
            return Err(PairError::Invalid);
        }
        let payload = rest[20..20 + payload_len].to_vec();
        let mut signature = [0u8; 64];
        signature.copy_from_slice(&rest[20 + payload_len..]);
        Ok(Self {
            device_id,
            recipient_id,
            seq,
            sent_at,
            payload,
            signature,
        })
    }
}

fn push_str(out: &mut Vec<u8>, text: &str) {
    let len = u8::try_from(text.len()).unwrap_or(u8::MAX);
    out.push(len);
    out.extend_from_slice(&text.as_bytes()[..len as usize]);
}

fn take_str(bytes: &[u8]) -> Result<(String, &[u8]), PairError> {
    let len = *bytes.first().ok_or(PairError::Invalid)? as usize;
    if bytes.len() < 1 + len {
        return Err(PairError::Invalid);
    }
    let text = std::str::from_utf8(&bytes[1..1 + len]).map_err(|_| PairError::Invalid)?;
    if !valid_device_id(text) {
        return Err(PairError::Invalid);
    }
    Ok((text.to_owned(), &bytes[1 + len..]))
}

/// High-risk approval bound to a plan digest, revision and exclusive expiry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApprovalProof {
    pub plan_digest: [u8; 32],
    pub revision: u64,
    pub expires_at: u64,
    pub device_id: String,
    pub biometric: bool,
    pub signature: Option<[u8; 64]>,
}

struct Offer {
    code_hash: [u8; 32],
    code_expires_at: u64,
    mac_id: String,
    mac_public: [u8; 32],
    failures: u8,
    consumed: bool,
}

/// In-memory pairing offers plus the journal-backed device records for one project.
///
/// The caller serializes use with other journal writers. Offers do not survive a
/// restart; a code that was not completed simply expires.
pub struct PairingRegistry {
    project: String,
    offers: Vec<Offer>,
}

impl PairingRegistry {
    pub fn open(project: &str) -> Result<Self, PairError> {
        if project.is_empty() || project.len() > 4096 || project.contains('\0') {
            return Err(PairError::Invalid);
        }
        Ok(Self {
            project: project.to_owned(),
            offers: Vec::new(),
        })
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    /// Issue a single-use pairing code bound to this Mac. The code expires at
    /// `code_expires_at` (exclusive) and the window cannot exceed 180 seconds.
    pub fn issue_code(
        &mut self,
        mac: &DaemonIdentity,
        now: u64,
        code_expires_at: u64,
    ) -> Result<IssuedOffer, PairError> {
        if code_expires_at <= now || code_expires_at - now > MAX_CODE_TTL {
            return Err(PairError::Invalid);
        }
        let mut raw = [0u8; 16];
        DaemonIdentity::random_bytes(&mut raw)?;
        let code = super::codec::hex(&raw);
        self.offers.push(Offer {
            code_hash: code_hash(&code),
            code_expires_at,
            mac_id: mac.id().to_owned(),
            mac_public: mac.public(),
            failures: 0,
            consumed: false,
        });
        Ok(IssuedOffer {
            code,
            code_expires_at,
            mac_id: mac.id().to_owned(),
            mac_public: mac.public(),
        })
    }

    /// Finish mutual pairing. The peer address must be on the approved LAN.
    /// `trust_expires_at` is the exclusive end of the device's trust, chosen by
    /// the daemon, and is covered by the Mac's confirmation signature.
    pub fn complete(
        &mut self,
        store: &mut Store,
        mac: &DaemonIdentity,
        request: &PairRequest,
        now: u64,
        peer: IpAddr,
        trust_expires_at: u64,
        op_id: &str,
    ) -> Result<PairConfirm, PairError> {
        if !is_approved_lan(peer) {
            return Err(PairError::OffLanDenied);
        }
        if trust_expires_at <= now || trust_expires_at - now > MAX_TRUST_TTL {
            return Err(PairError::Invalid);
        }
        if !valid_device_id(&request.device_id)
            || request.device_id == mac.id()
            || request.device_public == request.se_public
            || request.mac_id != mac.id()
            || request.mac_public != mac.public()
        {
            return Err(PairError::Invalid);
        }
        let presented = self.classify_offer(request, now)?;
        let signed = request_bytes(
            &request.device_id,
            &request.device_public,
            &request.se_public,
            &request.code,
            request.code_expires_at,
            &request.mac_id,
            &request.mac_public,
        );
        verify(&request.device_public, &signed, &request.signature)?;
        let mut record = Record {
            mac_id: mac.id().to_owned(),
            device_public: request.device_public,
            se_public: request.se_public,
            trust_expires_at,
            off_lan: false,
            revoked: false,
            next_seq: 1,
            msg_hash: [0; 32],
            rev: 0,
        };
        let current = load_record(store, &self.project, &request.device_id)?;
        let expected_rev = current.map(|row| row.rev).unwrap_or(0);
        record.rev = expected_rev + 1;
        let payload = record_payload(&record);
        append(
            store,
            &self.project,
            &request.device_id,
            EntityType::Grant,
            expected_rev,
            "device.pair",
            now,
            op_id,
            payload.as_bytes(),
        )?;
        self.consume_code(&presented);
        let confirm_message = confirm_bytes(
            &presented,
            trust_expires_at,
            &request.device_id,
            &request.device_public,
            &request.se_public,
            mac.id(),
            &mac.public(),
        );
        Ok(PairConfirm {
            mac_id: mac.id().to_owned(),
            mac_public: mac.public(),
            device_id: request.device_id.clone(),
            device_public: request.device_public,
            se_public: request.se_public,
            trust_expires_at,
            signature: mac.key().sign(&confirm_message)?,
        })
    }

    pub fn revoke(
        &mut self,
        store: &mut Store,
        device_id: &str,
        now: u64,
        op_id: &str,
    ) -> Result<(), PairError> {
        let mut record =
            load_record(store, &self.project, device_id)?.ok_or(PairError::UnknownDevice)?;
        if record.revoked {
            return Err(PairError::Revoked);
        }
        record.revoked = true;
        let expected = record.rev;
        record.rev = expected + 1;
        let payload = record_payload(&record);
        append(
            store,
            &self.project,
            device_id,
            EntityType::Grant,
            expected,
            "device.revoke",
            now,
            op_id,
            payload.as_bytes(),
        )?;
        Ok(())
    }

    /// Owner decision that this already-paired device may be reached off the LAN.
    /// Pairing itself stays on the LAN. Revoked and expired devices cannot be enabled.
    pub fn allow_off_lan(
        &mut self,
        store: &mut Store,
        device_id: &str,
        now: u64,
        op_id: &str,
    ) -> Result<(), PairError> {
        let mut record =
            load_record(store, &self.project, device_id)?.ok_or(PairError::UnknownDevice)?;
        if record.revoked {
            return Err(PairError::Revoked);
        }
        if now >= record.trust_expires_at {
            return Err(PairError::Expired);
        }
        record.off_lan = true;
        let expected = record.rev;
        record.rev = expected + 1;
        let payload = record_payload(&record);
        append(
            store,
            &self.project,
            device_id,
            EntityType::Grant,
            expected,
            "device.off_lan",
            now,
            op_id,
            payload.as_bytes(),
        )?;
        Ok(())
    }

    /// Accept one device request. A revoked device fails before the payload is trusted.
    /// Replayed sequences and stale timestamps fail. The same `op_id` and the same
    /// bytes are idempotent.
    pub fn accept_message(
        &mut self,
        store: &mut Store,
        message: &DeviceMessage,
        now: u64,
        peer: IpAddr,
        op_id: &str,
    ) -> Result<(), PairError> {
        if message.payload.len() > MAX_PAYLOAD || message.seq == 0 {
            return Err(PairError::Invalid);
        }
        let record = load_record(store, &self.project, &message.device_id)?
            .ok_or(PairError::UnknownDevice)?;
        if record.revoked {
            return Err(PairError::Revoked);
        }
        if now >= record.trust_expires_at {
            return Err(PairError::Expired);
        }
        if !is_approved_lan(peer) && !record.off_lan {
            return Err(PairError::OffLanDenied);
        }
        if message.recipient_id != record.mac_id {
            return Err(PairError::Invalid);
        }
        let canonical = message_bytes(
            &message.device_id,
            &message.recipient_id,
            message.seq,
            message.sent_at,
            &message.payload,
        );
        verify(&record.device_public, &canonical, &message.signature)?;
        let digest = sha256(&canonical);
        if let Some(existing) = find_op(store, op_id)? {
            let same = existing.entity_id == message.device_id
                && existing.kind == "device.cursor"
                && payload_text(store, &existing.payload)?
                    == cursor_payload(&record, message.seq, digest);
            return if same {
                Ok(())
            } else {
                Err(PairError::Invalid)
            };
        }
        if message.sent_at.saturating_add(MESSAGE_MAX_AGE) <= now
            || message.sent_at > now.saturating_add(MESSAGE_FUTURE_SKEW)
        {
            return Err(PairError::TimestampExpired);
        }
        if message.seq != record.next_seq {
            return Err(PairError::Replayed);
        }
        let payload = cursor_payload(&record, message.seq, digest);
        append(
            store,
            &self.project,
            &message.device_id,
            EntityType::Grant,
            record.rev,
            "device.cursor",
            now,
            op_id,
            payload.as_bytes(),
        )?;
        Ok(())
    }

    /// Verify a Secure Enclave approval over the plan digest, revision and expiry.
    /// Unsigned, non-biometric, stale, expired and replayed approvals are rejected.
    /// A revoked or expired device cannot approve.
    pub fn verify_approval(
        &mut self,
        store: &mut Store,
        proof: &ApprovalProof,
        expected_digest: [u8; 32],
        expected_revision: u64,
        now: u64,
        op_id: &str,
    ) -> Result<(), PairError> {
        let record =
            load_record(store, &self.project, &proof.device_id)?.ok_or(PairError::UnknownDevice)?;
        if record.revoked {
            return Err(PairError::Revoked);
        }
        if now >= record.trust_expires_at {
            return Err(PairError::Expired);
        }
        if !proof.biometric {
            return Err(PairError::BiometricRequired);
        }
        let Some(signature) = proof.signature else {
            return Err(PairError::Unsigned);
        };
        if !valid_device_id(&proof.device_id) {
            return Err(PairError::Invalid);
        }
        let message = super::codec::approval_bytes(
            &proof.plan_digest,
            proof.revision,
            proof.expires_at,
            &proof.device_id,
        );
        verify(&record.se_public, &message, &signature)?;
        if proof.plan_digest != expected_digest || proof.revision != expected_revision {
            return Err(PairError::Stale);
        }
        // Keyed on the signed message: ECDSA signatures are malleable and randomized.
        let entity_id = format!("se:{}", super::codec::hex(&sha256(&message)));
        if store
            .state(&self.project, EntityType::PolicyDecision, &entity_id)
            .map_err(map_store)?
            .is_some()
        {
            return Err(PairError::Replayed);
        }
        if now >= proof.expires_at {
            return Err(PairError::Expired);
        }
        let payload = format!(
            "v1 {} {} {} {}",
            proof.device_id,
            super::codec::hex(&proof.plan_digest),
            proof.revision,
            proof.expires_at
        );
        append(
            store,
            &self.project,
            &entity_id,
            EntityType::PolicyDecision,
            0,
            "policy.se_approval",
            now,
            op_id,
            payload.as_bytes(),
        )?;
        Ok(())
    }

    /// Public view of a live device, for TLS pinning. Revoked and expired devices are omitted.
    pub fn pinned_peers(
        &self,
        store: &Store,
        now: u64,
    ) -> Result<Vec<super::tls::PinnedPeer>, PairError> {
        let mut peers = Vec::new();
        for event in store.events_after(0, u32::MAX).map_err(map_store)? {
            if event.project_id != self.project
                || event.entity_type != "grant"
                || event.kind != "device.pair"
            {
                continue;
            }
            let Some(record) = load_record(store, &self.project, &event.entity_id)? else {
                continue;
            };
            if record.revoked || now >= record.trust_expires_at {
                continue;
            }
            if peers
                .iter()
                .any(|peer: &super::tls::PinnedPeer| peer.public == record.device_public)
            {
                continue;
            }
            peers.push(super::tls::PinnedPeer {
                public: record.device_public,
                trust_expires_at: record.trust_expires_at,
                off_lan: record.off_lan,
            });
        }
        Ok(peers)
    }
}

fn cursor_payload(record: &Record, accepted_seq: u64, msg_hash: [u8; 32]) -> String {
    let mut next = record.clone();
    next.next_seq = accepted_seq.saturating_add(1);
    next.msg_hash = msg_hash;
    record_payload(&next)
}

fn load_record(store: &Store, project: &str, device_id: &str) -> Result<Option<Record>, PairError> {
    let Some(event) = store
        .state(project, EntityType::Grant, device_id)
        .map_err(map_store)?
    else {
        return Ok(None);
    };
    if !matches!(
        event.kind.as_str(),
        "device.pair" | "device.revoke" | "device.cursor" | "device.off_lan"
    ) {
        return Ok(None);
    }
    let text = payload_text(store, &event.payload)?;
    let mut record = parse_record(&text).ok_or(PairError::Invalid)?;
    record.rev = event.rev;
    Ok(Some(record))
}

fn payload_text(store: &Store, payload: &Payload) -> Result<String, PairError> {
    let bytes = store.read_payload(payload).map_err(map_store)?;
    String::from_utf8(bytes).map_err(|_| PairError::Invalid)
}

fn find_op(store: &Store, op_id: &str) -> Result<Option<knobler_store::Event>, PairError> {
    let events = store.events_after(0, u32::MAX).map_err(map_store)?;
    Ok(events
        .into_iter()
        .find(|event| event.causation_op_id == op_id))
}

fn append(
    store: &mut Store,
    project: &str,
    entity_id: &str,
    entity_type: EntityType,
    expected_rev: i64,
    kind: &str,
    now: u64,
    op_id: &str,
    payload: &[u8],
) -> Result<(), PairError> {
    if op_id.is_empty() || op_id.len() > 4096 || op_id.contains('\0') {
        return Err(PairError::Invalid);
    }
    let at = now.to_string();
    let event = store
        .append(Change {
            project_id: project,
            entity_type,
            entity_id,
            expected_rev,
            kind,
            at: &at,
            causation_op_id: op_id,
            complete_step: false,
            payload,
            search_text: None,
        })
        .map_err(map_store)?;
    let stored = payload_text(store, &event.payload)?;
    if event.entity_type != entity_name(entity_type)
        || event.entity_id != entity_id
        || event.kind != kind
        || event.at != at
        || stored.as_bytes() != payload
    {
        return Err(PairError::Invalid);
    }
    Ok(())
}

fn entity_name(kind: EntityType) -> &'static str {
    match kind {
        EntityType::Project => "project",
        EntityType::Plan => "plan",
        EntityType::Step => "step",
        EntityType::Attempt => "attempt",
        EntityType::Grant => "grant",
        EntityType::Receipt => "receipt",
        EntityType::EventCursor => "event_cursor",
        EntityType::PolicyDecision => "policy_decision",
    }
}

impl PairingRegistry {
    fn classify_offer(&mut self, request: &PairRequest, now: u64) -> Result<[u8; 32], PairError> {
        let presented = code_hash(&request.code);
        let mut mismatched = Vec::new();
        let mut matched = None;
        for (index, offer) in self.offers.iter().enumerate() {
            if offer.mac_id != request.mac_id
                || offer.mac_public != request.mac_public
                || offer.code_expires_at != request.code_expires_at
            {
                continue;
            }
            if ct_eq(&offer.code_hash, &presented) {
                matched = Some(index);
                break;
            }
            if !offer.consumed {
                mismatched.push(index);
            }
        }
        if let Some(index) = matched {
            let offer = &mut self.offers[index];
            if offer.consumed {
                return Err(PairError::CodeUsed);
            }
            if now >= offer.code_expires_at {
                offer.consumed = true;
                return Err(PairError::CodeExpired);
            }
            if offer.failures >= MAX_CODE_FAILURES {
                offer.consumed = true;
                return Err(PairError::CodeUsed);
            }
            return Ok(presented);
        }
        if mismatched.is_empty() {
            return Err(PairError::CodeMismatch);
        }
        for index in mismatched {
            let offer = &mut self.offers[index];
            offer.failures = offer.failures.saturating_add(1);
            if offer.failures >= MAX_CODE_FAILURES {
                offer.consumed = true;
            }
        }
        Err(PairError::CodeMismatch)
    }

    fn consume_code(&mut self, hash: &[u8; 32]) {
        if let Some(offer) = self
            .offers
            .iter_mut()
            .find(|offer| ct_eq(&offer.code_hash, hash))
        {
            offer.consumed = true;
        }
    }
}

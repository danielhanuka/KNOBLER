use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{SystemTime, UNIX_EPOCH};

use knobler_store::Store;

use crate::pairing::{
    ApprovalProof, DaemonIdentity, DeviceMessage, LanConn, PairError, PairingRegistry,
    PhoneIdentity, PinnedPeer, accept_mutual, connect_mutual,
};

use super::e2e::{self, Crypter, Frame, open_as_phone};
use super::error::{RemoteError, pair_code, pair_from_code};
use super::record;
use super::relay::HostedRelay;

/// Repeated inside approval and STOP payloads. A relay capture must not contain it.
pub const PLAINTEXT_MARKER: &[u8] = b"KNOBLER-T73-PLAINTEXT-MARKER";

/// Documentation address standing in for the phone's cellular address.
const CELLULAR: IpAddr = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathKind {
    Direct,
    Relay,
}

#[derive(Clone, Copy, Debug)]
pub enum DaemonClock {
    Fixed(u64),
    System,
}

impl DaemonClock {
    fn now(self) -> u64 {
        match self {
            Self::Fixed(now) => now,
            Self::System => unix_now(),
        }
    }
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlanBinding {
    pub digest: [u8; 32],
    pub revision: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LinkEvent {
    Marker,
    Approved { digest: [u8; 32], revision: u64 },
    Stopped,
}

/// Workers poll this. STOP from a paired phone is the only way it becomes set.
#[derive(Clone, Debug)]
pub struct RunGate {
    stopped: Arc<AtomicBool>,
}

impl RunGate {
    pub fn new() -> Self {
        Self {
            stopped: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl Default for RunGate {
    fn default() -> Self {
        Self::new()
    }
}

/// Queued by the owner while a session is open.
pub enum MacCmd {
    Revoke,
    AllowOffLan,
}

/// Where the phone should try. Relay is used only after direct fails, and only
/// when the pinned Mac record says the owner allowed off-LAN.
pub struct DialPlan {
    pub direct: Option<SocketAddr>,
    pub relay: Option<RelayService>,
    pub not_after: u64,
}

#[derive(Clone)]
pub struct RelayService {
    pub addr: SocketAddr,
    pub pin: PinnedPeer,
}

impl RelayService {
    pub fn from_relay(relay: &HostedRelay) -> Self {
        Self {
            addr: relay.local_addr(),
            pin: relay.pin(),
        }
    }
}

pub struct MacServe<'a> {
    pub mac: &'a DaemonIdentity,
    pub phone_id: &'a str,
    pub registry: &'a mut PairingRegistry,
    pub store: &'a mut Store,
    pub clock: DaemonClock,
    pub plan: PlanBinding,
    pub gate: &'a RunGate,
    pub commands: &'a Receiver<MacCmd>,
    pub max_messages: usize,
    pub not_after: u64,
}

/// Direct listener. Unspecified addresses are refused. A public address is
/// refused unless the owner has already allowed off-LAN for this link.
pub struct DirectListener {
    listener: TcpListener,
}

impl DirectListener {
    pub fn bind(addr: SocketAddr, owner_off_lan: bool) -> Result<Self, RemoteError> {
        if addr.ip().is_unspecified() || addr.ip().is_multicast() {
            return Err(RemoteError::PublicBind);
        }
        if !crate::pairing::is_approved_lan(addr.ip()) && !owner_off_lan {
            return Err(PairError::OffLanDenied.into());
        }
        let listener = TcpListener::bind(addr).map_err(|_| RemoteError::Unreachable)?;
        Ok(Self { listener })
    }

    pub fn local_addr(&self) -> Result<SocketAddr, RemoteError> {
        self.listener
            .local_addr()
            .map_err(|_| RemoteError::Unreachable)
    }
}

pub struct PhoneSession<'a> {
    phone: &'a PhoneIdentity,
    mac_id: String,
    seq: u64,
    path: PathKind,
    link: Link,
}

impl<'a> PhoneSession<'a> {
    /// Direct path first. The relay is the fallback when the owner allowed off-LAN.
    pub fn connect(
        phone: &'a PhoneIdentity,
        mac_id: &str,
        mac: &PinnedPeer,
        plan: &DialPlan,
    ) -> Result<Self, RemoteError> {
        if let Some(addr) = plan.direct {
            match Self::open_direct(phone, mac_id, mac, addr, plan.not_after) {
                Ok(session) => return Ok(session),
                Err(RemoteError::Pair(PairError::OffLanDenied)) => {
                    return Err(PairError::OffLanDenied.into());
                }
                Err(_) if plan.relay.is_some() && mac.off_lan => {}
                Err(_) => return Err(RemoteError::Unreachable),
            }
        } else if plan.relay.is_none() || !mac.off_lan {
            return Err(if plan.relay.is_some() {
                PairError::OffLanDenied.into()
            } else {
                RemoteError::Unreachable
            });
        }
        let relay = plan.relay.as_ref().ok_or(RemoteError::Unreachable)?;
        Self::open_relay(phone, mac_id, mac, relay, plan.not_after)
    }

    /// Relay path with no local off-LAN courtesy check. The Mac still enforces
    /// `device.off_lan` before it reads a command.
    pub fn open_relay(
        phone: &'a PhoneIdentity,
        mac_id: &str,
        mac: &PinnedPeer,
        relay: &RelayService,
        not_after: u64,
    ) -> Result<Self, RemoteError> {
        let send_tls = phone.tls(not_after)?;
        let mut send = connect_mutual(relay.addr, &send_tls, &relay.pin)?;
        Frame::write_frame(&mut send, b"PS")?;
        let recv_tls = phone.tls(not_after)?;
        let mut recv = connect_mutual(relay.addr, &recv_tls, &relay.pin)?;
        Frame::write_frame(&mut recv, b"PR")?;
        let crypter = open_as_phone(&mut send, &mut recv, phone, &mac.public)?;
        Ok(Self {
            phone,
            mac_id: mac_id.to_owned(),
            seq: 1,
            path: PathKind::Relay,
            link: Link::Relay(Box::new(RelayEnds {
                send,
                recv,
                crypter,
            })),
        })
    }

    pub fn path(&self) -> PathKind {
        self.path
    }

    pub fn approve(&mut self, proof: &ApprovalProof, sent_at: u64) -> Result<(), RemoteError> {
        self.send_payload(&encode_approval(proof), sent_at)
    }

    pub fn stop(&mut self, sent_at: u64) -> Result<(), RemoteError> {
        self.send_payload(b"STOP", sent_at)
    }

    pub fn send_payload(&mut self, payload: &[u8], sent_at: u64) -> Result<(), RemoteError> {
        let message = self
            .phone
            .sign_message(&self.mac_id, self.seq, sent_at, payload)?;
        self.transmit(&message.encode())?;
        self.seq = self.seq.saturating_add(1);
        Ok(())
    }

    /// Send the previous plaintext again under a fresh frame.
    pub fn replay_message(&mut self) -> Result<(), RemoteError> {
        let plain = self
            .link
            .last_plain()
            .ok_or(RemoteError::Rejected)?
            .to_vec();
        self.transmit(&plain)
    }

    /// Repeat the previous ciphertext bytes. On the relay this fails the nonce check.
    pub fn replay_ciphertext(&mut self) -> Result<(), RemoteError> {
        self.link.replay_sealed()?;
        match self.link.recv_app() {
            Ok(ack) => parse_ack(&ack),
            Err(_) => Err(RemoteError::Rejected),
        }
    }

    fn open_direct(
        phone: &'a PhoneIdentity,
        mac_id: &str,
        mac: &PinnedPeer,
        addr: SocketAddr,
        not_after: u64,
    ) -> Result<Self, RemoteError> {
        let tls = phone.tls(not_after)?;
        let conn = connect_mutual(addr, &tls, mac)?;
        Ok(Self {
            phone,
            mac_id: mac_id.to_owned(),
            seq: 1,
            path: PathKind::Direct,
            link: Link::Direct(Box::new(DirectEnds { conn, last: None })),
        })
    }

    fn transmit(&mut self, plain: &[u8]) -> Result<(), RemoteError> {
        self.link.send_app(plain)?;
        let ack = self.link.recv_app()?;
        parse_ack(&ack)
    }
}

pub fn serve_direct(
    listener: &DirectListener,
    duty: &mut MacServe<'_>,
) -> Result<Vec<LinkEvent>, RemoteError> {
    // Revocation and expiry are known before the handshake. The peer address,
    // and therefore the off-LAN check, is known only after accept.
    let material = record::screen(
        duty.registry,
        duty.store,
        duty.phone_id,
        duty.clock.now(),
        false,
    )?;
    let peers = vec![PinnedPeer {
        public: material.public,
        trust_expires_at: material.trust_expires_at,
        off_lan: material.off_lan,
    }];
    let tls = duty.mac.tls(duty.not_after)?;
    let mut conn = accept_mutual(&listener.listener, &tls, &peers)?;
    let peer_key = conn.peer_public;
    let peer_ip = conn.peer_addr.ip();
    let off_lan = !crate::pairing::is_approved_lan(peer_ip);
    if let Err(err) = record::admit(
        duty.registry,
        duty.store,
        duty.phone_id,
        &peer_key,
        duty.clock.now(),
        off_lan,
    ) {
        let _ = write_status(&mut conn, &err);
        return Err(err);
    }
    let mut link = Link::Direct(Box::new(DirectEnds { conn, last: None }));
    session_loop(&mut link, duty, peer_ip, off_lan)
}

pub fn serve_relay(
    relay: &RelayService,
    duty: &mut MacServe<'_>,
) -> Result<Vec<LinkEvent>, RemoteError> {
    let tls = duty.mac.tls(duty.not_after)?;
    let mut send = connect_mutual(relay.addr, &tls, &relay.pin)?;
    Frame::write_frame(&mut send, b"MS")?;
    let tls = duty.mac.tls(duty.not_after)?;
    let mut recv = connect_mutual(relay.addr, &tls, &relay.pin)?;
    Frame::write_frame(&mut recv, b"MR")?;
    let mac_public = duty.mac.public();
    // The journal decision does not depend on the hello. The frame is read so
    // the phone can receive a refusal, and it is parsed only when the journal
    // already allowed this device.
    let decision = record::screen(
        duty.registry,
        duty.store,
        duty.phone_id,
        duty.clock.now(),
        true,
    );
    let frame = Frame::read_frame(&mut recv)?;
    if let Err(err) = decision {
        if let RemoteError::Pair(pair) = err {
            let _ = e2e::reject_phone(&mut send, pair);
            return Err(RemoteError::Pair(pair));
        }
        return Err(err);
    }
    let phone = e2e::hello_from_frame(&frame, &mac_public)?;
    if let Err(err) = record::admit(
        duty.registry,
        duty.store,
        duty.phone_id,
        &phone.public,
        duty.clock.now(),
        true,
    ) {
        if let RemoteError::Pair(pair) = err {
            let _ = e2e::reject_phone(&mut send, pair);
            return Err(RemoteError::Pair(pair));
        }
        return Err(err);
    }
    let crypter = e2e::finish_mac(&mut send, duty.mac, &phone)?;
    let mut link = Link::Relay(Box::new(RelayEnds {
        send,
        recv,
        crypter,
    }));
    session_loop(&mut link, duty, CELLULAR, true)
}

fn session_loop(
    link: &mut Link,
    duty: &mut MacServe<'_>,
    peer: IpAddr,
    off_lan: bool,
) -> Result<Vec<LinkEvent>, RemoteError> {
    let mut events = Vec::new();
    let mut control = 0u64;
    for index in 1..=duty.max_messages {
        if drain(duty, &mut control)? {
            let revoked = RemoteError::Pair(PairError::Revoked);
            let _ = link.send_app(&status_frame(Err(&revoked)));
            return Err(revoked);
        }
        if let Err(err) = record::admit(
            duty.registry,
            duty.store,
            duty.phone_id,
            &phone_public(duty)?,
            duty.clock.now(),
            off_lan,
        ) {
            let _ = link.send_app(&status_frame(Err(&err)));
            return Err(err);
        }
        let plain = match link.recv_app() {
            Ok(plain) => plain,
            Err(err) => {
                if events.is_empty() {
                    return Err(err);
                }
                return Ok(events);
            }
        };
        if drain(duty, &mut control)? {
            let revoked = RemoteError::Pair(PairError::Revoked);
            let _ = link.send_app(&status_frame(Err(&revoked)));
            return Err(revoked);
        }
        match dispatch(duty, &plain, peer, index) {
            Ok(Step::Continue(event)) => {
                events.push(event);
                link.send_app(&status_frame(Ok(())))?;
            }
            Ok(Step::Stop(event)) => {
                events.push(event);
                link.send_app(&status_frame(Ok(())))?;
                return Ok(events);
            }
            Err(err) => {
                let fatal = fatal(&err);
                let _ = link.send_app(&status_frame(Err(&err)));
                if fatal {
                    return Err(err);
                }
            }
        }
    }
    Ok(events)
}

fn phone_public(duty: &MacServe<'_>) -> Result<[u8; 32], RemoteError> {
    Ok(record::load(duty.registry, duty.store, duty.phone_id)?.public)
}

fn drain(duty: &mut MacServe<'_>, control: &mut u64) -> Result<bool, RemoteError> {
    let mut dead = false;
    loop {
        match duty.commands.try_recv() {
            Ok(MacCmd::Revoke) => {
                *control = control.saturating_add(1);
                let op = format!("remote-revoke-{control}");
                match duty
                    .registry
                    .revoke(duty.store, duty.phone_id, duty.clock.now(), &op)
                {
                    Ok(()) | Err(PairError::Revoked) => dead = true,
                    Err(err) => return Err(err.into()),
                }
            }
            Ok(MacCmd::AllowOffLan) => {
                *control = control.saturating_add(1);
                let op = format!("remote-offlan-{control}");
                duty.registry
                    .allow_off_lan(duty.store, duty.phone_id, duty.clock.now(), &op)?;
            }
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
        }
    }
    Ok(dead)
}

enum Step {
    Continue(LinkEvent),
    Stop(LinkEvent),
}

fn dispatch(
    duty: &mut MacServe<'_>,
    plain: &[u8],
    peer: IpAddr,
    index: usize,
) -> Result<Step, RemoteError> {
    let message =
        DeviceMessage::decode(plain).map_err(|_| RemoteError::Pair(PairError::Invalid))?;
    if message.device_id != duty.phone_id || message.recipient_id != duty.mac.id() {
        return Err(PairError::Invalid.into());
    }
    let now = duty.clock.now();
    // A rejected approval must not consume the send sequence. The journal write
    // inside verify_approval is the acceptance record; the cursor moves only after.
    if message.payload.starts_with(b"APR1") {
        let proof = decode_approval(&message.payload)?;
        if proof.device_id != message.device_id {
            return Err(PairError::Invalid.into());
        }
        let op = format!("remote-ap-{}-{index}", duty.phone_id);
        duty.registry.verify_approval(
            duty.store,
            &proof,
            duty.plan.digest,
            duty.plan.revision,
            now,
            &op,
        )?;
        let op = format!("remote-msg-{}-{index}", duty.phone_id);
        duty.registry
            .accept_message(duty.store, &message, now, peer, &op)?;
        return Ok(Step::Continue(LinkEvent::Approved {
            digest: proof.plan_digest,
            revision: proof.revision,
        }));
    }
    let op = format!("remote-msg-{}-{index}", duty.phone_id);
    duty.registry
        .accept_message(duty.store, &message, now, peer, &op)?;
    if message.payload.starts_with(PLAINTEXT_MARKER) {
        return Ok(Step::Continue(LinkEvent::Marker));
    }
    if message.payload == b"STOP" {
        duty.gate.stop();
        return Ok(Step::Stop(LinkEvent::Stopped));
    }
    Err(PairError::Invalid.into())
}

fn fatal(err: &RemoteError) -> bool {
    matches!(
        err,
        RemoteError::Pair(
            PairError::Revoked
                | PairError::Expired
                | PairError::OffLanDenied
                | PairError::UnknownDevice
                | PairError::Store(_)
                | PairError::Tls
        ) | RemoteError::Rejected
            | RemoteError::Unauthenticated
    )
}

fn status_frame(result: Result<(), &RemoteError>) -> Vec<u8> {
    let code = match result {
        Ok(()) => 0,
        Err(RemoteError::Pair(err)) => pair_code(*err),
        Err(_) => pair_code(PairError::Invalid),
    };
    let mut out = b"ACK1".to_vec();
    out.push(code);
    out
}

fn write_status(conn: &mut LanConn, err: &RemoteError) -> Result<(), RemoteError> {
    Frame::write_frame(conn, &status_frame(Err(err)))
}

fn parse_ack(frame: &[u8]) -> Result<(), RemoteError> {
    if frame.len() == 5 && &frame[..4] == b"ACK1" {
        if frame[4] == 0 {
            Ok(())
        } else {
            Err(pair_from_code(frame[4]).into())
        }
    } else if frame.len() == 5 && &frame[..4] == b"NAK1" {
        Err(pair_from_code(frame[4]).into())
    } else {
        Err(RemoteError::Rejected)
    }
}

fn encode_approval(proof: &ApprovalProof) -> Vec<u8> {
    let mut out = b"APR1".to_vec();
    out.extend_from_slice(&proof.plan_digest);
    out.extend_from_slice(&proof.revision.to_be_bytes());
    out.extend_from_slice(&proof.expires_at.to_be_bytes());
    let id = proof.device_id.as_bytes();
    let len = u8::try_from(id.len()).unwrap_or(u8::MAX);
    out.push(len);
    out.extend_from_slice(&id[..len as usize]);
    out.push(u8::from(proof.biometric));
    match proof.signature {
        Some(sig) => {
            out.push(1);
            out.extend_from_slice(&sig);
        }
        None => out.push(0),
    }
    out
}

fn decode_approval(bytes: &[u8]) -> Result<ApprovalProof, RemoteError> {
    if bytes.len() < 4 + 32 + 8 + 8 + 1 + 1 + 1 || &bytes[..4] != b"APR1" {
        return Err(PairError::Invalid.into());
    }
    let mut plan_digest = [0u8; 32];
    plan_digest.copy_from_slice(&bytes[4..36]);
    let mut revision_raw = [0u8; 8];
    revision_raw.copy_from_slice(&bytes[36..44]);
    let mut expires_raw = [0u8; 8];
    expires_raw.copy_from_slice(&bytes[44..52]);
    let id_len = bytes[52] as usize;
    if bytes.len() < 53 + id_len + 2 {
        return Err(PairError::Invalid.into());
    }
    let device_id = std::str::from_utf8(&bytes[53..53 + id_len])
        .map_err(|_| RemoteError::Pair(PairError::Invalid))?
        .to_owned();
    let biometric = match bytes[53 + id_len] {
        0 => false,
        1 => true,
        _ => return Err(PairError::Invalid.into()),
    };
    let sig_at = 54 + id_len;
    let signature = match bytes.get(sig_at) {
        Some(0) if bytes.len() == sig_at + 1 => None,
        Some(1) if bytes.len() == sig_at + 1 + 64 => {
            let mut sig = [0u8; 64];
            sig.copy_from_slice(&bytes[sig_at + 1..]);
            Some(sig)
        }
        _ => return Err(PairError::Invalid.into()),
    };
    Ok(ApprovalProof {
        plan_digest,
        revision: u64::from_be_bytes(revision_raw),
        expires_at: u64::from_be_bytes(expires_raw),
        device_id,
        biometric,
        signature,
    })
}

enum Link {
    Direct(Box<DirectEnds>),
    Relay(Box<RelayEnds>),
}

struct DirectEnds {
    conn: LanConn,
    last: Option<Vec<u8>>,
}

struct RelayEnds {
    send: LanConn,
    recv: LanConn,
    crypter: Crypter,
}

impl Link {
    fn send_app(&mut self, plain: &[u8]) -> Result<(), RemoteError> {
        match self {
            Self::Direct(end) => {
                end.last = Some(plain.to_vec());
                Frame::write_frame(&mut end.conn, plain)
            }
            Self::Relay(end) => {
                let sealed = end.crypter.seal(plain)?;
                Frame::write_frame(&mut end.send, &sealed)
            }
        }
    }

    fn recv_app(&mut self) -> Result<Vec<u8>, RemoteError> {
        match self {
            Self::Direct(end) => Frame::read_frame(&mut end.conn),
            Self::Relay(end) => {
                let sealed = Frame::read_frame(&mut end.recv)?;
                end.crypter.open(&sealed)
            }
        }
    }

    fn last_plain(&self) -> Option<&[u8]> {
        match self {
            Self::Direct(end) => end.last.as_deref(),
            Self::Relay(end) => end.crypter.last_plain(),
        }
    }

    fn replay_sealed(&mut self) -> Result<(), RemoteError> {
        match self {
            Self::Direct(end) => {
                let last = end.last.clone().ok_or(RemoteError::Rejected)?;
                Frame::write_frame(&mut end.conn, &last)
            }
            Self::Relay(end) => {
                let last = end
                    .crypter
                    .last_sealed()
                    .ok_or(RemoteError::Rejected)?
                    .to_vec();
                Frame::write_frame(&mut end.send, &last)
            }
        }
    }
}

impl Frame for LanConn {
    fn write_frame(&mut self, bytes: &[u8]) -> Result<(), RemoteError> {
        LanConn::write_frame(self, bytes).map_err(RemoteError::from)
    }

    fn read_frame(&mut self) -> Result<Vec<u8>, RemoteError> {
        LanConn::read_frame(self).map_err(RemoteError::from)
    }
}

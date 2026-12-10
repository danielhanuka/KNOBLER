use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rustls::ServerConfig;

use crate::pairing::{DeviceKey, PinnedPeer};

use super::e2e::Frame;
use super::error::RemoteError;
use super::pipe::{self, TlsPipe};
use super::record::ct_eq;

const PHONE_SEND: &[u8] = b"PS";
const PHONE_RECV: &[u8] = b"PR";
const MAC_SEND: &[u8] = b"MS";
const MAC_RECV: &[u8] = b"MR";

/// Owner-hosted blind relay. It authenticates the paired keys, then copies frames.
/// The copied bytes are ciphertext of the phone-to-Mac channel plus the key-exchange
/// hello. The relay has no key for that channel.
pub struct HostedRelay {
    addr: SocketAddr,
    public: [u8; 32],
    trust_expires_at: u64,
    peers: Arc<Mutex<Vec<PinnedPeer>>>,
    forwarded: Arc<Mutex<Vec<u8>>>,
    seen: Arc<Mutex<Vec<[u8; 32]>>>,
    shutdown: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    coord_thread: Option<JoinHandle<()>>,
}

impl HostedRelay {
    /// Bind the owner relay. `0.0.0.0` is allowed here because every accepted
    /// connection must present a pinned device key before a single frame is copied.
    /// The Mac's own direct listener refuses an unspecified address.
    pub fn bind(
        addr: SocketAddr,
        mac: [u8; 32],
        phone: [u8; 32],
        trust_expires_at: u64,
    ) -> Result<Self, RemoteError> {
        if mac == phone {
            return Err(RemoteError::Rejected);
        }
        let relay_key = DeviceKey::generate().map_err(RemoteError::from)?;
        let peers = Arc::new(Mutex::new(vec![
            PinnedPeer {
                public: mac,
                trust_expires_at,
                off_lan: true,
            },
            PinnedPeer {
                public: phone,
                trust_expires_at,
                off_lan: true,
            },
        ]));
        let (config, public) =
            pipe::server_config(&relay_key, Arc::clone(&peers), trust_expires_at)?;
        let listener = TcpListener::bind(addr).map_err(|_| RemoteError::Unreachable)?;
        listener
            .set_nonblocking(true)
            .map_err(|_| RemoteError::Unreachable)?;
        let bound = listener
            .local_addr()
            .map_err(|_| RemoteError::Unreachable)?;
        let forwarded = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let coord_forwarded = Arc::clone(&forwarded);
        let coord_shutdown = Arc::clone(&shutdown);
        let coord_thread = thread::spawn(move || coordinate(rx, coord_forwarded, coord_shutdown));
        let accept_shutdown = Arc::clone(&shutdown);
        let accept_seen = Arc::clone(&seen);
        let accept_thread = thread::spawn(move || {
            accept_loop(
                listener,
                config,
                tx,
                accept_shutdown,
                accept_seen,
                mac,
                phone,
            );
        });
        Ok(Self {
            addr: bound,
            public,
            trust_expires_at,
            peers,
            forwarded,
            seen,
            shutdown,
            accept_thread: Some(accept_thread),
            coord_thread: Some(coord_thread),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn pin(&self) -> PinnedPeer {
        PinnedPeer {
            public: self.public,
            trust_expires_at: self.trust_expires_at,
            off_lan: true,
        }
    }

    /// Bytes the relay copied between the peers, including length prefixes.
    pub fn forwarded(&self) -> Vec<u8> {
        self.forwarded
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Device keys that completed mutual TLS and presented a link role.
    pub fn authenticated_peers(&self) -> Vec<[u8; 32]> {
        self.seen
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// Drop a device from the allow-list. Later handshakes fail. Open pipes are
    /// the daemon's to close: the relay cannot see which commands they carry.
    pub fn revoke_peer(&self, public: &[u8; 32]) {
        if let Ok(mut peers) = self.peers.lock() {
            peers.retain(|peer| !ct_eq(&peer.public, public));
        }
    }
}

impl Drop for HostedRelay {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.coord_thread.take() {
            let _ = handle.join();
        }
    }
}

struct Admitted {
    role: &'static [u8],
    pipe: TlsPipe,
    peer: [u8; 32],
}

fn accept_loop(
    listener: TcpListener,
    config: Arc<ServerConfig>,
    tx: Sender<Admitted>,
    shutdown: Arc<AtomicBool>,
    seen: Arc<Mutex<Vec<[u8; 32]>>>,
    mac: [u8; 32],
    phone: [u8; 32],
) {
    while !shutdown.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((tcp, _)) => {
                let config = Arc::clone(&config);
                let tx = tx.clone();
                let seen = Arc::clone(&seen);
                thread::spawn(move || {
                    if let Ok(admitted) = admit_one(tcp, config, mac, phone) {
                        if let Ok(mut guard) = seen.lock() {
                            guard.push(admitted.peer);
                        }
                        let _ = tx.send(admitted);
                    }
                });
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(_) => break,
        }
    }
}

fn admit_one(
    tcp: TcpStream,
    config: Arc<ServerConfig>,
    mac: [u8; 32],
    phone: [u8; 32],
) -> Result<Admitted, RemoteError> {
    let (mut pipe, peer) = pipe::handshake(tcp, config)?;
    let role_frame = pipe.read_frame()?;
    // The phone key may only sit in the phone slots, and the Mac key only in
    // the Mac slots. Either key is allow-listed, so the role has to be bound.
    let role = match role_frame.as_slice() {
        PHONE_SEND if ct_eq(&peer, &phone) => PHONE_SEND,
        PHONE_RECV if ct_eq(&peer, &phone) => PHONE_RECV,
        MAC_SEND if ct_eq(&peer, &mac) => MAC_SEND,
        MAC_RECV if ct_eq(&peer, &mac) => MAC_RECV,
        _ => return Err(RemoteError::Unauthenticated),
    };
    Ok(Admitted { role, pipe, peer })
}

struct Slots {
    phone_send: Option<TlsPipe>,
    phone_recv: Option<TlsPipe>,
    mac_send: Option<TlsPipe>,
    mac_recv: Option<TlsPipe>,
}

fn coordinate(
    rx: mpsc::Receiver<Admitted>,
    forwarded: Arc<Mutex<Vec<u8>>>,
    shutdown: Arc<AtomicBool>,
) {
    let mut slots = Slots {
        phone_send: None,
        phone_recv: None,
        mac_send: None,
        mac_recv: None,
    };
    while !shutdown.load(Ordering::Relaxed) {
        let admitted = match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(admitted) => admitted,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match admitted.role {
            PHONE_SEND => slots.phone_send = Some(admitted.pipe),
            PHONE_RECV => slots.phone_recv = Some(admitted.pipe),
            MAC_SEND => slots.mac_send = Some(admitted.pipe),
            MAC_RECV => slots.mac_recv = Some(admitted.pipe),
            _ => {}
        }
        if slots.phone_send.is_some()
            && slots.phone_recv.is_some()
            && slots.mac_send.is_some()
            && slots.mac_recv.is_some()
        {
            let phone_send = slots.phone_send.take();
            let mac_recv = slots.mac_recv.take();
            let mac_send = slots.mac_send.take();
            let phone_recv = slots.phone_recv.take();
            if let (Some(src), Some(dst)) = (phone_send, mac_recv) {
                let forwarded = Arc::clone(&forwarded);
                thread::spawn(move || splice(src, dst, forwarded));
            }
            if let (Some(src), Some(dst)) = (mac_send, phone_recv) {
                let forwarded = Arc::clone(&forwarded);
                thread::spawn(move || splice(src, dst, forwarded));
            }
        }
    }
}

/// Copy one direction. The body is not inspected.
fn splice(mut src: TlsPipe, mut dst: TlsPipe, forwarded: Arc<Mutex<Vec<u8>>>) {
    while let Ok(frame) = src.read_frame() {
        let Ok(len) = u32::try_from(frame.len()) else {
            break;
        };
        if let Ok(mut capture) = forwarded.lock() {
            capture.extend_from_slice(&len.to_be_bytes());
            capture.extend_from_slice(&frame);
        }
        if dst.write_frame(&frame).is_err() {
            break;
        }
    }
}

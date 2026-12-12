//! Phone-facing listener: KCP over mutual TLS 1.3 on approved local-network
//! addresses only. The address is bound through `bind_approved_lan`, so a
//! public, CGNAT or unspecified address never gets a socket. Admission is by
//! pinned device key, rechecked against the journal for every connection.

use std::{
    net::{SocketAddr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use knobler_policy::pairing::{LanConn, accept_mutual};
use knoblerd::{
    LanSpec, Rebind,
    phone::{decode_pair_request, describe, encode_pair_confirm, refusal},
    rebind,
};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::rpc::{
    Shared,
    phone::{Mode, Outcome},
};

const WAIT: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};

/// How often the interface addresses are read again.
const RESOLVE_EVERY: Duration = Duration::from_secs(5);

/// Keeps the phone listener `index` on whatever address `spec` names now: reads the interfaces
/// every few seconds and, when the address moved, vanished or came back, closes the old socket
/// and binds the new one (still only through `bind_approved_lan`). `first` is the socket bound
/// at start, if the address was already there.
pub fn maintain(
    index: usize,
    spec: LanSpec,
    first: Option<TcpListener>,
    runtime: Shared,
    tls: Arc<knobler_policy::pairing::TlsIdentity>,
) {
    let mut current: Option<(SocketAddr, Arc<AtomicBool>)> = None;
    if let Some(listener) = first {
        current = start(index, listener, &runtime, &tls);
    }
    loop {
        thread::sleep(RESOLVE_EVERY);
        // An unreadable interface list changes nothing: the state is not guessed.
        let Some(list) = knoblerd::interfaces() else {
            continue;
        };
        let bound = current.as_ref().map(|(address, _)| *address);
        let want = match rebind(&spec, bound, &list) {
            Rebind::Keep => continue,
            Rebind::Close => None,
            Rebind::Bind(address) => Some(address),
        };
        if let Some((_, stop)) = current.take() {
            stop.store(true, Ordering::SeqCst);
            match runtime.lock() {
                Ok(mut runtime) => runtime.phone_listening(index, None),
                Err(_) => return,
            }
        }
        if let Some(address) = want {
            match knobler_policy::pairing::bind_approved_lan(address) {
                Ok(listener) => current = start(index, listener, &runtime, &tls),
                Err(_) => eprintln!(
                    "לא ניתן להאזין בכתובת {}. הניסיון יחזור בעוד כמה שניות.",
                    knoblerd::iso(address)
                ),
            }
        }
    }
}

fn start(
    index: usize,
    listener: TcpListener,
    runtime: &Shared,
    tls: &Arc<knobler_policy::pairing::TlsIdentity>,
) -> Option<(SocketAddr, Arc<AtomicBool>)> {
    let address = listener.local_addr().ok()?;
    let stop = Arc::new(AtomicBool::new(false));
    runtime.lock().ok()?.phone_listening(index, Some(address));
    let (runtime, tls, flag) = (runtime.clone(), tls.clone(), stop.clone());
    thread::spawn(move || serve(listener, runtime, tls, &flag));
    Some((address, stop))
}

fn serve(
    listener: TcpListener,
    runtime: Shared,
    tls: Arc<knobler_policy::pairing::TlsIdentity>,
    stop: &AtomicBool,
) {
    while !stop.load(Ordering::SeqCst) {
        // Wait for a connection first, then read the live pin list, so a device
        // paired or revoked a moment ago is judged by the current journal.
        let mut fds = [PollFd::new(&listener, PollFlags::IN)];
        match poll(&mut fds, Some(&WAIT)) {
            Ok(0) => continue,
            Ok(_) => {}
            Err(_) => {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
        }
        let peers = match runtime.lock() {
            Ok(mut runtime) => runtime.phone_peers(),
            Err(_) => return,
        };
        let Ok(conn) = accept_mutual(&listener, &tls, &peers) else {
            continue;
        };
        let runtime = runtime.clone();
        thread::spawn(move || connection(conn, &runtime));
    }
}

fn connection(mut conn: LanConn, runtime: &Shared) {
    let public = conn.peer_public;
    let peer = conn.peer_addr.ip();
    let mode = match runtime.lock() {
        Ok(mut runtime) => runtime.phone_classify(public),
        Err(_) => return,
    };
    match mode {
        Mode::Unknown => {}
        Mode::Pairing => {
            let Ok(bytes) = conn.read_frame() else { return };
            let reply = match decode_pair_request(&bytes) {
                None => refusal(
                    "invalid",
                    describe(knobler_policy::pairing::PairError::Invalid).1,
                    None,
                ),
                Some(request) => {
                    let result = match runtime.lock() {
                        Ok(mut runtime) => runtime.phone_pair(public, peer, &request),
                        Err(_) => return,
                    };
                    match result {
                        Ok(confirm) => encode_pair_confirm(&confirm),
                        Err(error) => {
                            let (kind, text) = describe(error);
                            refusal(kind, text, None)
                        }
                    }
                }
            };
            let _ = conn.write_frame(&reply);
        }
        Mode::Paired => {
            let mut cursor = None;
            loop {
                let Ok(bytes) = conn.read_frame() else { return };
                let outcome = match runtime.lock() {
                    Ok(mut runtime) => runtime.phone_message(public, peer, &bytes, &mut cursor),
                    Err(_) => return,
                };
                match outcome {
                    Outcome::Reply(frame) => {
                        if conn.write_frame(&frame).is_err() {
                            return;
                        }
                    }
                    Outcome::Refuse(frame) => {
                        let _ = conn.write_frame(&frame);
                        return;
                    }
                }
            }
        }
    }
}

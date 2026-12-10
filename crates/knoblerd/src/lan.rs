//! Phone-facing listener: KCP over mutual TLS 1.3 on approved local-network
//! addresses only. The address is bound through `bind_approved_lan`, so a
//! public, CGNAT or unspecified address never gets a socket. Admission is by
//! pinned device key, rechecked against the journal for every connection.

use std::{net::TcpListener, sync::Arc, thread, time::Duration};

use knobler_policy::pairing::{LanConn, accept_mutual};
use knoblerd::phone::{decode_pair_request, describe, encode_pair_confirm, refusal};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::rpc::{
    Shared,
    phone::{Mode, Outcome},
};

const WAIT: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};

pub fn serve(
    listener: TcpListener,
    runtime: Shared,
    tls: Arc<knobler_policy::pairing::TlsIdentity>,
) {
    loop {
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

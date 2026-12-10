//! TCP door from the guest network onto the loopback [`crate::egress::EgressProxy`].
//!
//! The proxy binds `127.0.0.1` only. A Lima (and Apple container) guest reaches the Mac at the VM
//! gateway, not at the host's loopback, so this door accepts that connection and copies bytes to the
//! proxy. The proxy still decides allow or deny.

use std::io;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct Door {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Door {
    /// Listen on every IPv4 interface, ephemeral port, and forward each connection to `upstream`.
    pub fn start(upstream: SocketAddr) -> io::Result<Door> {
        let listener = TcpListener::bind(("0.0.0.0", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((client, _)) => {
                        let up = upstream;
                        thread::spawn(move || {
                            if let Ok(server) =
                                TcpStream::connect_timeout(&up, Duration::from_secs(5))
                            {
                                let _ = splice(client, server);
                            }
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        Ok(Door {
            port,
            stop,
            handle: Some(handle),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn splice(mut client: TcpStream, mut server: TcpStream) -> io::Result<()> {
    client.set_nonblocking(false)?;
    server.set_nonblocking(false)?;
    let mut client_w = client.try_clone()?;
    let mut server_r = server.try_clone()?;
    let t = thread::spawn(move || {
        let _ = io::copy(&mut server_r, &mut client_w);
        let _ = client_w.shutdown(Shutdown::Write);
    });
    let _ = io::copy(&mut client, &mut server);
    let _ = server.shutdown(Shutdown::Write);
    let _ = t.join();
    Ok(())
}

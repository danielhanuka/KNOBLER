//! T36 remote-link spike. Measurements on one host; nothing leaves the machine.
//! Usage: t36-link-spike <ipv4 to bind: 127.0.0.1 or the Mac's LAN address>

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use boringtun::noise::{Tunn, TunnResult};
use boringtun::x25519::{PublicKey, StaticSecret};
use iroh::endpoint::{Connection, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey};
use iroh_relay::server::{self, Access, AccessControl, ClientRequest, Server};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

type R<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const ALPN: &[u8] = b"knobler/t36-spike";
const CONNECTS: usize = 30;
const ROUND_TRIPS: usize = 200;
const REQUEST: usize = 1024;
const REPLY: usize = 256;
const MARKER: &[u8] = b"KNOBLER-T36-PLAINTEXT-MARKER;";

fn stats(label: &str, mut samples: Vec<Duration>) {
    samples.sort();
    let ms = |i: usize| samples[i].as_secs_f64() * 1000.0;
    let n = samples.len();
    println!(
        "{label:<44} n={n:<4} min={:.3} median={:.3} p95={:.3} max={:.3} ms",
        ms(0),
        ms(n / 2),
        ms((n * 95).div_ceil(100) - 1),
        ms(n - 1)
    );
}

fn request() -> Vec<u8> {
    MARKER.iter().copied().cycle().take(REQUEST).collect()
}

#[derive(Clone, Copy)]
enum Link {
    Direct,
    Relay,
    Both,
}

async fn endpoint(ip: IpAddr, link: Link, relay: &RelayMap, key: SecretKey) -> R<Endpoint> {
    // `Minimal` sets only the crypto provider: no n0 relays, no n0 DNS discovery.
    let mut builder = Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec()]);
    builder = match link {
        Link::Direct => builder.relay_mode(RelayMode::Disabled),
        Link::Relay | Link::Both => builder.relay_mode(RelayMode::Custom(relay.clone())),
    };
    builder = match link {
        Link::Relay => builder.clear_ip_transports(),
        Link::Direct | Link::Both => builder.clear_ip_transports().bind_addr(SocketAddr::new(ip, 0))?,
    };
    Ok(builder.bind().await?)
}

/// The Mac side: accepts only the paired id, then answers every request.
fn serve(server: Endpoint, paired: EndpointId) {
    tokio::spawn(async move {
        while let Some(incoming) = server.accept().await {
            tokio::spawn(async move {
                let Ok(conn) = incoming.await else { return };
                if conn.remote_id() != paired {
                    conn.close(1u32.into(), b"unpaired");
                    return;
                }
                while let Ok((mut send, mut recv)) = conn.accept_bi().await {
                    if recv.read_to_end(REQUEST).await.is_err() {
                        break;
                    }
                    let _ = send.write_all(&[7u8; REPLY]).await;
                    let _ = send.finish();
                }
            });
        }
    });
}

async fn round_trip(conn: &Connection) -> R<()> {
    let (mut send, mut recv) = conn.open_bi().await?;
    send.write_all(&request()).await?;
    send.finish()?;
    let reply = recv.read_to_end(REPLY).await?;
    if reply.len() != REPLY {
        return Err("short reply".into());
    }
    Ok(())
}

fn path_kind(conn: &Connection) -> &'static str {
    match conn.paths().iter().find(|p| p.is_selected()) {
        Some(p) if p.is_relay() => "relay",
        Some(p) if p.is_ip() => "ip",
        _ => "none",
    }
}

#[derive(Debug)]
struct Allow(Vec<EndpointId>);

impl AccessControl for Allow {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        if self.0.contains(&request.endpoint_id()) {
            Access::Allow
        } else {
            Access::Deny { reason: Some("unpaired".into()) }
        }
    }
}

/// Plain-HTTP relay on `ip`, admitting only the listed ids.
async fn relay(ip: IpAddr, allowed: Vec<EndpointId>) -> R<Server> {
    let mut http = server::RelayConfig::new(SocketAddr::new(ip, 0));
    http.access = Arc::new(Allow(allowed));
    let mut config = server::ServerConfig::default();
    config.relay = Some(http);
    Ok(Server::spawn(config).await?)
}

/// TCP pass-through recording what the relay sends to its clients. WebSocket
/// frames in that direction are unmasked, so forwarded payloads appear verbatim.
async fn tap(ip: IpAddr, upstream: SocketAddr) -> R<(SocketAddr, Arc<Mutex<Vec<Vec<u8>>>>)> {
    let listener = TcpListener::bind(SocketAddr::new(ip, 0)).await?;
    let addr = listener.local_addr()?;
    let streams = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let seen = streams.clone();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(server) = TcpStream::connect(upstream).await else { continue };
            let index = {
                let mut all = seen.lock().unwrap();
                all.push(Vec::new());
                all.len() - 1
            };
            let (mut client_rx, mut client_tx) = client.into_split();
            let (mut server_rx, mut server_tx) = server.into_split();
            tokio::spawn(async move { tokio::io::copy(&mut client_rx, &mut server_tx).await });
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                while let Ok(n @ 1..) = server_rx.read(&mut buf).await {
                    seen.lock().unwrap()[index].extend_from_slice(&buf[..n]);
                    if client_tx.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    Ok((addr, streams))
}

fn relay_map(addr: SocketAddr) -> R<(RelayUrl, RelayMap)> {
    let url: RelayUrl = format!("http://{addr}").parse()?;
    // `None`: no QUIC address discovery against this plain-HTTP test relay.
    let map = RelayMap::from_iter([RelayConfig::new(url.clone(), None)]);
    Ok((url, map))
}

async fn iroh_run(ip: IpAddr, link: Link, name: &str) -> R<()> {
    let mac_key = SecretKey::generate();
    let phone_key = SecretKey::generate();
    let (mac_id, phone_id) = (mac_key.public(), phone_key.public());
    let relay_server = relay(ip, vec![mac_id, phone_id]).await?;
    let relay_addr = relay_server.http_addr().ok_or("no relay address")?;
    let (tap_addr, streams) = tap(ip, relay_addr).await?;
    let (url, map) = relay_map(tap_addr)?;

    let mac = endpoint(ip, link, &map, mac_key).await?;
    if !matches!(link, Link::Direct) {
        tokio::time::timeout(Duration::from_secs(15), mac.online()).await?;
    }
    let target = match link {
        Link::Direct => mac.addr(),
        Link::Relay | Link::Both => EndpointAddr::new(mac_id).with_relay_url(url),
    };
    serve(mac.clone(), phone_id);

    let (mut connects, mut upgrades, mut firsts) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..CONNECTS {
        let start = Instant::now();
        let phone = endpoint(ip, link, &map, phone_key.clone()).await?;
        let conn = phone.connect(target.clone(), ALPN).await?;
        connects.push(start.elapsed());
        round_trip(&conn).await?;
        firsts.push(start.elapsed());
        if matches!(link, Link::Both) {
            while path_kind(&conn) != "ip" {
                if start.elapsed() > Duration::from_secs(10) {
                    return Err("no direct path within 10 s".into());
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            upgrades.push(start.elapsed());
        }
        conn.close(0u32.into(), b"done");
        phone.close().await;
    }

    let phone = endpoint(ip, link, &map, phone_key.clone()).await?;
    let conn = phone.connect(target.clone(), ALPN).await?;
    round_trip(&conn).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut trips = Vec::new();
    for _ in 0..ROUND_TRIPS {
        let start = Instant::now();
        round_trip(&conn).await?;
        trips.push(start.elapsed());
    }
    println!("{name}: selected path = {}", path_kind(&conn));
    stats(&format!("{name}: cold bind+connect"), connects);
    stats(&format!("{name}: cold bind+connect+approval"), firsts);
    stats(&format!("{name}: warm approval round trip"), trips);
    if !upgrades.is_empty() {
        stats(&format!("{name}: until direct path selected"), upgrades);
    }

    // An unpaired key completes the iroh handshake; only the application check stops it.
    if matches!(link, Link::Direct) {
        let stranger = endpoint(ip, link, &map, SecretKey::generate()).await?;
        match stranger.connect(target.clone(), ALPN).await {
            Ok(conn) => {
                let outcome = round_trip(&conn).await;
                println!("{name}: unpaired key handshake=accepted request_served={}", outcome.is_ok());
            }
            Err(error) => println!("{name}: unpaired key handshake=refused ({error})"),
        }
        stranger.close().await;
    }

    if matches!(link, Link::Relay) {
        let all = streams.lock().unwrap().clone();
        let bytes: usize = all.iter().map(Vec::len).sum();
        let found = |needle: &[u8]| all.iter().any(|s| s.windows(needle.len()).any(|w| w == needle));
        println!(
            "{name}: relay->client bytes={bytes} control(sender public key visible)={} plaintext_marker_visible={}",
            found(phone_id.as_bytes()) || found(mac_id.as_bytes()),
            found(MARKER)
        );
        drop(all);
        let stranger = endpoint(ip, link, &map, SecretKey::generate()).await?;
        let online = tokio::time::timeout(Duration::from_secs(3), stranger.online()).await.is_ok();
        println!("{name}: unpaired key admitted by relay within 3 s={online}");
        stranger.close().await;
    }

    conn.close(0u32.into(), b"done");
    phone.close().await;
    mac.close().await;
    relay_server.shutdown().await?;
    Ok(())
}

/// Minimal IPv4 packet so boringtun hands it to the "tunnel" side.
fn ipv4(len: usize) -> Vec<u8> {
    let mut packet: Vec<u8> = MARKER.iter().copied().cycle().take(len + 20).collect();
    packet[..20].fill(0);
    packet[0] = 0x45;
    packet[2..4].copy_from_slice(&((len + 20) as u16).to_be_bytes());
    packet
}

async fn exchange(from: &mut Tunn, to: &mut Tunn, from_udp: &UdpSocket, to_udp: &UdpSocket, len: usize) -> R<()> {
    let (mut out, mut wire) = (vec![0u8; 65536], vec![0u8; 65536]);
    let TunnResult::WriteToNetwork(data) = from.encapsulate(&ipv4(len), &mut out) else {
        return Err("encapsulate failed".into());
    };
    if data.windows(MARKER.len()).any(|w| w == MARKER) {
        return Err("plaintext on the wire".into());
    }
    from_udp.send(data).await?;
    let n = to_udp.recv(&mut wire).await?;
    if !matches!(to.decapsulate(None, &wire[..n], &mut out), TunnResult::WriteToTunnelV4(..)) {
        return Err("decapsulate failed".into());
    }
    Ok(())
}

/// boringtun's Noise tunnel over UDP. No TUN device, TCP or TLS inside.
async fn wireguard_run(ip: IpAddr) -> R<()> {
    // Throwaway keys from the OS-seeded generator already in the build.
    let secret = || StaticSecret::from(SecretKey::generate().to_bytes());
    let (mac_secret, phone_secret) = (secret(), secret());
    let (mac_public, phone_public) = (PublicKey::from(&mac_secret), PublicKey::from(&phone_secret));
    let (mut handshakes, mut trips) = (Vec::new(), Vec::new());
    for i in 0..CONNECTS {
        let mac_udp = UdpSocket::bind(SocketAddr::new(ip, 0)).await?;
        let phone_udp = UdpSocket::bind(SocketAddr::new(ip, 0)).await?;
        phone_udp.connect(mac_udp.local_addr()?).await?;
        mac_udp.connect(phone_udp.local_addr()?).await?;
        let mut mac = Tunn::new(mac_secret.clone(), phone_public, None, None, 1, None);
        let mut phone = Tunn::new(phone_secret.clone(), mac_public, None, None, 2, None);
        let (mut out, mut wire) = (vec![0u8; 65536], vec![0u8; 65536]);

        let start = Instant::now();
        let TunnResult::WriteToNetwork(init) = phone.format_handshake_initiation(&mut out, false) else {
            return Err("no initiation".into());
        };
        phone_udp.send(init).await?;
        let n = mac_udp.recv(&mut wire).await?;
        let TunnResult::WriteToNetwork(response) = mac.decapsulate(None, &wire[..n], &mut out) else {
            return Err("no response".into());
        };
        mac_udp.send(response).await?;
        let n = phone_udp.recv(&mut wire).await?;
        let TunnResult::WriteToNetwork(keepalive) = phone.decapsulate(None, &wire[..n], &mut out) else {
            return Err("no keepalive".into());
        };
        phone_udp.send(keepalive).await?;
        let n = mac_udp.recv(&mut wire).await?;
        if !matches!(mac.decapsulate(None, &wire[..n], &mut out), TunnResult::Done) {
            return Err("handshake not confirmed".into());
        }
        handshakes.push(start.elapsed());

        let rounds = if i == 0 { ROUND_TRIPS } else { 0 };
        for _ in 0..rounds {
            let start = Instant::now();
            exchange(&mut phone, &mut mac, &phone_udp, &mac_udp, REQUEST).await?;
            exchange(&mut mac, &mut phone, &mac_udp, &phone_udp, REPLY).await?;
            trips.push(start.elapsed());
        }
    }
    stats("wireguard(boringtun): handshake", handshakes);
    stats("wireguard(boringtun): datagram round trip", trips);
    Ok(())
}

#[tokio::main]
async fn main() -> R<()> {
    let ip: IpAddr = std::env::args().nth(1).ok_or("usage: t36-link-spike <ip>")?.parse()?;
    println!(
        "bind={} connects={CONNECTS} round_trips={ROUND_TRIPS} request={REQUEST}B reply={REPLY}B profile={}",
        if ip.is_loopback() { "loopback" } else { "lan-interface" },
        if cfg!(debug_assertions) { "debug" } else { "release" }
    );
    iroh_run(ip, Link::Direct, "iroh-direct").await?;
    iroh_run(ip, Link::Relay, "iroh-relay-only").await?;
    iroh_run(ip, Link::Both, "iroh-relay-then-direct").await?;
    wireguard_run(ip).await?;
    Ok(())
}

use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use rcgen::{CertificateParams, DnType, IsCa, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, DistinguishedName, Error, ServerConfig,
    ServerConnection, SignatureScheme, StreamOwned,
};
use time::OffsetDateTime;
use zeroize::Zeroize;

use super::codec::{MAX_PAYLOAD, ct_eq};
use super::error::PairError;
use super::identity::DeviceKey;
use super::lan::is_approved_lan;
use super::p256;

const NOT_BEFORE: i64 = 1_704_067_200;

/// A device key the TLS verifier accepts. No certificate authority is consulted.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedPeer {
    pub public: [u8; 32],
    pub trust_expires_at: u64,
    pub off_lan: bool,
}

/// Self-signed TLS 1.3 identity derived from a device key.
pub struct TlsIdentity {
    cert: CertificateDer<'static>,
    pkcs8: Vec<u8>,
}

impl Drop for TlsIdentity {
    fn drop(&mut self) {
        self.pkcs8.zeroize();
    }
}

impl TlsIdentity {
    pub(crate) fn issue(
        device_id: &str,
        key: &DeviceKey,
        not_after: u64,
    ) -> Result<Self, PairError> {
        let not_after = i64::try_from(not_after).map_err(|_| PairError::Invalid)?;
        if not_after <= NOT_BEFORE {
            return Err(PairError::Invalid);
        }
        let pkcs8 = PrivatePkcs8KeyDer::from(key.pkcs8().to_vec());
        let key_pair = KeyPair::from_pkcs8_der_and_sign_algo(&pkcs8, &PKCS_ECDSA_P256_SHA256)
            .map_err(|_| PairError::Tls)?;
        if key_pair.public_key_raw().get(1..33) != Some(key.public().as_slice()) {
            return Err(PairError::Tls);
        }
        let name = format!("{device_id}.pairing.knobler.local");
        let mut params = CertificateParams::new(vec![name]).map_err(|_| PairError::Tls)?;
        params
            .distinguished_name
            .push(DnType::CommonName, device_id);
        params.is_ca = IsCa::NoCa;
        params.not_before =
            OffsetDateTime::from_unix_timestamp(NOT_BEFORE).map_err(|_| PairError::Tls)?;
        params.not_after =
            OffsetDateTime::from_unix_timestamp(not_after).map_err(|_| PairError::Tls)?;
        let cert = params.self_signed(&key_pair).map_err(|_| PairError::Tls)?;
        let der = cert.der().to_vec();
        let extracted = p256::certificate_public(&der).map_err(|_| PairError::Tls)?;
        if extracted != key.public() {
            return Err(PairError::Tls);
        }
        Ok(Self {
            cert: CertificateDer::from(der),
            pkcs8: key.pkcs8().to_vec(),
        })
    }

    fn private_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.pkcs8.clone()))
    }
}

pub struct LanConn {
    pub peer_addr: SocketAddr,
    pub peer_public: [u8; 32],
    io: Conn,
}

enum Conn {
    Server(StreamOwned<ServerConnection, TcpStream>),
    Client(StreamOwned<ClientConnection, TcpStream>),
}

impl LanConn {
    pub fn write_frame(&mut self, bytes: &[u8]) -> Result<(), PairError> {
        if bytes.len() > MAX_PAYLOAD + 256 {
            return Err(PairError::Invalid);
        }
        let len = u32::try_from(bytes.len()).map_err(|_| PairError::Invalid)?;
        self.write_all(&len.to_be_bytes())?;
        self.write_all(bytes)?;
        self.flush()
    }

    pub fn read_frame(&mut self) -> Result<Vec<u8>, PairError> {
        let mut len_buf = [0u8; 4];
        self.read_exact(&mut len_buf)?;
        let len = u32::from_be_bytes(len_buf) as usize;
        if len > MAX_PAYLOAD + 256 {
            return Err(PairError::Invalid);
        }
        let mut body = vec![0u8; len];
        self.read_exact(&mut body)?;
        Ok(body)
    }

    fn write_all(&mut self, bytes: &[u8]) -> Result<(), PairError> {
        match &mut self.io {
            Conn::Server(stream) => stream.write_all(bytes),
            Conn::Client(stream) => stream.write_all(bytes),
        }
        .map_err(|_| PairError::Tls)
    }

    fn flush(&mut self) -> Result<(), PairError> {
        match &mut self.io {
            Conn::Server(stream) => stream.flush(),
            Conn::Client(stream) => stream.flush(),
        }
        .map_err(|_| PairError::Tls)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), PairError> {
        match &mut self.io {
            Conn::Server(stream) => stream.read_exact(buf),
            Conn::Client(stream) => stream.read_exact(buf),
        }
        .map_err(|_| PairError::Tls)
    }
}

/// Bind a TLS listener on one approved LAN address. Unspecified and public addresses are refused.
pub fn bind_approved_lan(addr: SocketAddr) -> Result<TcpListener, PairError> {
    if !is_approved_lan(addr.ip()) {
        return Err(PairError::OffLanDenied);
    }
    let listener = TcpListener::bind(addr).map_err(|_| PairError::Tls)?;
    listener
        .set_nonblocking(false)
        .map_err(|_| PairError::Tls)?;
    Ok(listener)
}

pub fn accept_mutual(
    listener: &TcpListener,
    local: &TlsIdentity,
    peers: &[PinnedPeer],
) -> Result<LanConn, PairError> {
    let (tcp, peer_addr) = listener.accept().map_err(|_| PairError::Tls)?;
    tune(&tcp)?;
    let config = server_config(local, peers)?;
    let mut connection = ServerConnection::new(Arc::new(config)).map_err(|_| PairError::Tls)?;
    drive_handshake(&mut connection, &tcp)?;
    let peer_public = peer_key(connection.peer_certificates())?;
    admit(peer_addr.ip(), peer_public, peers)?;
    let mut io = StreamOwned::new(connection, tcp);
    // The client can finish its handshake before the server accepts the
    // client certificate. This exchange fails that side when the server rejects.
    exchange_ready(&mut io)?;
    Ok(LanConn {
        peer_addr,
        peer_public,
        io: Conn::Server(io),
    })
}

pub fn connect_mutual(
    addr: SocketAddr,
    local: &TlsIdentity,
    server: &PinnedPeer,
) -> Result<LanConn, PairError> {
    if !is_approved_lan(addr.ip()) && !server.off_lan {
        return Err(PairError::OffLanDenied);
    }
    let tcp = TcpStream::connect(addr).map_err(|_| PairError::Tls)?;
    tune(&tcp)?;
    let config = client_config(local, server)?;
    let name = server_name(addr)?;
    let mut connection =
        ClientConnection::new(Arc::new(config), name).map_err(|_| PairError::Tls)?;
    drive_handshake(&mut connection, &tcp)?;
    let peer_public = peer_key(connection.peer_certificates())?;
    if !ct_eq(&peer_public, &server.public) {
        return Err(PairError::BadSignature);
    }
    let mut io = StreamOwned::new(connection, tcp);
    exchange_ready(&mut io)?;
    Ok(LanConn {
        peer_addr: addr,
        peer_public,
        io: Conn::Client(io),
    })
}

/// Both sides write this marker, then read it. A revoked client certificate
/// makes the server drop the socket, so the client's read fails.
fn exchange_ready(stream: &mut (impl Read + Write)) -> Result<(), PairError> {
    const MARK: &[u8] = b"KOK1";
    stream.write_all(MARK).map_err(|_| PairError::Tls)?;
    stream.flush().map_err(|_| PairError::Tls)?;
    let mut got = [0u8; 4];
    stream.read_exact(&mut got).map_err(|_| PairError::Tls)?;
    if &got != MARK {
        return Err(PairError::Tls);
    }
    Ok(())
}

fn admit(ip: IpAddr, public: [u8; 32], peers: &[PinnedPeer]) -> Result<(), PairError> {
    let peer = peers
        .iter()
        .find(|peer| ct_eq(&peer.public, &public))
        .ok_or(PairError::BadSignature)?;
    if !is_approved_lan(ip) && !peer.off_lan {
        return Err(PairError::OffLanDenied);
    }
    Ok(())
}

fn tune(tcp: &TcpStream) -> Result<(), PairError> {
    tcp.set_nodelay(true).map_err(|_| PairError::Tls)?;
    let budget = Some(Duration::from_secs(5));
    tcp.set_read_timeout(budget).map_err(|_| PairError::Tls)?;
    tcp.set_write_timeout(budget).map_err(|_| PairError::Tls)?;
    Ok(())
}

fn peer_key(certs: Option<&[CertificateDer<'_>]>) -> Result<[u8; 32], PairError> {
    let cert = certs
        .and_then(|chain| chain.first())
        .ok_or(PairError::Tls)?;
    p256::certificate_public(cert.as_ref())
}

fn server_name(addr: SocketAddr) -> Result<ServerName<'static>, PairError> {
    let ip = match addr.ip() {
        IpAddr::V4(v4) => rustls::pki_types::IpAddr::V4(v4.into()),
        IpAddr::V6(v6) => rustls::pki_types::IpAddr::V6(v6.into()),
    };
    Ok(ServerName::IpAddress(ip))
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

fn server_config(local: &TlsIdentity, peers: &[PinnedPeer]) -> Result<ServerConfig, PairError> {
    let crypto = provider();
    let verifier = Arc::new(Pin {
        peers: peers.to_vec(),
        schemes: crypto.signature_verification_algorithms,
        hints: Vec::new(),
    });
    ServerConfig::builder_with_provider(crypto)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| PairError::Tls)?
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![local.cert.clone()], local.private_key())
        .map_err(|_| PairError::Tls)
}

fn client_config(local: &TlsIdentity, server: &PinnedPeer) -> Result<ClientConfig, PairError> {
    let crypto = provider();
    let verifier = Arc::new(Pin {
        peers: vec![server.clone()],
        schemes: crypto.signature_verification_algorithms,
        hints: Vec::new(),
    });
    ClientConfig::builder_with_provider(crypto)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| PairError::Tls)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(vec![local.cert.clone()], local.private_key())
        .map_err(|_| PairError::Tls)
}

fn drive_handshake(conn: &mut impl Drive, tcp: &TcpStream) -> Result<(), PairError> {
    let mut tcp = tcp.try_clone().map_err(|_| PairError::Tls)?;
    while conn.still_handshaking() {
        conn.drive_io(&mut tcp)
            .map_err(|error| p256::handshake_refusal(&error).unwrap_or(PairError::Tls))?;
    }
    Ok(())
}

/// Calls rustls through `Deref` to `ConnectionCommon`. Naming those methods here
/// would recurse: `ServerConnection` has no inherent `complete_io`.
trait Drive {
    fn still_handshaking(&self) -> bool;
    fn drive_io(&mut self, tcp: &mut TcpStream) -> Result<(), std::io::Error>;
}

impl Drive for ServerConnection {
    fn still_handshaking(&self) -> bool {
        std::ops::Deref::deref(self).is_handshaking()
    }

    fn drive_io(&mut self, tcp: &mut TcpStream) -> Result<(), std::io::Error> {
        std::ops::DerefMut::deref_mut(self)
            .complete_io(tcp)
            .map(|_| ())
    }
}

impl Drive for ClientConnection {
    fn still_handshaking(&self) -> bool {
        std::ops::Deref::deref(self).is_handshaking()
    }

    fn drive_io(&mut self, tcp: &mut TcpStream) -> Result<(), std::io::Error> {
        std::ops::DerefMut::deref_mut(self)
            .complete_io(tcp)
            .map(|_| ())
    }
}

#[derive(Debug)]
struct Pin {
    peers: Vec<PinnedPeer>,
    schemes: rustls::crypto::WebPkiSupportedAlgorithms,
    hints: Vec<DistinguishedName>,
}

impl Pin {
    fn key_ok(&self, cert: &CertificateDer<'_>, now: UnixTime) -> Result<(), Error> {
        let key = p256::certificate_public(cert.as_ref()).map_err(p256::refusal)?;
        let secs = now.as_secs();
        if self
            .peers
            .iter()
            .any(|peer| ct_eq(&peer.public, &key) && secs < peer.trust_expires_at)
        {
            Ok(())
        } else {
            Err(Error::General("device key is not pinned".into()))
        }
    }
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if !intermediates.is_empty() {
            return Err(Error::General("certificate authority rejected".into()));
        }
        self.key_ok(end_entity, now)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("tls 1.2 disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        p256::verify_handshake_signature(message, cert, dss, &self.schemes)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        p256::offered_schemes()
    }
}

impl ClientCertVerifier for Pin {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &self.hints
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        if !intermediates.is_empty() {
            return Err(Error::General("certificate authority rejected".into()));
        }
        self.key_ok(end_entity, now)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("tls 1.2 disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        p256::verify_handshake_signature(message, cert, dss, &self.schemes)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        p256::offered_schemes()
    }

    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }
}

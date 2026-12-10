use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rcgen::{CertificateParams, DnType, IsCa, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    DigitallySignedStruct, DistinguishedName, Error, ServerConfig, ServerConnection,
    SignatureScheme,
};
use time::OffsetDateTime;
use zeroize::Zeroize;

use crate::pairing::{DeviceKey, PairError, PinnedPeer, p256};

use super::e2e::{self, Frame};
use super::error::RemoteError;
use super::record::ct_eq;

const NOT_BEFORE: i64 = 1_704_067_200;

/// TLS 1.3 server pipe. Clients are the pairing `connect_mutual` stack.
pub struct TlsPipe {
    conn: ServerConnection,
    tcp: TcpStream,
}

impl Frame for TlsPipe {
    fn write_frame(&mut self, bytes: &[u8]) -> Result<(), RemoteError> {
        let mut stream = rustls::Stream::new(&mut self.conn, &mut self.tcp);
        e2e::write_framed(&mut stream, bytes)
    }

    fn read_frame(&mut self) -> Result<Vec<u8>, RemoteError> {
        let mut stream = rustls::Stream::new(&mut self.conn, &mut self.tcp);
        e2e::read_framed(&mut stream)
    }
}

pub fn server_config(
    relay_key: &DeviceKey,
    peers: Arc<Mutex<Vec<PinnedPeer>>>,
    not_after: u64,
) -> Result<(Arc<ServerConfig>, [u8; 32]), RemoteError> {
    let public = relay_key.public();
    let (cert, mut pkcs8) = issue("relay", relay_key, not_after)?;
    let crypto = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = Arc::new(Allow {
        peers,
        schemes: crypto.signature_verification_algorithms,
        hints: Vec::new(),
    });
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8.clone()));
    let config = ServerConfig::builder_with_provider(crypto)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|_| RemoteError::Rejected)?
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![cert], key)
        .map_err(|_| RemoteError::Rejected)?;
    pkcs8.zeroize();
    Ok((Arc::new(config), public))
}

pub fn handshake(
    mut tcp: TcpStream,
    config: Arc<ServerConfig>,
) -> Result<(TlsPipe, [u8; 32]), RemoteError> {
    // The listener is nonblocking so shutdown can poll it. The accepted socket
    // must block, or complete_io returns WouldBlock and the handshake fails.
    tcp.set_nonblocking(false)
        .map_err(|_| RemoteError::Rejected)?;
    tcp.set_nodelay(true).map_err(|_| RemoteError::Rejected)?;
    let budget = Some(Duration::from_secs(10));
    tcp.set_read_timeout(budget)
        .map_err(|_| RemoteError::Rejected)?;
    tcp.set_write_timeout(budget)
        .map_err(|_| RemoteError::Rejected)?;
    let mut conn = ServerConnection::new(config).map_err(|_| RemoteError::Rejected)?;
    drive(&mut conn, &tcp)?;
    let peer = peer_key(conn.peer_certificates())?;
    exchange_ready(&mut conn, &mut tcp)?;
    Ok((TlsPipe { conn, tcp }, peer))
}

fn exchange_ready(conn: &mut ServerConnection, tcp: &mut TcpStream) -> Result<(), RemoteError> {
    const MARK: &[u8] = b"KOK1";
    {
        let mut stream = rustls::Stream::new(conn, tcp);
        stream.write_all(MARK).map_err(|_| RemoteError::Rejected)?;
        stream.flush().map_err(|_| RemoteError::Rejected)?;
    }
    let mut got = [0u8; 4];
    {
        let mut stream = rustls::Stream::new(conn, tcp);
        stream
            .read_exact(&mut got)
            .map_err(|_| RemoteError::Rejected)?;
    }
    if got != MARK {
        return Err(RemoteError::Rejected);
    }
    Ok(())
}

fn drive(conn: &mut ServerConnection, tcp: &TcpStream) -> Result<(), RemoteError> {
    let mut tcp = tcp.try_clone().map_err(|_| RemoteError::Rejected)?;
    while std::ops::Deref::deref(conn).is_handshaking() {
        std::ops::DerefMut::deref_mut(conn)
            .complete_io(&mut tcp)
            .map(|_| ())
            .map_err(|error| {
                p256::handshake_refusal(&error).map_or(RemoteError::Rejected, RemoteError::Pair)
            })?;
    }
    Ok(())
}

fn issue(
    device_id: &str,
    key: &DeviceKey,
    not_after: u64,
) -> Result<(CertificateDer<'static>, Vec<u8>), RemoteError> {
    let not_after = i64::try_from(not_after).map_err(|_| RemoteError::Pair(PairError::Invalid))?;
    if not_after <= NOT_BEFORE {
        return Err(PairError::Invalid.into());
    }
    let pkcs8_bytes = key.pkcs8().to_vec();
    let pkcs8 = PrivatePkcs8KeyDer::from(pkcs8_bytes.clone());
    let key_pair = KeyPair::from_pkcs8_der_and_sign_algo(&pkcs8, &PKCS_ECDSA_P256_SHA256)
        .map_err(|_| RemoteError::Rejected)?;
    if key_pair.public_key_raw().get(1..33) != Some(key.public().as_slice()) {
        return Err(RemoteError::Rejected);
    }
    let name = format!("{device_id}.remote.knobler.local");
    let mut params = CertificateParams::new(vec![name]).map_err(|_| RemoteError::Rejected)?;
    params
        .distinguished_name
        .push(DnType::CommonName, device_id);
    params.is_ca = IsCa::NoCa;
    params.not_before =
        OffsetDateTime::from_unix_timestamp(NOT_BEFORE).map_err(|_| RemoteError::Rejected)?;
    params.not_after =
        OffsetDateTime::from_unix_timestamp(not_after).map_err(|_| RemoteError::Rejected)?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|_| RemoteError::Rejected)?;
    let der = cert.der().to_vec();
    let extracted = p256::certificate_public(&der).map_err(|_| RemoteError::Rejected)?;
    if extracted != key.public() {
        return Err(RemoteError::Rejected);
    }
    Ok((CertificateDer::from(der), pkcs8_bytes))
}

fn peer_key(certs: Option<&[CertificateDer<'_>]>) -> Result<[u8; 32], RemoteError> {
    let cert = certs
        .and_then(|chain| chain.first())
        .ok_or(RemoteError::Unauthenticated)?;
    p256::certificate_public(cert.as_ref()).map_err(|error| match error {
        PairError::UnsupportedKey => RemoteError::Pair(error),
        _ => RemoteError::Unauthenticated,
    })
}

#[derive(Debug)]
struct Allow {
    peers: Arc<Mutex<Vec<PinnedPeer>>>,
    schemes: rustls::crypto::WebPkiSupportedAlgorithms,
    hints: Vec<DistinguishedName>,
}

impl Allow {
    fn snapshot(&self) -> Vec<PinnedPeer> {
        self.peers
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

impl ClientCertVerifier for Allow {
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
        let key = p256::certificate_public(end_entity.as_ref()).map_err(p256::refusal)?;
        let secs = now.as_secs();
        let ok = self
            .snapshot()
            .iter()
            .any(|peer| ct_eq(&peer.public, &key) && secs < peer.trust_expires_at);
        if ok {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(Error::General("device key is not pinned".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
        Err(Error::General("tls 1.2 disabled".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, Error> {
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

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use rcgen::{CertificateParams, KeyPair, PKCS_ED25519};
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{
        CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime,
    };
    use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, Error, SignatureScheme};

    use crate::pairing::{DeviceKey, PairError};

    use super::{RemoteError, handshake, server_config};

    /// The relay refuses an Ed25519 client with the typed pairing error.
    #[test]
    fn relay_refuses_an_ed25519_client() {
        let relay = DeviceKey::generate().expect("key");
        let (config, _) =
            server_config(&relay, Arc::new(Mutex::new(Vec::new())), 4_000_000_000).expect("config");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let client = thread::spawn(move || {
            let key = KeyPair::generate_for(&PKCS_ED25519).expect("key");
            let cert = CertificateParams::new(vec!["old.knobler.local".to_owned()])
                .expect("params")
                .self_signed(&key)
                .expect("cert");
            let der: CertificateDer<'static> = cert.der().clone();
            let config = ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(OldClient))
            .with_client_auth_cert(
                vec![der],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .expect("client config");
            let mut tcp = TcpStream::connect(addr).expect("connect");
            let mut conn = ClientConnection::new(Arc::new(config), ServerName::from(addr.ip()))
                .expect("client");
            while conn.is_handshaking() && conn.complete_io(&mut tcp).is_ok() {}
        });
        let (tcp, _) = listener.accept().expect("accept");
        let refused = handshake(tcp, config).map(|(_, peer)| peer);
        assert_eq!(refused, Err(RemoteError::Pair(PairError::UnsupportedKey)));
        client.join().expect("client");
    }

    /// A client from before D-17: it offers Ed25519 only.
    #[derive(Debug)]
    struct OldClient;

    impl ServerCertVerifier for OldClient {
        fn verify_server_cert(
            &self,
            _end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _server_name: &ServerName<'_>,
            _ocsp_response: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, Error> {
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
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            Ok(HandshakeSignatureValid::assertion())
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            vec![SignatureScheme::ED25519]
        }
    }
}

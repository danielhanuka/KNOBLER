//! D-17: pairing keys are ECDSA P-256. The peers here are built directly on
//! rustls and rcgen, so they do not share the identity code under test.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use knobler_policy::pairing::{
    DaemonIdentity, PairError, PinnedPeer, accept_mutual, bind_approved_lan, connect_mutual,
};
use rcgen::{CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256, PKCS_ED25519, SignatureAlgorithm};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error, ServerConfig, ServerConnection,
    SignatureScheme, StreamOwned,
};

struct Cert {
    der: CertificateDer<'static>,
    key: KeyPair,
}

impl Cert {
    fn new(algorithm: &'static SignatureAlgorithm) -> Self {
        let key = KeyPair::generate_for(algorithm).expect("key");
        let params = CertificateParams::new(vec!["peer.knobler.local".to_owned()]).expect("params");
        let der = params.self_signed(&key).expect("cert").der().clone();
        Self { der, key }
    }

    fn private_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.serialize_der()))
    }

    /// The pin a daemon would hold: x of a P-256 point, or the Ed25519 key.
    fn pin(&self) -> PinnedPeer {
        let raw = self.key.public_key_raw();
        let at = usize::from(raw.len() == 65);
        let mut public = [0u8; 32];
        public.copy_from_slice(&raw[at..at + 32]);
        PinnedPeer {
            public,
            trust_expires_at: now() + 3_600,
            off_lan: false,
        }
    }
}

/// Accepts any server certificate: these tests are about what the listener does.
#[derive(Debug)]
struct AnyServer(Vec<SignatureScheme>);

impl ServerCertVerifier for AnyServer {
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
        Err(Error::General("tls 1.2".into()))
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
        self.0.clone()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

fn timeouts(tcp: &TcpStream) {
    tcp.set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    tcp.set_write_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
}

/// Handshake as a client and exchange the ready marker.
fn raw_client(addr: SocketAddr, cert: &Cert, schemes: Vec<SignatureScheme>) -> bool {
    let config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .expect("versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyServer(schemes)))
        .with_client_auth_cert(vec![cert.der.clone()], cert.private_key())
        .expect("client config");
    let tcp = TcpStream::connect(addr).expect("connect");
    timeouts(&tcp);
    let connection =
        ClientConnection::new(Arc::new(config), ServerName::from(addr.ip())).expect("client");
    let mut stream = StreamOwned::new(connection, tcp);
    let mut mark = [0u8; 4];
    stream.write_all(b"KOK1").is_ok()
        && stream.flush().is_ok()
        && stream.read_exact(&mut mark).is_ok()
        && &mark == b"KOK1"
}

fn listen(
    mac: &DaemonIdentity,
    peers: Vec<PinnedPeer>,
) -> (SocketAddr, JoinHandle<Result<[u8; 32], PairError>>) {
    let listener = bind_approved_lan("127.0.0.1:0".parse().expect("addr")).expect("bind");
    let addr = listener.local_addr().expect("addr");
    let tls = mac.tls(now() + 3_600).expect("mac cert");
    let server =
        thread::spawn(move || accept_mutual(&listener, &tls, &peers).map(|conn| conn.peer_public));
    (addr, server)
}

const BOTH: [SignatureScheme; 2] = [
    SignatureScheme::ECDSA_NISTP256_SHA256,
    SignatureScheme::ED25519,
];

#[test]
fn p256_client_certificate_completes_mutual_tls() {
    let mac = DaemonIdentity::generate("mac").expect("mac");
    // Several keys, so both parities of the y-coordinate are very likely seen.
    for _ in 0..8 {
        let phone = Cert::new(&PKCS_ECDSA_P256_SHA256);
        let (addr, server) = listen(&mac, vec![phone.pin()]);
        assert!(raw_client(addr, &phone, BOTH.to_vec()));
        assert_eq!(server.join().expect("server"), Ok(phone.pin().public));
    }
}

#[test]
fn unpinned_p256_client_is_still_refused() {
    let mac = DaemonIdentity::generate("mac").expect("mac");
    let paired = Cert::new(&PKCS_ECDSA_P256_SHA256);
    let thief = Cert::new(&PKCS_ECDSA_P256_SHA256);
    let (addr, server) = listen(&mac, vec![paired.pin()]);
    assert!(!raw_client(addr, &thief, BOTH.to_vec()));
    assert_eq!(server.join().expect("server"), Err(PairError::Tls));
}

#[test]
fn ed25519_client_is_refused_with_a_typed_error() {
    let mac = DaemonIdentity::generate("mac").expect("mac");
    let phone = Cert::new(&PKCS_ED25519);
    // A client from before D-17 offers only Ed25519; a newer one also P-256.
    for schemes in [vec![SignatureScheme::ED25519], BOTH.to_vec()] {
        // Even with its 32 key bytes on the pin list it is not admitted.
        let (addr, server) = listen(&mac, vec![phone.pin()]);
        assert!(!raw_client(addr, &phone, schemes));
        assert_eq!(
            server.join().expect("server"),
            Err(PairError::UnsupportedKey)
        );
    }
}

#[test]
fn ed25519_server_is_refused_with_a_typed_error() {
    let server_cert = Cert::new(&PKCS_ED25519);
    let pin = server_cert.pin();
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = thread::spawn(move || {
        let config = ServerConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(vec![server_cert.der.clone()], server_cert.private_key())
            .expect("server config");
        let (tcp, _) = listener.accept().expect("accept");
        timeouts(&tcp);
        let connection = ServerConnection::new(Arc::new(config)).expect("server");
        let mut stream = StreamOwned::new(connection, tcp);
        let mut mark = [0u8; 4];
        let _ = stream.read_exact(&mut mark);
    });
    let phone = DaemonIdentity::generate("iphone").expect("phone");
    let tls = phone.tls(now() + 3_600).expect("cert");
    let refused = connect_mutual(addr, &tls, &pin).map(|conn| conn.peer_public);
    assert_eq!(refused, Err(PairError::UnsupportedKey));
    server.join().expect("server");
}

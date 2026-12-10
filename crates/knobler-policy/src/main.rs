//! Two local processes stand in for the Mac and the phone until T03.
//!
//! Private keys stay in each process. The directory argument receives only
//! public pairing messages, the owner relay address, and the result lines.

use std::fs::{self, File};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use knobler_policy::pairing::{DaemonIdentity, PairingRegistry, PhoneIdentity, PinnedPeer};
use knobler_policy::remote::RemoteError;
use knobler_policy::remote::{
    DaemonClock, LinkEvent, MacServe, PLAINTEXT_MARKER, PhoneSession, PlanBinding, RelayService,
    RunGate, serve_relay, unix_now,
};
use knobler_store::Store;

const PLAN: [u8; 32] = [9u8; 32];
const REVISION: u64 = 1;
const PROJECT: &str = "remote-link";

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        usage();
        std::process::exit(2);
    };
    let Some(dir) = args.next() else {
        usage();
        std::process::exit(2);
    };
    if args.next().is_some() {
        usage();
        std::process::exit(2);
    }
    let code = match cmd.as_str() {
        "link-mac" => link_mac(Path::new(&dir)),
        "link-phone" => link_phone(Path::new(&dir)),
        _ => {
            usage();
            2
        }
    };
    std::process::exit(code);
}

fn usage() {
    eprintln!("usage: knobler-policy link-mac DIR | link-phone DIR");
}

fn link_mac(dir: &Path) -> i32 {
    match run_mac(dir) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("{err}");
            1
        }
    }
}

fn link_phone(dir: &Path) -> i32 {
    match run_phone(dir) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("{err}");
            1
        }
    }
}

fn run_mac(dir: &Path) -> Result<(), CliError> {
    if !dir.is_dir() {
        return Err(CliError::Step("directory"));
    }
    let mac = DaemonIdentity::generate("mac")?;
    publish(dir, "mac.pub", &format!("mac\n{}\n", hex(&mac.public())))?;
    let mut registry = PairingRegistry::open(PROJECT)?;
    let mut store = Store::open(&dir.join("journal")).map_err(|_| CliError::Step("journal"))?;
    let issued = unix_now();
    let offer = registry.issue_code(&mac, issued, issued + 60)?;
    publish(
        dir,
        "offer",
        &format!(
            "{}\n{}\n{}\n{}\n",
            offer.code,
            offer.code_expires_at,
            offer.mac_id,
            hex(&offer.mac_public)
        ),
    )?;
    let request = wait_text(&dir.join("request"))?;
    let request = parse_request(&request)?;
    let now = unix_now();
    let trust = now + 3_600;
    let confirm = registry.complete(
        &mut store,
        &mac,
        &request,
        now,
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        trust,
        "pair-link",
    )?;
    registry.allow_off_lan(&mut store, &request.device_id, now, "offlan-link")?;
    publish(
        dir,
        "confirm",
        &format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            confirm.mac_id,
            hex(&confirm.mac_public),
            confirm.device_id,
            hex(&confirm.device_public),
            hex(&confirm.se_public),
            confirm.trust_expires_at,
            hex(&confirm.signature)
        ),
    )?;
    let relay = parse_relay(&wait_text(&dir.join("relay.info"))?)?;
    let (_tx, rx) = std::sync::mpsc::channel();
    let gate = RunGate::new();
    let phone_id = request.device_id;
    publish(dir, "serving", "1\n")?;
    let mut duty = MacServe {
        mac: &mac,
        phone_id: &phone_id,
        registry: &mut registry,
        store: &mut store,
        clock: DaemonClock::System,
        plan: PlanBinding {
            digest: PLAN,
            revision: REVISION,
        },
        gate: &gate,
        commands: &rx,
        max_messages: 4,
        not_after: trust,
    };
    let events = serve_relay(&relay, &mut duty)?;
    let mut body = String::new();
    for event in &events {
        body.push_str(event_line(event));
        body.push('\n');
    }
    publish(dir, "result", &body)?;
    Ok(())
}

fn run_phone(dir: &Path) -> Result<(), CliError> {
    if !dir.is_dir() {
        return Err(CliError::Step("directory"));
    }
    let phone = PhoneIdentity::generate("iphone")?;
    publish(
        dir,
        "phone.pub",
        &format!("iphone\n{}\n", hex(&phone.device_public())),
    )?;
    let offer_text = wait_text(&dir.join("offer"))?;
    let offer = parse_offer(&offer_text)?;
    let request = phone.pairing_request(&offer)?;
    publish(
        dir,
        "request",
        &format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            request.device_id,
            hex(&request.device_public),
            hex(&request.se_public),
            request.code,
            request.code_expires_at,
            request.mac_id,
            hex(&request.mac_public),
            hex(&request.signature)
        ),
    )?;
    let confirm = parse_confirm(&wait_text(&dir.join("confirm"))?)?;
    phone.verify_confirm(&offer, &confirm)?;
    let relay = parse_relay(&wait_text(&dir.join("relay.info"))?)?;
    wait_text(&dir.join("serving"))?;
    let mac_pin = PinnedPeer {
        public: confirm.mac_public,
        trust_expires_at: confirm.trust_expires_at,
        off_lan: true,
    };
    let mut session = PhoneSession::open_relay(
        &phone,
        &confirm.mac_id,
        &mac_pin,
        &relay,
        confirm.trust_expires_at,
    )?;
    let mut marker = PLAINTEXT_MARKER.to_vec();
    marker.extend_from_slice(PLAINTEXT_MARKER);
    session.send_payload(&marker, unix_now())?;
    let sent = unix_now();
    let proof = phone.sign_approval(PLAN, REVISION, sent + 60, true)?;
    session.approve(&proof, sent)?;
    session.stop(unix_now())?;
    Ok(())
}

fn event_line(event: &LinkEvent) -> &'static str {
    match event {
        LinkEvent::Marker => "marker",
        LinkEvent::Approved { .. } => "approved",
        LinkEvent::Stopped => "stopped",
    }
}

fn publish(dir: &Path, name: &'static str, body: &str) -> Result<(), CliError> {
    let tmp = dir.join(format!(".{name}.tmp"));
    let dest = dir.join(name);
    {
        let mut file = File::create(&tmp).map_err(|_| CliError::Step(name))?;
        file.write_all(body.as_bytes())
            .map_err(|_| CliError::Step(name))?;
        file.sync_all().map_err(|_| CliError::Step(name))?;
    }
    fs::rename(&tmp, &dest).map_err(|_| CliError::Step(name))?;
    Ok(())
}

fn wait_text(path: &Path) -> Result<String, CliError> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Ok(text) = fs::read_to_string(path) {
            if !text.is_empty() {
                return Ok(text);
            }
        }
        if Instant::now() >= deadline {
            return Err(CliError::Step("wait"));
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn parse_offer(text: &str) -> Result<knobler_policy::pairing::IssuedOffer, CliError> {
    let lines = lines_of(text, 4, "offer")?;
    Ok(knobler_policy::pairing::IssuedOffer {
        code: lines[0].to_owned(),
        code_expires_at: parse_u64(lines[1])?,
        mac_id: lines[2].to_owned(),
        mac_public: unhex(lines[3])?,
    })
}

fn parse_request(text: &str) -> Result<knobler_policy::pairing::PairRequest, CliError> {
    let lines = lines_of(text, 8, "request")?;
    Ok(knobler_policy::pairing::PairRequest {
        device_id: lines[0].to_owned(),
        device_public: unhex(lines[1])?,
        se_public: unhex(lines[2])?,
        code: lines[3].to_owned(),
        code_expires_at: parse_u64(lines[4])?,
        mac_id: lines[5].to_owned(),
        mac_public: unhex(lines[6])?,
        signature: unhex(lines[7])?,
    })
}

fn parse_confirm(text: &str) -> Result<knobler_policy::pairing::PairConfirm, CliError> {
    let lines = lines_of(text, 7, "confirm")?;
    Ok(knobler_policy::pairing::PairConfirm {
        mac_id: lines[0].to_owned(),
        mac_public: unhex(lines[1])?,
        device_id: lines[2].to_owned(),
        device_public: unhex(lines[3])?,
        se_public: unhex(lines[4])?,
        trust_expires_at: parse_u64(lines[5])?,
        signature: unhex(lines[6])?,
    })
}

fn parse_relay(text: &str) -> Result<RelayService, CliError> {
    let lines = lines_of(text, 3, "relay")?;
    let addr: SocketAddr = lines[0].parse().map_err(|_| CliError::Step("relay"))?;
    Ok(RelayService {
        addr,
        pin: PinnedPeer {
            public: unhex(lines[1])?,
            trust_expires_at: parse_u64(lines[2])?,
            off_lan: true,
        },
    })
}

fn lines_of<'a>(text: &'a str, count: usize, step: &'static str) -> Result<Vec<&'a str>, CliError> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != count {
        return Err(CliError::Step(step));
    }
    Ok(lines)
}

fn parse_u64(text: &str) -> Result<u64, CliError> {
    text.parse().map_err(|_| CliError::Step("number"))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn unhex<const N: usize>(text: &str) -> Result<[u8; N], CliError> {
    if text.len() != N * 2 {
        return Err(CliError::Step("hex"));
    }
    let bytes = text.as_bytes();
    let mut out = [0u8; N];
    for i in 0..N {
        let hi = hex_val(bytes[i * 2])?;
        let lo = hex_val(bytes[i * 2 + 1])?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

fn hex_val(byte: u8) -> Result<u8, CliError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(CliError::Step("hex")),
    }
}

enum CliError {
    Remote(RemoteError),
    Step(&'static str),
}

impl From<RemoteError> for CliError {
    fn from(err: RemoteError) -> Self {
        Self::Remote(err)
    }
}

impl From<knobler_policy::pairing::PairError> for CliError {
    fn from(err: knobler_policy::pairing::PairError) -> Self {
        Self::Remote(err.into())
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Remote(err) => write!(f, "{err}"),
            Self::Step(step) => write!(f, "remote link unreachable ({step})"),
        }
    }
}

//! Line protocol (one command per line, one reply per line):
//!   offer <now>                                  -> OFFER <code> <code_expires> <mac_id> <mac_public_hex>
//!   pair <now> <trust_expires> <device_id> <device_pub> <se_pub> <code> <code_exp> <sig_hex>  -> CONFIRM <sig_hex> | ERR <e>
//!   verify <now> <device_id> <digest> <rev> <expires> <bio 0|1> <sig_hex|none> <expected_digest> <expected_rev> -> OK | ERR <e>
//!   revoke <now> <device_id>                     -> OK | ERR <e>
use std::io::{BufRead, Write};
use std::net::{IpAddr, Ipv4Addr};

use knobler_policy::pairing::{ApprovalProof, DaemonIdentity, PairRequest, PairingRegistry};
use knobler_store::Store;

fn unhex<const N: usize>(s: &str) -> [u8; N] {
    let mut out = [0u8; N];
    for (i, c) in s.as_bytes().chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap();
    }
    out
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn main() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let mac = DaemonIdentity::generate("t78-mac").unwrap();
    let mut registry = PairingRegistry::open("proj-t78").unwrap();
    let mut n = 0u64;
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let f: Vec<&str> = line.split(' ').collect();
        n += 1;
        let op = format!("t78-op-{n}");
        let reply = match f[0] {
            "offer" => {
                let now: u64 = f[1].parse().unwrap();
                let o = registry.issue_code(&mac, now, now + 120).unwrap();
                format!("OFFER {} {} {} {}", o.code, o.code_expires_at, o.mac_id, hex(&o.mac_public))
            }
            "pair" => {
                let now: u64 = f[1].parse().unwrap();
                let request = PairRequest {
                    device_id: f[3].into(),
                    device_public: unhex(f[4]),
                    se_public: unhex(f[5]),
                    code: f[6].into(),
                    code_expires_at: f[7].parse().unwrap(),
                    mac_id: mac.id().into(),
                    mac_public: mac.public(),
                    signature: unhex(f[8]),
                };
                match registry.complete(&mut store, &mac, &request, now, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 9)), f[2].parse().unwrap(), &op) {
                    Ok(c) => format!("CONFIRM {}", hex(&c.signature)),
                    Err(e) => format!("ERR {e:?}"),
                }
            }
            "verify" => {
                let proof = ApprovalProof {
                    plan_digest: unhex(f[3]),
                    revision: f[4].parse().unwrap(),
                    expires_at: f[5].parse().unwrap(),
                    device_id: f[2].into(),
                    biometric: f[6] == "1",
                    signature: (f[7] != "none").then(|| unhex(f[7])),
                };
                match registry.verify_approval(&mut store, &proof, unhex(f[8]), f[9].parse().unwrap(), f[1].parse().unwrap(), &op) {
                    Ok(()) => "OK".into(),
                    Err(e) => format!("ERR {e:?}"),
                }
            }
            "revoke" => match registry.revoke(&mut store, f[2], f[1].parse().unwrap(), &op) {
                Ok(()) => "OK".into(),
                Err(e) => format!("ERR {e:?}"),
            },
            _ => "ERR unknown".into(),
        };
        writeln!(out, "{reply}").unwrap();
        out.flush().unwrap();
    }
}

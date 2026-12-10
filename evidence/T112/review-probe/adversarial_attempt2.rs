use knobler_policy::pairing::{DaemonIdentity, PairError, PairingRegistry, PhoneIdentity};
use knobler_store::Store;
use std::net::{IpAddr, Ipv4Addr};
const NOW: u64 = 1_700_000_000;
#[test]
fn resigned_and_tampered_approvals() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let mut reg = PairingRegistry::open("proj-a").unwrap();
    let mac = DaemonIdentity::generate("mac").unwrap();
    let phone = PhoneIdentity::generate("iphone").unwrap();
    let offer = reg.issue_code(&mac, NOW, NOW + 60).unwrap();
    let req = phone.pairing_request(&offer).unwrap();
    reg.complete(&mut store, &mac, &req, NOW, IpAddr::V4(Ipv4Addr::new(192,168,1,20)), NOW+3600, "pair").unwrap();
    let d = [7u8; 32];
    let p1 = phone.sign_approval(d, 5, NOW + 20, true).unwrap();
    let p2 = phone.sign_approval(d, 5, NOW + 20, true).unwrap();
    println!("fresh-nonce signatures differ: {}", p1.signature != p2.signature);
    println!("first: {:?}", reg.verify_approval(&mut store, &p1, d, 5, NOW, "a1"));
    println!("re-signed same approval: {:?}", reg.verify_approval(&mut store, &p2, d, 5, NOW, "a2"));
    // tampered signature (flip one bit of r)
    let mut t = phone.sign_approval(d, 6, NOW + 20, true).unwrap();
    let mut s = t.signature.unwrap(); s[0] ^= 1; t.signature = Some(s);
    println!("bit-flipped sig: {:?}", reg.verify_approval(&mut store, &t, d, 6, NOW, "a3"));
    // all-zero signature (r=0,s=0)
    let mut z = phone.sign_approval(d, 6, NOW + 20, true).unwrap(); z.signature = Some([0u8;64]);
    println!("zero sig: {:?}", reg.verify_approval(&mut store, &z, d, 6, NOW, "a4"));
    // a new revision still accepted once
    let p3 = phone.sign_approval(d, 6, NOW + 20, true).unwrap();
    println!("new revision: {:?}", reg.verify_approval(&mut store, &p3, d, 6, NOW, "a5"));
    // a different device's key cannot sign for this device
    let other = PhoneIdentity::generate("iphone").unwrap();
    let f = other.sign_approval(d, 7, NOW + 20, true).unwrap();
    println!("foreign key same device id: {:?}", reg.verify_approval(&mut store, &f, d, 7, NOW, "a6"));
}

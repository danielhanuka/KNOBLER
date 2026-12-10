use knobler_policy::pairing::{DaemonIdentity, PairError, PairingRegistry, PhoneIdentity};
use knobler_store::Store;
use std::net::{IpAddr, Ipv4Addr};
const NOW: u64 = 1_700_000_000;
// P-256 group order n, big-endian.
const N: [u8; 32] = [0xff,0xff,0xff,0xff,0x00,0x00,0x00,0x00,0xff,0xff,0xff,0xff,0xff,0xff,0xff,0xff,
 0xbc,0xe6,0xfa,0xad,0xa7,0x17,0x9e,0x84,0xf3,0xb9,0xca,0xc2,0xfc,0x63,0x25,0x51];
fn neg(s: &[u8]) -> [u8; 32] { let mut out=[0u8;32]; let mut borrow=0i32;
  for i in (0..32).rev(){ let v=N[i] as i32 - s[i] as i32 - borrow; if v<0 {out[i]=(v+256) as u8; borrow=1} else {out[i]=v as u8; borrow=0} } out }
#[test]
fn malleated_approval_signature_is_a_replay() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path()).unwrap();
    let mut reg = PairingRegistry::open("proj-a").unwrap();
    let mac = DaemonIdentity::generate("mac").unwrap();
    let phone = PhoneIdentity::generate("iphone").unwrap();
    let offer = reg.issue_code(&mac, NOW, NOW + 60).unwrap();
    let req = phone.pairing_request(&offer).unwrap();
    reg.complete(&mut store, &mac, &req, NOW, IpAddr::V4(Ipv4Addr::new(192,168,1,20)), NOW+3600, "pair").unwrap();
    let digest = [2u8; 32];
    let proof = phone.sign_approval(digest, 3, NOW + 20, true).unwrap();
    reg.verify_approval(&mut store, &proof, digest, 3, NOW, "ap-ok").unwrap();
    assert_eq!(reg.verify_approval(&mut store, &proof, digest, 3, NOW, "ap-replay"), Err(PairError::Replayed));
    let mut twin = proof.clone();
    let sig = proof.signature.unwrap();
    let mut s2 = sig; s2[32..].copy_from_slice(&neg(&sig[32..]));
    twin.signature = Some(s2);
    let r = reg.verify_approval(&mut store, &twin, digest, 3, NOW, "ap-twin");
    println!("malleated replay result: {:?}", r);
    assert_eq!(r, Err(PairError::Replayed));
}

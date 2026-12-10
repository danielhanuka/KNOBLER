//! SHA-256 helpers and the canonical, length-prefixed encoding digests cover.

use sha2::{Digest, Sha256};

/// Lowercase hex SHA-256 of `bytes` (64 characters, no prefix).
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[usize::from(b >> 4)] as char);
        out.push(DIGITS[usize::from(b & 15)] as char);
    }
    out
}

/// True when `value` is exactly 64 lowercase hex characters.
pub fn is_hex64(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Streaming hasher over unambiguous fields: every field is written as
/// `tag`, its byte length and its bytes, so no two field sequences collide.
pub struct FieldHasher(Sha256);

impl FieldHasher {
    pub fn new(domain: &str) -> Self {
        let mut hasher = Self(Sha256::new());
        hasher.field("domain", domain.as_bytes());
        hasher
    }

    pub fn field(&mut self, tag: &str, bytes: &[u8]) {
        self.0.update((tag.len() as u64).to_be_bytes());
        self.0.update(tag.as_bytes());
        self.0.update((bytes.len() as u64).to_be_bytes());
        self.0.update(bytes);
    }

    pub fn finish(self) -> String {
        hex(&self.0.finalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(is_hex64(&sha256_hex(b"")));
        assert!(!is_hex64("ABC"));
    }

    #[test]
    fn fields_are_unambiguous() {
        let mut a = FieldHasher::new("t");
        a.field("x", b"ab");
        a.field("x", b"c");
        let mut b = FieldHasher::new("t");
        b.field("x", b"a");
        b.field("x", b"bc");
        assert_ne!(a.finish(), b.finish());
    }
}

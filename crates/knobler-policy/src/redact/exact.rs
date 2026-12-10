//! Fast multi-pattern exact literal matcher for `.env` and Keychain values.
//!
//! Uses an 8 KB 2-byte prefix bitset (resident in L1 cache) to skip >99.9% of
//! input bytes in a single branch before checking candidate secret slices.

use std::collections::HashMap;

use super::{FindingKind, RawHit};

#[derive(Clone)]
struct SecretEntry {
    bytes: Vec<u8>,
    kind: FindingKind,
    rule_id: &'static str,
    consume_base64_padding: bool,
}

#[derive(Clone)]
pub(crate) struct ExactMatcher {
    entries: Vec<SecretEntry>,
    first_pair_bits: Box<[u64; 1024]>,
    buckets: HashMap<u16, Vec<usize>>,
}

impl Default for ExactMatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl ExactMatcher {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            first_pair_bits: Box::new([0u64; 1024]),
            buckets: HashMap::new(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn insert(
        &mut self,
        bytes: Vec<u8>,
        kind: FindingKind,
        rule_id: &'static str,
        consume_base64_padding: bool,
    ) -> bool {
        if bytes.len() < 4 {
            return false;
        }
        let pair = ((bytes[0] as u16) << 8) | (bytes[1] as u16);
        if let Some(indices) = self.buckets.get(&pair) {
            for &idx in indices {
                if self.entries[idx].bytes == bytes {
                    // Upgrade priority if Keychain registers a value previously loaded from .env.
                    if kind.priority() < self.entries[idx].kind.priority() {
                        self.entries[idx].kind = kind;
                        self.entries[idx].rule_id = rule_id;
                    }
                    return false;
                }
            }
        }
        let idx = self.entries.len();
        self.entries.push(SecretEntry {
            bytes,
            kind,
            rule_id,
            consume_base64_padding,
        });
        let p = pair as usize;
        self.first_pair_bits[p >> 6] |= 1u64 << (p & 63);
        self.buckets.entry(pair).or_default().push(idx);
        true
    }

    /// Test whether `(b0, b1)` is a registered 2-byte prefix.
    #[inline(always)]
    pub(crate) fn has_pair(&self, pair: usize) -> bool {
        (self.first_pair_bits[pair >> 6] & (1u64 << (pair & 63))) != 0
    }

    /// Check all candidate secrets starting with `pair` at offset `i` in `input`.
    pub(crate) fn match_at(&self, input: &[u8], i: usize, pair: u16, hits: &mut Vec<RawHit>) {
        let Some(indices) = self.buckets.get(&pair) else {
            return;
        };
        let tail = &input[i..];
        for &idx in indices {
            let entry = &self.entries[idx];
            if tail.starts_with(&entry.bytes) {
                let mut end = i + entry.bytes.len();
                if entry.consume_base64_padding {
                    let mut pad = 0;
                    while pad < 2 && end < input.len() && input[end] == b'=' {
                        end += 1;
                        pad += 1;
                    }
                }
                hits.push(RawHit {
                    start: i,
                    end,
                    kind: entry.kind,
                    rule_id: entry.rule_id,
                });
            }
        }
    }
}

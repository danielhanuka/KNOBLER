//! Data channel for child agents. Instructions and tainted values stay apart.

use knobler_store::Store;

use super::tag::TaggedValue;
use super::{Error, hex_bytes, journal};

/// Orders for a child agent, and the tagged values those orders may refer to.
///
/// `instructions` is the only text the child may treat as orders. `data` keeps
/// the tags it arrived with. This type has no method that concatenates the two.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChildHandoff {
    instructions: String,
    data: Vec<TaggedValue>,
}

impl ChildHandoff {
    pub fn instructions(&self) -> &str {
        &self.instructions
    }

    pub fn data_channel(&self) -> &[TaggedValue] {
        &self.data
    }
}

/// Send `instructions` to a child and `data` on the side channel.
///
/// Refuses when the instruction value is tainted, and when a tainted data value
/// appears in full inside the instruction bytes (a copy that dropped its tag).
/// The refusal is journaled. On success the instruction string is the original
/// untainted text, unchanged.
pub fn open_child(
    store: &mut Store,
    project: &str,
    check_id: &str,
    now: u64,
    instructions: &TaggedValue,
    data: &[TaggedValue],
) -> Result<ChildHandoff, Error> {
    let fault = instruction_fault(instructions, data);
    let digest = hex_bytes(&instructions.content_digest());
    if let Some(reason) = fault {
        let payload = format!("v1 taint deny.tainted_instruction {digest} {reason}");
        journal(
            store,
            project,
            check_id,
            now,
            "policy.deny.tainted_instruction",
            &payload,
        )?;
        return Err(Error::TaintedInstruction);
    }
    let Some(text) = instructions.as_str() else {
        let payload = format!("v1 taint deny.tainted_instruction {digest} not_utf8");
        journal(
            store,
            project,
            check_id,
            now,
            "policy.deny.tainted_instruction",
            &payload,
        )?;
        return Err(Error::TaintedInstruction);
    };
    let mut payload = format!("v1 taint allow.child_channel {digest} {}", data.len());
    for item in data {
        let bit = if item.is_tainted() { '1' } else { '0' };
        payload.push(' ');
        payload.push(bit);
        payload.push(' ');
        payload.push_str(&hex_bytes(&item.content_digest()));
        payload.push(' ');
        payload.push_str(&item.provenance_token());
    }
    journal(
        store,
        project,
        check_id,
        now,
        "policy.allow.child_channel",
        &payload,
    )?;
    Ok(ChildHandoff {
        instructions: text.to_string(),
        data: data.to_vec(),
    })
}

fn instruction_fault(instructions: &TaggedValue, data: &[TaggedValue]) -> Option<&'static str> {
    if instructions.is_tainted() {
        return Some("tainted_provenance");
    }
    let orders = instructions.as_bytes();
    let quotes = data
        .iter()
        .any(|item| item.is_tainted() && embeds(orders, item.as_bytes()));
    if quotes {
        Some("quotes_tainted_data")
    } else {
        None
    }
}

/// Shorter values (a filename, a word) occur in honest orders by chance and
/// cannot carry an injection, so only copies of at least this many bytes count.
const MIN_QUOTE_BYTES: usize = 16;

fn embeds(haystack: &[u8], needle: &[u8]) -> bool {
    needle.len() >= MIN_QUOTE_BYTES
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

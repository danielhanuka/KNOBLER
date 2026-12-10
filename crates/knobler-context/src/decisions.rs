//! Prior decisions for a step, read from KNOBLER memory.

use knobler_memory::{Kind, MemoryStore, Reader, Trust};

/// One prior decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub id: String,
    pub text: String,
    /// False for memories written from files, the web or imports: such text
    /// stays on the data channel.
    pub trusted: bool,
}

/// Where decisions come from.
pub trait DecisionSource {
    /// At most `limit` decisions relevant to `query`, in a stable order.
    fn decisions(&self, query: &str, limit: usize) -> Vec<Decision>;
}

/// Decisions from the memory store, read as an agent of one project (agents
/// never see owner-only, quarantined or rejected memories).
pub struct MemoryDecisions<'a> {
    pub store: &'a MemoryStore,
    pub reader: Reader,
}

impl DecisionSource for MemoryDecisions<'_> {
    fn decisions(&self, query: &str, limit: usize) -> Vec<Decision> {
        let want = u32::try_from(limit.saturating_mul(4).max(limit)).unwrap_or(u32::MAX);
        let Ok(hits) = self.store.search(&self.reader, query, want) else {
            return Vec::new();
        };
        let mut out: Vec<Decision> = hits
            .into_iter()
            .filter(|h| h.memory.kind == Kind::Decision)
            .take(limit)
            .map(|h| Decision { id: h.memory.id, text: h.memory.text, trusted: h.memory.trust == Trust::Trusted })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

/// Fixed decisions (tests and offline use).
pub struct StaticDecisions(pub Vec<Decision>);

impl DecisionSource for StaticDecisions {
    fn decisions(&self, _query: &str, limit: usize) -> Vec<Decision> {
        self.0.iter().take(limit).cloned().collect()
    }
}

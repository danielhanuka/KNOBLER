#![allow(dead_code)]

use knobler_engine::journal::Journal;
use std::collections::BTreeMap;

/// Step completions recorded in the store, per (project, step).
pub fn store_completions(journal: &Journal) -> BTreeMap<(String, String), usize> {
    let mut counts = BTreeMap::new();
    let mut seq = 0;
    loop {
        let events = journal.store().events_after(seq, 1024).expect("read journal");
        let Some(last) = events.last() else { break };
        seq = last.seq;
        for e in events.iter().filter(|e| e.completed) {
            *counts.entry((e.project_id.clone(), e.entity_id.clone())).or_default() += 1;
        }
    }
    counts
}

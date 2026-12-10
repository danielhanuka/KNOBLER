//! Judged retrieval evaluation (MEM-02). The set lives in `eval/judged.tsv`.

use std::collections::HashMap;

use crate::{
    Actor, Kind, MemoryStore, Method, NewMemory, Reader, Result, Scope, Source, Visibility,
};

/// The judged set shipped with the crate.
pub const JUDGED: &str = include_str!("../eval/judged.tsv");
/// Results considered per query.
pub const K: u32 = 5;

pub struct Query {
    pub text: String,
    pub relevant: Vec<String>,
    pub category: String,
}

pub struct Set {
    pub docs: Vec<(String, String)>,
    pub queries: Vec<Query>,
}

pub fn parse(text: &str) -> Set {
    let mut set = Set {
        docs: Vec::new(),
        queries: Vec::new(),
    };
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let cols: Vec<&str> = line.split('\t').collect();
        match cols.as_slice() {
            ["D", id, text] => set.docs.push(((*id).into(), (*text).into())),
            ["Q", q, rel, cat] => set.queries.push(Query {
                text: (*q).into(),
                relevant: if *rel == "-" {
                    Vec::new()
                } else {
                    rel.split(',').map(str::to_owned).collect()
                },
                category: (*cat).into(),
            }),
            _ => panic!("bad judged line: {line}"),
        }
    }
    set
}

/// Scores of one method over the set.
#[derive(Debug, Default)]
pub struct Score {
    pub positive: usize,
    pub negative: usize,
    /// Mean fraction of relevant documents in the top K (positive queries).
    pub recall_at_k: f64,
    /// Mean reciprocal rank of the first relevant document (positive queries).
    pub mrr: f64,
    /// Fraction of returned results that are relevant (positive queries).
    pub precision_at_k: f64,
    /// Negative queries that returned anything.
    pub false_positive_queries: usize,
    /// Positive queries with no relevant result in the top K.
    pub missed: Vec<String>,
    /// Recall@K per category.
    pub by_category: Vec<(String, f64)>,
}

pub fn run(set: &Set, method: Method) -> Result<Score> {
    let mut store = MemoryStore::open_in_memory()?;
    let mut ids = HashMap::new();
    for (doc, text) in &set.docs {
        let m = store.write(NewMemory {
            scope: Scope::Project("eval".into()),
            kind: Kind::Note,
            text,
            source: Source::Owner,
            author: Actor::Owner,
            at: "2026-12-06T00:00:00Z",
            visibility: Visibility::Agents,
            tainted_inputs: Vec::new(),
        })?;
        ids.insert(m.id, doc.clone());
    }
    let reader = Reader::Owner {
        project: Some("eval".into()),
    };
    let mut s = Score::default();
    let (mut returned, mut relevant_returned) = (0usize, 0usize);
    let mut cats: Vec<(String, f64, usize)> = Vec::new();
    for q in &set.queries {
        let hits: Vec<String> = store
            .search_with(&reader, &q.text, K, method)?
            .into_iter()
            .map(|h| ids[&h.memory.id].clone())
            .collect();
        if q.relevant.is_empty() {
            s.negative += 1;
            if !hits.is_empty() {
                s.false_positive_queries += 1;
            }
            continue;
        }
        s.positive += 1;
        let found = q.relevant.iter().filter(|r| hits.contains(r)).count();
        let recall = found as f64 / q.relevant.len() as f64;
        s.recall_at_k += recall;
        if let Some(rank) = hits.iter().position(|h| q.relevant.contains(h)) {
            s.mrr += 1.0 / (rank + 1) as f64;
        } else {
            s.missed.push(q.text.clone());
        }
        returned += hits.len();
        relevant_returned += hits.iter().filter(|h| q.relevant.contains(h)).count();
        match cats.iter_mut().find(|c| c.0 == q.category) {
            Some(c) => {
                c.1 += recall;
                c.2 += 1;
            }
            None => cats.push((q.category.clone(), recall, 1)),
        }
    }
    let n = s.positive.max(1) as f64;
    s.recall_at_k /= n;
    s.mrr /= n;
    s.precision_at_k = if returned == 0 {
        0.0
    } else {
        relevant_returned as f64 / returned as f64
    };
    s.by_category = cats
        .into_iter()
        .map(|(c, r, k)| (c, r / k as f64))
        .collect();
    Ok(s)
}

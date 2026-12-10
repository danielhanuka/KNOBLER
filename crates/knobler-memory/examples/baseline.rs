//! Print the judged-set scores of every retrieval method.
//! Run: cargo run -p knobler-memory --example baseline

use knobler_memory::{Method, eval};

fn main() {
    let set = eval::parse(eval::JUDGED);
    println!(
        "judged set: {} documents, {} queries, K={}",
        set.docs.len(),
        set.queries.len(),
        eval::K
    );
    for method in Method::ALL {
        let s = eval::run(&set, method).expect("evaluation");
        println!(
            "\n{}{}\n  recall@{k}={:.3} mrr={:.3} precision@{k}={:.3} positive={} negative={} false_positive_queries={}",
            method.name(),
            if method == Method::DEFAULT {
                " (default)"
            } else {
                ""
            },
            s.recall_at_k,
            s.mrr,
            s.precision_at_k,
            s.positive,
            s.negative,
            s.false_positive_queries,
            k = eval::K,
        );
        let cats: Vec<String> = s
            .by_category
            .iter()
            .map(|(c, r)| format!("{c}={r:.2}"))
            .collect();
        println!("  by category: {}", cats.join(" "));
        println!("  missed: {:?}", s.missed);
    }
}

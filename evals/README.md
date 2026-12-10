# KNOBLER eval fixtures (LRN-02)

`golden.json` is the tuning-visible suite. `holdout.json` is evaluator-only input: proposal generation and tuning code receive only `EvalCorpus::golden_tasks()` and never a holdout task iterator. Both suites carry hidden assertions; adapters receive only task ID, family and prompt.

The lifecycle is `draft -> shadow -> canary -> active -> retired`. Every forward transition consumes a new zero-cost comparison and a later independent review. Promotion requires golden non-regression and a strict holdout win. Policy, gate, budget/quota, pairing and learning-guard changes, including any change to these fixtures, additionally require an explicit owner approval. Canary routing is deterministic and capped at 10% of eligible tasks.

A verified rollback drill in a fresh isolated store is required before the first forward transition of each candidate. `SkillLifecycle::rollback` then restores the exact prior artifact and digest in one command.

Run the integration checks with:

```sh
cargo test -p knobler-learn --test evals
```

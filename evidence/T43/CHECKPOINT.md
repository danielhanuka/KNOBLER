# Checkpoint T43 — 2026-12-06 — Grok 4.7 (reviewer)
## Done
- Rebuilt `knobler-memory` at `55ba354` and reran `cargo test -p knobler-memory`: 16 passed.
- MEM-01 prior decision, correction history, and scope: package tests passed, and the out-of-tree probe showed a beta reader cannot correct, read, or search alpha. Hidden, missing, quarantined, superseded, and rejected ids all return `NotFound` and write no row.
- MEM-02 baseline: `cargo run -q -p knobler-memory --example baseline` reproduced recall@5=0.977, MRR=0.983. Proposed G3 target is in `evidence/T43/REPORT.md`. Corpus and judged-set hits keep original bytes.
- MEM-03: web, file, import, and tainted-input writes stay quarantined and out of search. Export is `MANIFEST.txt`, `memory.jsonl`, and `memory.md`. A status flip without an owner review stamp is rejected.
- Scope: `python3 scripts/plan.py scope T43` -> `15 files changed, 0 out of scope`.
- Adversarial probe `/tmp/t43probe` ended `PROBE_RESULT pass`.
## Next
- Review file is `evidence/T43/REVIEW.md`. Stop for the supervisor. Do not commit.
## Decisions
- Attempt 5 (`7765146`, opencode-go/gpt-6-luna) is the tree under review. The previous `REVIEW.md` judged attempt 4 and is replaced.
- Caller-supplied `Reader` and `author` are the embedder's identity. An agent reader with an owner author can write as the owner; that caller could pass an owner reader directly. Honest agent parameters stay inside project scope and quarantine owner-scope corrections.
## Open questions / blockers
- none
## How to verify what is done
- `cargo test -p knobler-memory` -> `test result: ok. 16 passed; 0 failed`
- `cargo run -q -p knobler-memory --example baseline` -> default `recall@5=0.977 mrr=0.983`
- `python3 scripts/plan.py scope T43` -> `15 files changed, 0 out of scope`

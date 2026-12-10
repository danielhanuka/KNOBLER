# Learning and self-improvement system

KNOBLER learns in two directions: the system improves from its own verified outcomes, and the owner learns from the real work passing through it. Both rest on the same evidence: journal events, gate results and receipts. Nothing in this system changes behavior on a model's say-so.

## 1. Compounding loop (LRN-01, T80)

- Every gate failure writes a failure record: task family, provider, harness digest, context-pack digest, gate, normalized signature (error class, file kind, step type), evidence links.
- Owner rejections are the second signal: a plan sent back for revision or a hunk rejected with a comment is recorded with the same signature scheme. What the owner corrects twice becomes a proposed rule or skill instead of a third correction.
- The second occurrence of a signature creates a **proposal**: a new test, a policy rule or a skill change, drafted in an isolated worktree with the evidence attached.
- Proposals appear in the approvals center in Hebrew with what failed, what is proposed and how it was checked. The owner approves, edits or declines; a declined signature is not proposed again until new evidence appears.

## 2. Evals and skill lifecycle (LRN-02, T81)

- `evals/` holds golden tasks with hidden tests, split into a tuning set and a **holdout** set that proposals never see.
- Lifecycle: `draft → shadow` (runs beside the active version, results recorded, no effect) `→ canary` (used for a bounded share of eligible tasks) `→ active → retired`. Each transition needs the eval comparison against the current baseline and an independent review.
- Every promotion records the previous version; rollback is one command and is exercised in a drill before the first promotion.
- Guard: a proposal that touches policy, gates, budget, pairing or the learning guard itself always requires explicit owner approval and can never be promoted by canary results alone.
- All eval runs use the sim provider or zero-cost eligible adapters.

## 3. Router learning (LRN-03, T45, T82)

- T45 ships fixed routing rules (cascade, cross-family critique, optional race decided by the gates) and records, per provider and task family: verified completion, wall time, rework count, quota used and failure mode. A race is also the cheapest honest comparison of providers on identical work.
- The quota ledger (T48) feeds the router: a provider near the end of its window is not chosen for a long step.
- T82 learns from those records only after a minimum sample per cell; exploration is limited to zero-cost eligible adapters and never overrides the owner's session model choice.
- The fixed rules remain the fallback. The learned router is kept only if it beats them on the internal benchmark.

## 4. Academy (ACA-01…03, T83–T86)

- **Concept graph**: Git, testing, builds, shells, reviews, security and the KNOBLER concepts themselves, with prerequisites.
- **Lessons from real events**: any command, error, diff or decision in the owner's projects can be explained at three depths (beginner, practical, advanced) in Hebrew, citing the actual event. Explanations are generated through the same policy and provenance path as any other model call and are cached with their source event.
- **Owner model**: per-concept mastery inferred from what the owner does unaided, asks about and gets right in exercises. Mastered concepts stop being explained by default; weak ones are offered for spaced review.
- **Exercises** run in disposable projects under the sandbox; they can never touch a real project.
- **Switch**: learning mode off hides every teaching element; the data stays local and is included in export.

## 5. Technology intelligence (LRN-04, T90)

- Watches the pinned upstreams in `KNOBLER-3-UPSTREAM.md`, their licenses and the provider terms pages, using conditional requests.
- Deterministic filters run before any model: license file changes, security advisories, protocol or CLI breaking changes on a pinned dependency.
- Remaining items are summarized by the quarantined reader, which has no write, shell or network capability beyond the fetch.
- A change that affects a decision is evaluated in an isolated worktree and becomes a proposal; the weekly brief is in Hebrew; the phone is alerted only when a decision changes.

## Measures

Verified completion rate, false-DONE count (target 0), rework per task, input tokens per verified step (context packs), share of included quota used and work deferred across windows, proposals accepted and rolled back, router gain over baseline, lessons opened and exercises completed. Numerical targets are fixed with the owner after the first baseline (D-05).

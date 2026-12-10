# Report T14
1. Task T14, branch `task-T14`, base `7cdef42751a977be59b8e57f61040afc5ec41f67`, worktree HEAD `56f1f067ffc9cd8bf324fdcacff3bb9ea69028a2` plus uncommitted fixes. Tool and model: Grok 4.7. Attempt 3. Fixes the 4 defects in the attempt-2 `evidence/T14/REVIEW.md`. No commit, merge, or push.
2. Environment: Apple arm64, macOS 27.2.1 (26B131), rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05). `CARGO_TARGET_DIR=${TMPDIR:-/tmp}/knobler-t14-target` (resolved under `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T14/`).
3. Acceptance
   - Clause: the owner sees the exact plan revision before dispatch; the worktree is unchanged until approval. (Task Accept and ORC-01.)
   - Command: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t14-target" cargo test -p knobler-manager -- --nocapture`
   - Output (deciding lines):
     ```text
     test orc01_owner_sees_exact_revision_and_worktree_is_unchanged_until_approval ... ok
     test regression_boundary_escapes_are_rejected ... ok
     test regression_digest_is_injective ... ok
     test regression_present_shows_network_and_paths ... ok
     test regression_single_star_is_one_level ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     ```
   - Result: pass. `present` still shows revision, digest, network, and step paths. `canonical` now writes `[{count};` so the reviewer's 1-element (110-byte) list and 11-element (first item 10 bytes) list no longer share a digest, for both `step.paths` and `boundary.write_paths`. `work/*` accepts `work/file` and rejects `work/sub/deep/secret`; `work/**` still accepts the deep path.

   - Clause: Selected model is the one recorded as executor; ineligible adapters are not offered. (ORC-02.)
   - Command: same `cargo test -p knobler-manager`.
   - Output (deciding lines):
     ```text
     test orc02_selected_model_is_recorded_and_ineligible_adapters_are_not_offered ... ok
     test sim_provider_is_an_eligible_included_executor ... ok
     test regression_cascade_normalizes_avoid_family ... ok
     ```
   - Result: pass. `Family("Anthropic")`, `Family("ANTHROPIC")`, and `Family(" anthropic ")` cascade to `codex` (openai). `Family("OpenAI")` cascades to `claude` (anthropic). Metered and unknown adapters stay unoffered. Dispatch records `claude:sonnet` when that model was selected.

   - Clause: Every plan shows the critique; a seeded deviation triggers re-planning instead of pushing on. (ORC-09.)
   - Command: same `cargo test -p knobler-manager`.
   - Output (deciding lines):
     ```text
     test orc09_critic_must_be_a_different_family ... ok
     test orc09_every_plan_shows_the_critique_and_a_weak_plan_is_revised ... ok
     test orc09_rejected_plan_cannot_be_approved ... ok
     test orc09_seeded_deviation_triggers_replanning_not_pushing_on ... ok
     test regression_critic_independence_cannot_be_bypassed ... ok
     test regression_forged_critique_is_refused ... ok
     test regression_failed_replan_halts_dispatch_of_the_old_plan ... ok
     test regression_deviation_after_failed_propose_is_nothing_proposed ... ok
     ```
   - Result: pass. A first `propose` that fails `Plan(NonZeroBudget(100))` or `CritiqueInvalid` leaves history empty, and `report_deviation` then returns `NothingProposed`. A seeded deviation on an approved plan still supersedes it and requires a new approval.

   - Lint, same target dir: `cargo clippy -p knobler-manager --all-targets -- -D warnings` then `cargo fmt -p knobler-manager --check`. Result: pass (exit 0, no diff).
   - Scope: `python3 scripts/plan.py scope T14` -> `16 files changed, 0 out of scope`. Result: pass.
4. Fixture hashes: none. No fixture files were added or read.
5. Files added or changed
   - `crates/knobler-manager/src/plan.rs` — terminate list counts in `canonical`; `/*` is one segment, `/**` is any descendant.
   - `crates/knobler-manager/src/models.rs` — `cascade_other_family` compares a normalized `avoid`.
   - `crates/knobler-manager/src/manager.rs` — `report_deviation` requires a stored proposal.
   - `crates/knobler-manager/tests/orchestration.rs` — regressions for the four attempt-2 defects.
   - `evidence/T14/CHECKPOINT.md`, `evidence/T14/REPORT.md` — this attempt.
6. Requests: none. No contract change. Cargo.lock was not edited. Planner and critic sessions remain the sim traits.
7. Open risks and the next action
   - Family independence is still the normalized vendor string. Live models are unverified; development stays on the sim provider.
   - The known list-framing collision is covered. A formal decoder round-trip of every `Plan` value was not added.
   - Next action: independent review, rerunning the command in section 3 and the four probes in the attempt-2 review.

## Attempt 6 — fix for review defect 1 (ORC-01 presentation sequencing)
- Change: `Manager::present(&mut self)` now records that the current revision was shown (private `Proposal.presented`); `approve` returns `Error::NotPresented` unless the current revision was presented. Existing tests call `present()` before `approve`; new test `regression_approval_requires_presentation` covers the reviewer's bypass (approve without present -> `NotPresented`, dispatch -> `NotApproved`; after present, approve and dispatch succeed). A new revision starts with `presented: false`.
- `cargo test -p knobler-manager` -> `22 passed; 0 failed` (integration), 1 unit passed.
- `cargo clippy -p knobler-manager --all-targets -- -D warnings` -> ok; `cargo fmt -p knobler-manager` applied; `python3 scripts/plan.py scope T14` -> `16 files changed, 0 out of scope`.
- Files: `crates/knobler-manager/src/manager.rs`, `crates/knobler-manager/tests/orchestration.rs`.
- Requests: none. Residual: `presented` records a call to `present()`, not that a human actually read it; the client UI is responsible for rendering the returned text.

# Checkpoint T41 — 2026-12-06 — OpenCode, GPT-6 Luna (reviewer)
## Done
- Clause 1 independently rerun: one skill materialized to Claude and Codex layouts and both adapters returned `KN-SKILL-7421`; command and output captured for REVIEW.md.
- Clause 2 independently rerun: unhandled Codex `deny shell git push --force*` produced `Severity::Block` before dispatch (and test asserts no workspace file / receipt); explicit `on_unenforceable: warn` produced `Severity::Warn` and proceeded.
- Clause 3 independently rerun: first-fixture import saw 3 skills, 17 agents, 7 executors, 18 policies, and `skipped: []`; compilation assertions passed for all executor profiles and launched argv.
- Adversarial case: existing symlink at generated `.claude` directory was not followed; outside directory stayed empty and compilation warned; 1 test passed.
- Independent rebuild: full `cargo test --offline -p knobler-harness` passed (10 unit, 7 acceptance, 10 compile; one ignored Ollama test).
- Scope: `python3 scripts/plan.py scope T41` -> `17 files changed, 0 out of scope`.
## Next
- Write the final independent review with observed outputs, limitations, and verdict.
## Decisions
- The attempted crate target under `crates/knobler-harness/target` failed with `Operation not permitted`; use `evidence/T41/reviewer-target` for build artifacts, within allowed evidence paths.
## Open questions / blockers
- Need test whether import and enforcement output substantiate claims; perform adversarial probe after all acceptance clauses.
## How to verify what is done
- `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile one_skill_runs_under_two_adapters -- --exact --nocapture` -> 1 passed; output: `claude: skill read from .claude/skills, adapter answered KN-SKILL-7421`; `codex: skill read from .agents/skills, adapter answered KN-SKILL-7421`.
- `... compile unsupported_deny_blocks_before_dispatch -- --exact --nocapture` -> finding severity `Block`; 1 passed. `... compile owner_may_downgrade_to_a_warning -- --exact --nocapture` -> finding severity `Warn`; 1 passed.
- `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile this_repository_imports_as_the_first_fixture -- --exact --nocapture` -> imported 3/17/7/18 with no skips; all adapter-profile assertions passed (1 test).
- `... compile symlink_in_the_workspace_is_not_followed -- --exact --nocapture` -> 1 passed; no write followed symlink.
- `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness` -> 10 unit + 7 acceptance + 10 compile passed, 1 ignored.
- `python3 scripts/plan.py scope T41` -> `17 files changed, 0 out of scope`.

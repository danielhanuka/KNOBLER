# Review T41 — OpenCode, GPT-6 Luna (implementer: claude:sonnet)

1. Rebuilt from task branch revision `0090e80`:

   `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness`

   Result: exit 0. `10 passed` unit tests, `7 passed` acceptance tests, `10 passed; 1 ignored` compile tests, and `0` doc tests. The ignored test is `live_ollama_follows_the_compiled_skill` (requires a local Ollama daemon/model). Build artifacts were removed from the evidence directory after testing.

2. Each `Accept:` clause rerun:

   - **“one skill runs under two adapters”**

     `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile one_skill_runs_under_two_adapters -- --exact --nocapture`

     ```
     claude: skill read from .claude/skills, adapter answered KN-SKILL-7421
     codex: skill read from .agents/skills, adapter answered KN-SKILL-7421
     test one_skill_runs_under_two_adapters ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out
     ```

     **pass.** The same compiled skill bytes were read from both adapter-native skill locations by two fixture executables using the adapter kit. These executables are test stand-ins, not vendor CLIs; live Claude/Codex behavior remains unverified.

   - **“an unsupported constraint blocks or warns before dispatch”**

     `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile unsupported_deny_blocks_before_dispatch -- --exact --nocapture`

     ```
     Finding { source: "policy:no-force-push", detail: "codex cannot enforce `deny shell git push --force*` (shell-rule)", severity: Block }
     test unsupported_deny_blocks_before_dispatch ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out
     ```

     `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile owner_may_downgrade_to_a_warning -- --exact --nocapture`

     ```
     [Finding { source: "policy:no-force-push", detail: "codex cannot enforce `deny shell git push --force*` (shell-rule)", severity: Warn }]
     test owner_may_downgrade_to_a_warning ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out
     ```

     **pass.** The blocking test also asserts no workspace file or dispatch receipt is created when blocked.

   - **“this repository's own harness (`AGENTS.md`, `.agents/skills`, `tasks/agents.json`, `tasks/executors.json`, `.opencode`) imports as the first fixture”**

     `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile this_repository_imports_as_the_first_fixture -- --exact --nocapture`

     ```
     skills: ["hebrew-check", "lead-operations", "task-evidence"]
     agents: [17 entries]
     executors: ["agy", "claude", "codex", "cursor", "gemini", "grok", "opencode"]
     policies: [18 entries]
     skipped: []
     ...
     test this_repository_imports_as_the_first_fixture ... ok
     test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out
     ```

     **pass.** The test additionally checks imported skill activation, executor profile/launch compilation, and that repository OpenCode agent rules survive re-compilation.

3. Scope: `python3 scripts/plan.py scope T41`

   ```
   17 files changed, 0 out of scope
   ```

4. Adversarial probe: `CARGO_TARGET_DIR=$PWD/evidence/T41/reviewer-target cargo test --offline -p knobler-harness --test compile symlink_in_the_workspace_is_not_followed -- --exact --nocapture`

   ```
   test symlink_in_the_workspace_is_not_followed ... ok
   test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out
   ```

   A pre-existing `.claude` symlink pointed outside the test workspace. The test confirmed the outside directory remained empty and compilation warned rather than following it.

5. Defects: none found in the acceptance paths. Limitations: the native Claude/Codex tests use file-reading script stand-ins; actual vendor CLI parsing/enforcement is unverified. The ignored live Ollama test was not rerun. Initial attempt to use `crates/knobler-harness/target` failed with `Operation not permitted`; the rebuild used the permitted `evidence/T41/reviewer-target` path instead.

VERDICT: PASS

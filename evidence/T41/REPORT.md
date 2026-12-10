# Report T41

1. Task T41 (HAR-02), branch `task-T41`, base `bed748c`, Claude Code, model claude-sonnet-5-5.
2. Environment: macOS (Darwin 27.2.0), cargo 1.100.1, Ollama 0.40.21 with `qwen2.5-coder:1.5b`.
   `export CARGO_TARGET_DIR=$PWD/crates/knobler-harness/target` for every cargo command below (the sandbox denies `./target`).

3. Acceptance

### "one skill runs under two adapters" — pass (limits stated below)

Real model, local adapter (`adapters/ollama.json` through the T13 kit; the compiled skill travels in the prompt):

`cargo test --offline -p knobler-harness --test compile live_ollama -- --ignored --nocapture`

```
receipt Receipt { executor: "ollama:qwen2.5-coder:1.5b", billing: "included", cli_version: "ollama version is 0.40.21", spawns: 1 }
answer KN-SKILL-7421
test live_ollama_follows_the_compiled_skill ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 10 filtered out; finished in 0.15s
```

Three further runs before the last edits gave the same answer.

Two file-reading layouts (claude, codex), same registry skill, byte-identical in each native directory:

`cargo test --offline -p knobler-harness -- --nocapture --test-threads=1` (full output: `cargo-test.txt`)

```
claude: skill read from .claude/skills, adapter answered KN-SKILL-7421
codex: skill read from .agents/skills, adapter answered KN-SKILL-7421
```

Limit: the claude and codex "binaries" here are shell scripts that read the skill only from that vendor's directory. They go through the real adapter kit, but they are not the vendor CLIs. **Real claude, codex, opencode, gemini, grok, cursor and agy reading these files: unverified.** `claude` is metered (D-10); `opencode debug` and `gemini` failed in this sandbox with `EPERM` on their home directories.

### "an unsupported constraint blocks or warns before dispatch" — pass

Same command.

```
[Finding { source: "policy:no-force-push", detail: "codex cannot enforce `deny shell git push --force*` (shell-rule)", severity: Warn }]
Finding { source: "policy:no-force-push", detail: "codex cannot enforce `deny shell git push --force*` (shell-rule)", severity: Block }
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
test owner_may_downgrade_to_a_warning ... [Finding { source: "policy:no-force-push", detail: "codex cannot enforce `deny shell git push --force*` (shell-rule)", severity: Warn }]
test unsupported_deny_blocks_before_dispatch ... Finding { source: "policy:no-force-push", detail: "codex cannot enforce `deny shell git push --force*` (shell-rule)", severity: Block }
test result: ok. 10 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.29s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

`unsupported_deny_blocks_before_dispatch` also asserts: workspace left empty, no receipt in the store, claude gets `{"permissions":{"deny":["Bash(git push --force*)"]}}`, and claude launched with `--dangerously-skip-permissions` blocks.

### "this repository's own harness imports as the first fixture" — pass

`this_repository_imports_as_the_first_fixture`: 3 skills (all activate), 17 agents, 7 executors, 18 policies (`opencode.json` + 17 agent files), nothing skipped, no registry load errors. Every rule of `.opencode/agents/apple-ios.md` is present in the recompiled agent file. Compiled for agent `harness`, with a declared write-scope boundary:

```
agy      profile     files= 4 enforced= 1 blocks=21 warns=0
agy      as launched files= 4 enforced= 1 blocks=21 warns=0
claude   profile     files= 5 enforced=22 blocks= 0 warns=0
claude   as launched files= 4 enforced= 1 blocks=21 warns=0
codex    profile     files= 4 enforced= 1 blocks=21 warns=0
codex    as launched files= 4 enforced= 1 blocks=21 warns=0
cursor   profile     files= 4 enforced= 1 blocks=21 warns=0
cursor   as launched files= 4 enforced= 1 blocks=21 warns=0
gemini   profile     files= 5 enforced= 1 blocks=21 warns=0
gemini   as launched files= 5 enforced= 1 blocks=21 warns=0
grok     profile     files= 4 enforced= 1 blocks=21 warns=0
grok     as launched files= 4 enforced= 1 blocks=21 warns=0
opencode profile     files= 5 enforced=22 blocks= 0 warns=0
opencode as launched files= 5 enforced= 1 blocks=21 warns=0
test this_repository_imports_as_the_first_fixture ... ImportReport {
```

Other checks: `cargo clippy --offline -p knobler-harness --all-targets -- -D warnings` clean (`clippy.txt`); `cargo fmt -p knobler-harness --check` exit 0; `bash scripts/ci.sh --fast` (`ci-fast.txt`):

```
ci: ok   cargo build (14s)
ci: ok   cargo test (99s)
ci: ok   web build (1s)
ci: ok   web test (0s)
ci: ok   plan validate (0s)
ci: PASS in 114s (--fast)
```

`python3 scripts/plan.py validate`: `96 tasks (31 done), 103 requirements, 17 agents, 0 errors`. `python3 scripts/plan.py scope T41` printed `0 files changed, 0 out of scope` (it does not see uncommitted work, so it proves nothing yet; `git status` shows only `crates/knobler-harness/**`, `evidence/T41/**` and `Cargo.lock`). Full `ci.sh`: unverified.

4. Fixture hashes (sha256)

```
5afd99dbb143fadeb5b887b3862abf636d753925fc2d8bf86eee17cd568c4748  adapters/ollama.json
510979275e66218c4c7ae7337b406a80379a189c1c77a04531b9c217ec798088  tasks/executors.json
e6d6c88035b81b59d581add7b2b07100986fd611a60a4f24b1f92c02fac3716b  tasks/agents.json
fd7d794fd04bc720117dc5a460275ebeb2f2d308f002b5d3541dfbb0c8405ed9  AGENTS.md
55dfb33829a86110a5c45890963c88b01fc64b7942a5d63ccf4447c14a516443  opencode.json
3d9ab02171787bb4a2fd6479ffff09640cf5adbaa99fa0f331d47c480d387241  .agents/skills/hebrew-check/SKILL.md
83b0772fbaa0383471a27126b99740b3f9738b6216cbb55fc12849b31cbcd00b  .agents/skills/lead-operations/SKILL.md
cad4098b7b2d16e533dc791c8fd1b84ef89541edca844111a48637817f01c141  .agents/skills/task-evidence/SKILL.md
```

5. Files

- `src/target.rs` (new): per-adapter profile; `launched_with` removes permission support under approve-all flags.
- `src/constraint.rs` (new): constraints from policies, agent scope and activated hooks only, never from instruction text.
- `src/compile.rs` (new): native files, findings, digest, safe workspace writes.
- `src/import.rs` (new): repository harness to KNOBLER tree.
- `src/registry.rs`: `compile`, `dispatch_compiled`, `CompiledDispatch`.
- `src/scan.rs`: two helpers made `pub(crate)`. `src/lib.rs`: exports.
- `Cargo.toml`: `knobler-proto` (JSON writer), dev-dependency `knobler-providers`. No new third-party crate. `Cargo.lock` changed by cargo.
- `tests/compile.rs` (new).

What is written per adapter: claude `CLAUDE.md`, `.claude/skills`, `.claude/settings.json`; opencode `AGENTS.md`, `.agents/skills`, `.opencode/agents/<id>.md` or `opencode.json`; gemini `AGENTS.md`, `.agents/skills`, `.gemini/settings.json`; codex, cursor, agy `AGENTS.md`, `.agents/skills`; grok `AGENTS.md`, `.claude/skills`; ollama prompt text only.

6. Requests

- Contract: add to `docs/CONTRACTS.md` "Harness manifest" the policy fields this task defines: `rules:` (list of `"allow|deny|ask <action> <resource>"`, actions `shell`, `read`, `edit`, `subagent`), `applies_to:` (agent ids or `*`), `on_unenforceable: warn|block`; agent `scope:`; hook events `pre-tool`, `post-tool`, `session-start`, `stop` (adapter) and `dispatch`, `session-end` (daemon).
- Caller contract for T45 / the daemon: (a) build the profile with `Target::builtin(id)?.launched_with(&manifest.start_argv)`; the compiler does not do this by itself; (b) do not start a session on `CompiledDispatch::Blocked`; (c) put `write_roots` into the `GrantSet` before declaring `Boundary { write_scope: true }`; with several lists a path must be covered by each; (d) send `prompt_prelude` ahead of the first turn; (e) launch opencode with `--agent <id>` when compiled for an agent, otherwise the agent file is ignored.
- `Operation not permitted`: cargo target in `./target` and `crates/target`; `~/.local/share/opencode/log`, `~/.gemini/projects.json` during CLI discovery. None worked around beyond the in-scope target directory.
- MEMORY: sandboxed sessions can build with CARGO_TARGET_DIR inside their own crate; `crates/target` (the ci.sh fallback) is also denied for a crate-scoped task.

7. Open risks and next action

- Native rule syntax (Claude `Bash(..)`/`Read(..)`/`Edit(..)`/`Task` and hook JSON, OpenCode agent file) is not checked against a live CLI. OpenCode follows the format of this repository's generated files.
- The approve-all downgrade is deliberately strict. `--auto` (OpenCode) and `--dangerously-skip-permissions` (Claude) may still honor deny rules; that is unverified, so they are treated as unsupported. As a result this repository's own supervisor launch flags would block its deny rules. Relaxing this needs a live proof per CLI (T66 or a lead decision).
- Profiles are conservative: codex, gemini, cursor, grok and agy may have rule features that the compiler does not render, so their deny rules block.
- Only the files KNOBLER writes are checked. Other user or home settings of a CLI that widen permissions are not inspected.
- Not rendered: harness tools, templates, decisions, failures, and Claude agent files.
- This repository already has its own `opencode.json` and `.opencode/agents`; compiling into such a workspace blocks where the bytes differ, by design.
- Import adds a `tests:` line and a structural `<skill>-import` test to each copied skill, because the registry activates only tested skills. That test checks name and description, not behavior.

Next action: independent review. Nothing was committed, merged or pushed.

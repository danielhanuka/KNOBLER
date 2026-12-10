# Review T105 — Antigravity / Claude Sonnet 5.5 (implementer: agy:default)

## 1. Rebuilt from the task branch at `0f87649` (`T105: supervisor checks`)

Plain sandboxed commands failed here with `sandbox-exec: sandbox_apply: Operation not permitted` (nested Seatbelt). I ran the cargo, git and python commands below with the tool's `BypassSandbox` option (the owner-approval path). They wrote only to `/tmp`. Nothing was written under the repo except this file and CHECKPOINT.md.

```
cargo test --offline -p knobler-providers --target-dir /tmp/t105-review-cargo
```
Deciding output:
```
Running tests/contract.rs
running 23 tests
test t93_f5_and_f5b_strict_url_host_parsing_and_case_insensitive_audit_outbound ... ok
test t93_f4b_deny_declared_credential_is_case_insensitive_and_resolves_symlinks ... ok
test t93_f4_credential_path_guard_covers_executors_symlinks_and_ssh_without_overblocking ... ok
test no_adapter_code_opens_credential_files ... ok
test outbound_hosts_are_official_or_loopback ... ok
test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
Running tests/offline.rs
test offline_scenario_on_the_local_model ... ignored, needs a running local Ollama
test offline_scenario_from_the_recording ... ok
test result: ok. 1 passed; 0 failed; 1 ignored
```
Also rerun:
- `cargo test --offline -p knobler-manager -p knoblerd`: all suites ok (manager 9+22+...+11, knoblerd bins/integration, 0 failed).
- `cargo clippy --offline -p knobler-providers --all-targets --no-deps -- -D warnings`: exit 0.
- `evidence/T105/CHECKS.txt` ends `CHECKS: PASS`.

## 2. `Accept:` clause rerun

Clause: "every reproduction in `evidence/T93/REVIEW.md` §5 items 5–6 is a regression test that now refuses; the adapter contract suite still passes."

`evidence/T93/REVIEW.md` is not in this worktree. I read it from `git show 03bff2a:evidence/T93/REVIEW.md`. I compared §5 items 5 (F4/F4b) and 6 (F5/F5b) and Probe 4a against the new tests in `crates/knobler-providers/tests/contract.rs:683-944`.

| T93 reproduction | Regression test | Result |
|---|---|---|
| `.claude.json`, `.gemini/google_accounts.json`, `.cursor/cli-config.json`, `.ssh/id_ed25519` unrefused | f4 list (lines 685-701), plus every `creds` entry of `tasks/executors.json` as exact, nested and uppercase | refused, pass |
| `link -> .codex/auth.json` unrefused (symlink) | f4 absolute, relative, dangling, directory and loop symlinks; `Manifest::load` and `Recording::load` also refuse | refused, pass |
| unrelated `proj/config.toml` over-blocked | f4 allowed list, plus the `ok_link` symlink to a clean file | accepted, pass |
| `.CLAUDE.JSON` bypasses `deny_declared_credential` (F4b) | f4b: exact, uppercase and symlink cases | refused, pass |
| `https://claude.ai:x@evil.com/p`, `https://evil.com?x=.claude.ai/`, `evil.com#.claude.ai`, `https://evil.com/://claude.ai`, `https://evil.com/://localhost`, `http://[claude.ai]@evil.com`, `http://[localhost]@evil.com`, `claude.ai@evil.com`, `evilclaude.ai`, `api.openai.com.evil.com` | f5 `bypass` list, which contains all of them; `host_allowed` is `Err` and `is_loopback` is false | refused, pass |
| `audit_outbound(["API.OPENAI.COM"], codex)` flagged (F5b) | f5 asserts it returns an empty list. An evil host and a uppercase official host in the same list flag only the evil one. | pass |

Adapter contract suite: 23 of 23 pass, including pre-existing `outbound_hosts_are_official_or_loopback`, `no_adapter_code_opens_credential_files` and `executors_json_is_the_first_manifest_fixture_and_never_dispatches`.

Result: **pass**.

## 3. Scope

```
python3 scripts/plan.py scope T105
5 files changed, 0 out of scope
```

## 4. Adversarial probe

I wrote a throwaway crate in `/tmp/t105-probe` (path dependency on the task's `knobler-providers`, outside the repo) and ran it with `cargo run --offline`. Cases the implementer did not list:

- **Hosts refused (correct):**
  - `https://api.openai.com:443@evil.com`
  - `https://evil.com%2f.claude.ai`
  - `https://evil.com:443/https://claude.ai`
  - `https://evil.com/?u=https://claude.ai`
  - `127.0.0.1.evil.com`, `127.1`, `2130706433`
  - `[::ffff:127.0.0.1]`
  - `localhost.evil.com`
  - `api.openai.com.` and `http://localhost.` (strict trailing-dot rejection)
  - a tab suffix
  - a Unicode one-dot-leader label
  - `ftp://claude.ai`
  - `http://0.0.0.0`
- **Hosts accepted (correct per URL grammar):**
  - `HTTP://Claude.AI`
  - `https://claude.ai:443/v1?x=@evil`
  - `https://claude.ai#@evil.com`
  - `https://claude.ai?@evil.com` (the `@` is after the authority ends)
  - `https://[::1]:80`
  - `http://localhost:80`
- **Paths refused:**
  - `~/.claude.json`
  - the relative `.claude.json`
  - `.claude.json/`
  - `.Claude.Json`
  - `.ssh/id_ed25519_work`
  - `.ssh/id_rsa.bak`
  - `.local/share/OpenCode/AUTH.JSON`
  - `Library/Application Support/Antigravity/x`
  - `.config/opencode/x`
- No bypass found.

## 5. Defects and observations (none blocking)

1. **Low, rustfmt drift.** `cargo fmt --check -p knobler-providers` reports diffs in `src/policy.rs` (around lines 236 and 370) and `tests/contract.rs` (around lines 895 and 907). `scripts/ci.sh` does not run fmt, so CHECKS is unaffected. Fix with `cargo fmt -p knobler-providers`.
2. **Low, broad directory match.**
   - A path with a `.gemini`, `.claude`, `.codex`, `.grok` or `.cursor` ancestor component is refused. Examples: `proj/.gemini/settings.json`, `proj/.claude/settings.json`, `proj/.cursor/rules/a.md`.
   - Any `auth.json` or `.ssh/*.pub` is refused anywhere on disk.
   - This matches the "credential directories" intent and the `creds` lists in `tasks/executors.json`.
   - It could refuse an adapter manifest or recording stored under such a directory (for example an agent-tool worktree under `~/.claude/...`), because `manifest.rs:175` and `recording.rs:121` call the guard on the load path.
   - Not a regression of the Accept clause. Worth knowing for T101 wiring.
3. **Info, pre-existing semantics.** `host_allowed` still accepts any subdomain of an official host (`evil.claude.ai`). The allowlist semantics are unchanged by this task.
4. **Info, open at requirement level.**
   - SEC-05: the runtime credential-access scan and wiring of these guards into `knoblerd` are T93 F3 and T101, not T105.
   - SEC-10: a live outbound connection list needs a running daemon with real adapters. T105 only fixes the host parsing and audit functions.

VERDICT: PASS

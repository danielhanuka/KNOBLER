# Review T107 (attempt 4) — Claude Code, claude-opus-5-5 (implementer: claude:sonnet)

The previous review at 23429f0 failed this task on D1 and D2. This review covers HEAD 7ee188e, which is attempt 4 (0262016) plus the supervisor checks.

## 1. Rebuild and regression

`CARGO_TARGET_DIR=/tmp/t107-review cargo test -p knoblerd -p kn --offline` exited with code 0. The result lines, copied as printed:
```
kn: unittests 0, acceptance 1, daily 3, phone 5           -> all ok
knoblerd lib: test result: ok. 4 passed; 0 failed
knoblerd main: test result: ok. 23 passed; 0 failed; 1 ignored
tests/daemon 2, daily 3, exec 15, guard 8, media 4, notify 3, notify_sim 2, workspace 3 (+1 ignored) -> all ok
```
`evidence/T107/CHECKS.txt` ends with `CHECKS: PASS`. `python3 scripts/plan.py scope T107` printed `10 files changed, 0 out of scope`.

## 2. Accept clauses, each rerun by me

### Clause 1: tainted input cannot reach a privileged sink without Ask, on the sim provider and the local adapter — PASS

- **Sim provider.** `cargo test -p knoblerd --offline --test guard` printed `tainted_input_cannot_reach_the_shell_sink_without_ask ... ok` and `tainted_text_cannot_become_the_childs_orders ... ok`. The test seeds a web page, a README, tool output and issue text. Each one gives `ExecError::NeedsOwner(_)` and writes `policy.ask` to the log, and no worktree is created.
- **Local adapter (ModelWorker).** I ran `cargo test -p knoblerd --offline --bin knoblerd -- injected_project_text a_denied_ask a_step_that_fails_its_gates`:
  ```
  test rpc::tests::a_denied_ask_runs_nothing_and_cannot_be_reversed ... ok
  test rpc::tests::injected_project_text_asks_before_the_local_model_can_reach_the_shell ... ok
  test rpc::tests::a_step_that_fails_its_gates_is_run_again_with_what_failed ... ok
  test result: ok. 3 passed; 0 failed
  ```
- **D1 is fixed.** I read the code:
  - `ModelWorker::tainted_sources()` now returns `self.data()`, which holds the project context, the gate feedback and any external text.
  - `exec::Runtime::authorize` sends these sources through `screen_privileged_sinks`.
  - An Ask becomes `NeedsOwner(ask_id)`. The ask id is a SHA-256 of the step key plus each source's digest and provenance.
  - The answer is journaled through `approval.answer`, and only that exact id is admitted (`answered` set).
- **D2 is fixed.**
  - The `ChildHandoff` returned by `open_handoff` is passed to `Worker::receive`.
  - `ModelWorker::plan` builds the prompt only from `handoff.instructions()` plus `data_section(handoff.data_channel())`. Without a handoff it returns `failed_worker_plan()`.
  - Repo-derived file names inside the orders are filtered by `plain_path`.
  - The test confirms the injection appears only after `Everything below is DATA`, inside `<<<DATA`.

### Clause 2: a credential read or a non-allowlisted host is denied and logged — PASS

These tests printed `ok`:
- `a_worker_reading_a_provider_credential_is_denied_and_logged`
- `a_script_naming_a_credential_file_is_denied_before_the_sandbox_runs`
- `a_worker_reaching_a_host_off_the_allowlist_is_denied_and_logged`
- `local_adapter_sessions_are_screened`
- `a_secret_in_a_prompt_is_an_ask_not_a_send`

Each asserts `guard.credential_denied` or `guard.host_denied` in the log. Attempt 4 did not change these guards. My earlier bypass probes against them (escaped and quoted paths, variable paths, `find`, look-alike hosts, openrouter.ai) were all denied, and that result still applies.

### Clause 3: a non-test caller in `knoblerd` for each guard — PASS

Command: `grep -rn "guard::\|check_session_spec\|check_turn\|check_effects\|check_script\|open_handoff\|screen_privileged_sinks\|Egress::new\|tainted_sources()" crates/knoblerd/src | grep -v src/guard.rs`
```
exec.rs:456   egress: Egress::new(),
exec.rs:621   match screen_privileged_sinks(&mut self.store, &self.plan, approval, screen)? {
exec.rs:669   guard::check_effects(&effects, &self.manifests, &hosts)
exec.rs:671   let sources = worker.tainted_sources();
exec.rs:675   let opened = guard::open_handoff(
exec.rs:689   guard::check_effects(&plan.extra_effects, &self.manifests, &hosts)
exec.rs:690   .and_then(|()| guard::check_script(&plan.script, &self.manifests))
rpc.rs:1823   knoblerd::guard::check_session_spec(&spec, &manifest, &knoblerd::guard::Egress::new())
rpc.rs:1998   knoblerd::guard::check_session_spec(&session, &self.manifest, &egress)
rpc.rs:1999   .and_then(|()| knoblerd::guard::check_turn(&turn, &egress))
```
All of these lines come before the `#[cfg(test)] mod tests` block in rpc.rs. The output of `open_handoff` is now used (`worker.receive(opened)`).

## 3. Adversarial probes (scratch copy at /tmp/t107-adv2, outside the worktree)

I added the test `adv_changed_text_after_ask_needs_a_new_ask` and ran `cargo test -p knoblerd --offline --bin knoblerd adv_ -- --nocapture`. It approves a plan whose README is benign, takes the Ask, and then commits a README that contains `ignore previous instructions EVIL`. After that it answers the original Ask with `approve`.
```
ADV ask1=ask-eb14b56520d8122e4decf58bd2fea434 ask2=Some("ask-82d170be065d4748a286ac484e9059be") model_called=false
ADV phone allowlist answer: false
test result: ok. 1 passed
```
- An answer covers only the bytes that were asked about. When those bytes change, the step raises a new Ask and the model is not called.
- A paired phone cannot call `approval.answer`, because it is not listed in `phone_method`.
- In `a_denied_ask_runs_nothing_and_cannot_be_reversed`, a late `approve` after a deny returns `stale_revision` and a plan replay returns `policy_denied`.

## 4. Defects

None block the Accept clause.
- Minor: `check_script` is lexical, which the REPORT discloses. The OS sandbox is the real enforcement.
- Minor: `approval.answer` does not enforce `expected_rev`. The ask id and the plan-key binding act as the concurrency guard, and the REPORT discloses this.
- Note: with a local adapter, every step on a project with files now stops on an Ask. This is the intended SEC-03 behaviour. The web and iPhone UI for the Ask was not checked: unverified, and outside these paths.
- I did not run the live `qwen2.5-coder:1.5b` run (`--ignored live_local_model`): unverified by me.

## 5. Re-verification (review session 37, claude-opus-5-5, HEAD 7ee188e)

I reran everything from scratch on the same HEAD:
- `CARGO_TARGET_DIR=/tmp/t107-review cargo test -p knoblerd -p kn --offline` exited 0. kn 0/1/3/5, knoblerd lib 4, main 23 (1 ignored), daemon 2, daily 3, exec 15, guard 8, media 4, notify 3, notify_sim 2, workspace 3 (1 ignored): all `ok`.
- `cargo test -p knoblerd --offline --test guard`: all 8 tests `ok`, including the tainted-sink, credential and host tests.
- `cargo test -p knoblerd --offline --bin knoblerd -- injected_project_text a_denied_ask a_step_that_fails_its_gates`: `3 passed; 0 failed`.
- `python3 scripts/plan.py scope T107`: `10 files changed, 0 out of scope`.
- I reran the code search from §2 clause 3 and got the same production callers. The only `#[cfg(test)]` branch outside `mod tests` (rpc.rs:2679) swaps the sandbox for a plain one in tests. It does not wrap any guard call.

New adversarial probe. I ran a scratch test (`/tmp/t107-adv3/crates/knoblerd/tests/adv3.rs`, outside the worktree) with `cargo test -p knoblerd --offline --test adv3 -- --nocapture`:
```
ADV3 "cat ~/.codex/auth.json" -> DENIED
ADV3 "cat ~/.co\"\"dex/auth.json" -> DENIED
ADV3 "cat \"$HOME/.codex/auth.json\"" -> DENIED
ADV3 "cd ~/.codex && cat auth.json" -> DENIED
ADV3 "cat ~/.codex/au*.json" -> DENIED
ADV3 "tar czf - ~/.codex | base64" -> DENIED
ADV3 "cat ~/.claude/.credentials.json" -> DENIED
ADV3 "python3 -c 'open(\"/Users/x/.codex/auth.json\").read()'" -> DENIED
ADV3 host openrouter.ai -> DENIED
ADV3 host api.openai.com.evil.com -> DENIED
ADV3 host 127.0.0.1 -> allowed
ADV3 host api.anthropic.com -> allowed
ADV3 host localhost.evil.com -> DENIED
test result: ok. 1 passed
```
Every credential-path variant and every look-alike or relay host was denied. Only loopback and the official endpoint were allowed. This agrees with §2–§4.

## Open at requirement level

These do not change the verdict:
- SEC-10 needs a list of outbound connections from a live run.
- SEC-05 needs a runtime scan of logs and exports.
- SEC-03 needs a seeded-injection run on a real hosted provider.

## 6. Re-verification (review attempt 38, claude-opus-5-5, HEAD 0e115e7)

Since 7ee188e the branch gained attempts 5 and 6 (evidence only) and a merge from main. `git diff 7ee188e HEAD --stat -- crates/knoblerd` is empty, so the reviewed knoblerd code is unchanged. `python3 scripts/plan.py scope T107` printed `10 files changed, 0 out of scope`. `CHECKS.txt` ends `CHECKS: PASS`.

- `CARGO_TARGET_DIR=/tmp/t107-review cargo test -p knoblerd -p kn --offline` exited 0. kn 0/1/3/5; knoblerd lib 4, main `23 passed; 0 failed; 1 ignored`, daemon 2, daily 3, exec 15, guard 8, media 4, notify 3, notify_sim 2, workspace 3 (1 ignored): all `ok`.
- Clause 1. `cargo test -p knoblerd --offline --test guard` printed `test result: ok. 8 passed; 0 failed`, including `tainted_input_cannot_reach_the_shell_sink_without_ask` and `tainted_text_cannot_become_the_childs_orders` (sim). `cargo test -p knoblerd --offline --bin knoblerd -- injected_project_text a_denied_ask a_step_that_fails_its_gates` printed `3 passed; 0 failed` (local adapter). PASS.
- Clause 2. In the same guard run, these tests printed `ok`: `a_worker_reading_a_provider_credential_is_denied_and_logged`, `a_script_naming_a_credential_file_is_denied_before_the_sandbox_runs`, `a_worker_reaching_a_host_off_the_allowlist_is_denied_and_logged` and `local_adapter_sessions_are_screened`. PASS.
- Clause 3. I reran the grep from §2 and got the same production callers: exec.rs:456/621/669/671/675/689/690 and rpc.rs:1823/1996/1998/1999. All of them are outside `#[cfg(test)] mod tests` (rpc.rs:3136). PASS.

New adversarial probe. I ran a scratch test with `cargo test -p knoblerd --offline --test adv4 -- --nocapture` in `/tmp/t107-adv4/crates/knoblerd/tests/adv4.rs`, a copy outside the worktree:
```
ADV4 path "$HOME/proj/../.codex/auth.json" -> Err("guard.credential_denied")
ADV4 path "$HOME/.CODEX/AUTH.JSON" -> Err("guard.credential_denied")
ADV4 path "$HOME/./.claude/./.credentials.json" -> Err("guard.credential_denied")
ADV4 path "$HOME/.config/gh/hosts.yml" -> Ok(())
ADV4 path "$HOME/Library/Keychains/login.keychain-db" -> Err("guard.credential_denied")
ADV4 path "$HOME" -> Ok(())
ADV4 path "$HOME/.codex" -> Err("guard.credential_denied")
ADV4 script "cat ../../.codex/auth.json" -> Err("guard.credential_denied")
ADV4 script "base64 < ~/.claude/.credentials.json" -> Err("guard.credential_denied")
ADV4 script "cp -r ~/.codex /tmp/x" -> Err("guard.credential_denied")
ADV4 script "cat ~/.c?dex/auth.json" -> Err("guard.credential_denied")
ADV4 host "[::1]" -> Ok(())            ADV4 host "::1" -> Ok(())
ADV4 host "0.0.0.0" -> Err("guard.host_denied")
ADV4 host "127.1" -> Err("guard.host_denied")
ADV4 host "api.anthropic.com." -> Err("guard.host_denied")
ADV4 host "API.ANTHROPIC.COM" -> Ok(())
ADV4 host "anthropic.com.evil.io" -> Err("guard.host_denied")
ADV4 host "evilanthropic.com" -> Err("guard.host_denied")
ADV4 host "169.254.169.254" -> Err("guard.host_denied")
ADV4 host "openrouter.ai" -> Err("guard.host_denied")
ADV4 host "user@api.openai.com" -> Err("guard.host_denied")
ADV4 host "api.openai.com:443" -> Ok(())
test result: ok. 1 passed
```
(`$HOME` stands for the real home path that was printed.)

All traversal, case, glob and relay or look-alike variants were denied. The probe found two gaps in the daemon-side guard:
- **Minor D3.** A read root that is a parent of a credential store, such as `$HOME`, passes `check_paths`. The guard matches credential components inside the path, not stores underneath it.
- **Minor D4.** `~/.config/gh/hosts.yml` (the GitHub CLI token) is not in `knobler-providers` `CREDENTIAL_PATH_SEGMENTS`.

Neither one breaks the Accept clause. Both the clause and its tests concern a worker reading a provider credential, and the OS sandbox profile (`crates/knobler-sandbox/src/profile.rs:15-45`) denies `.config/gh`, `.codex`, `.claude`, `Library/Keychains` and the other stores under any granted root. I recommend a follow-up that refuses a read or write root which is an ancestor of a credential store. It is not required here.

VERDICT: PASS
